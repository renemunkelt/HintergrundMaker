use crate::atem::DiscoveredAtemDevice;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::UdpSocket;

const MDNS_IP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const MDNS_PORT: u16 = 5353;
const SERVICE_NAME: &str = "_blackmagic._tcp.local";

/// Reiner Rust-mDNS-Scanner (RFC 6762) für Blackmagic ATEM Switcher im lokalen Netzwerk.
pub async fn discover_atem_devices(timeout_ms: u64) -> Vec<DiscoveredAtemDevice> {
    let found: Arc<Mutex<HashMap<String, DiscoveredAtemDevice>>> = Arc::new(Mutex::new(HashMap::new()));
    let qu_query = build_ptr_query(SERVICE_NAME, true);
    let qm_query = build_ptr_query(SERVICE_NAME, false);

    let mut local_ips = get_active_lan_ipv4();
    if local_ips.is_empty() {
        local_ips.push(Ipv4Addr::UNSPECIFIED);
    }

    let scan_dur = Duration::from_millis(timeout_ms.max(800));
    let mut handles = Vec::new();

    for ip in local_ips {
        let found_clone = Arc::clone(&found);
        let qu = qu_query.clone();
        let qm = qm_query.clone();
        handles.push(tokio::spawn(async move {
            let bind_addr = SocketAddrV4::new(ip, 0);
            let Ok(sock) = UdpSocket::bind(bind_addr).await else {
                return;
            };
            let _ = sock.set_multicast_ttl_v4(255);
            let target = SocketAddrV4::new(MDNS_IP, MDNS_PORT);

            let _ = sock.send_to(&qu, target).await;
            let _ = sock.send_to(&qm, target).await;

            let mut buf = [0u8; 4096];
            let deadline = tokio::time::Instant::now() + scan_dur;
            let mut resent = false;

            while tokio::time::Instant::now() < deadline {
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                let wait = if !resent && remaining > Duration::from_millis(600) {
                    Duration::from_millis(600)
                } else {
                    remaining
                };

                match tokio::time::timeout(wait, sock.recv_from(&mut buf)).await {
                    Ok(Ok((n, SocketAddr::V4(src)))) => {
                        parse_and_collect_mdns_response(&buf[..n], *src.ip(), &found_clone);
                    }
                    Ok(Ok(_)) => {}
                    Ok(Err(_)) => break,
                    Err(_) => {
                        if !resent {
                            resent = true;
                            let _ = sock.send_to(&qu, target).await;
                        }
                    }
                }
            }
        }));
    }

    // Zusätzlicher Multicast-Listener auf Port 5353 (falls nicht exklusiv belegt)
    {
        let found_clone = Arc::clone(&found);
        handles.push(tokio::spawn(async move {
            let Ok(sock) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MDNS_PORT)).await else {
                return;
            };
            let _ = sock.join_multicast_v4(MDNS_IP, Ipv4Addr::UNSPECIFIED);
            let mut buf = [0u8; 4096];
            let deadline = tokio::time::Instant::now() + scan_dur;

            while tokio::time::Instant::now() < deadline {
                let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
                match tokio::time::timeout(rem, sock.recv_from(&mut buf)).await {
                    Ok(Ok((n, SocketAddr::V4(src)))) => {
                        parse_and_collect_mdns_response(&buf[..n], *src.ip(), &found_clone);
                    }
                    _ => break,
                }
            }
        }));
    }

    for h in handles {
        let _ = h.await;
    }

    let mut list: Vec<DiscoveredAtemDevice> = found
        .lock()
        .map(|g| g.values().cloned().collect())
        .unwrap_or_default();

    list.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.ip_address.cmp(&b.ip_address))
    });
    list
}

fn get_active_lan_ipv4() -> Vec<Ipv4Addr> {
    let mut ips = Vec::new();
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if iface.is_loopback() {
                continue;
            }
            if let IpAddr::V4(v4) = iface.ip() {
                if !v4.is_loopback() && !v4.is_unspecified() && !ips.contains(&v4) {
                    ips.push(v4);
                }
            }
        }
    }
    ips
}

pub fn build_ptr_query(service_name: &str, request_unicast: bool) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(64);
    pkt.extend_from_slice(&[0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]); // QDCOUNT = 1
    for label in service_name.split('.').filter(|s| !s.is_empty()) {
        pkt.push(label.len() as u8);
        pkt.extend_from_slice(label.as_bytes());
    }
    pkt.push(0);
    pkt.extend_from_slice(&12u16.to_be_bytes()); // PTR
    let qclass: u16 = if request_unicast { 0x8001 } else { 0x0001 };
    pkt.extend_from_slice(&qclass.to_be_bytes());
    pkt
}

pub fn parse_and_collect_mdns_response(
    packet: &[u8],
    sender_ip: Ipv4Addr,
    found: &Mutex<HashMap<String, DiscoveredAtemDevice>>,
) {
    if packet.len() < 12 {
        return;
    }
    let flags = u16::from_be_bytes([packet[2], packet[3]]);
    if (flags & 0x8000) == 0 {
        return; // Kein Response-Paket
    }

    let qd_count = u16::from_be_bytes([packet[4], packet[5]]) as usize;
    let an_count = u16::from_be_bytes([packet[6], packet[7]]) as usize;
    let ns_count = u16::from_be_bytes([packet[8], packet[9]]) as usize;
    let ar_count = u16::from_be_bytes([packet[10], packet[11]]) as usize;

    let mut offset = 12usize;
    for _ in 0..qd_count {
        if read_dns_name(packet, &mut offset).is_none() || offset + 4 > packet.len() {
            return;
        }
        offset += 4;
    }

    let mut ptr_instances = Vec::new();
    let mut txt_by_inst: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut srv_by_inst: HashMap<String, String> = HashMap::new();
    let mut ip_by_host: HashMap<String, String> = HashMap::new();

    for _ in 0..(an_count + ns_count + ar_count) {
        let Some(rr_name) = read_dns_name(packet, &mut offset) else {
            break;
        };
        if offset + 10 > packet.len() {
            break;
        }
        let rr_type = u16::from_be_bytes([packet[offset], packet[offset + 1]]);
        let rd_len = u16::from_be_bytes([packet[offset + 8], packet[offset + 9]]) as usize;
        offset += 10;
        if offset + rd_len > packet.len() {
            break;
        }

        let rd_start = offset;
        let rr_lower = rr_name.to_lowercase();

        match rr_type {
            12 => {
                // PTR
                let mut tmp = rd_start;
                if let Some(target) = read_dns_name(packet, &mut tmp) {
                    if rr_lower.contains("_blackmagic._tcp")
                        || target.to_lowercase().contains("_blackmagic._tcp")
                    {
                        ptr_instances.push(target);
                    }
                }
            }
            16 => {
                // TXT
                txt_by_inst.insert(rr_lower, parse_txt(&packet[rd_start..rd_start + rd_len]));
            }
            33 => {
                // SRV
                if rd_len >= 6 {
                    let mut tmp = rd_start + 6;
                    if let Some(host) = read_dns_name(packet, &mut tmp) {
                        srv_by_inst.insert(rr_lower, host.to_lowercase());
                    }
                }
            }
            1 => {
                // A
                if rd_len == 4 {
                    let ip = Ipv4Addr::new(
                        packet[rd_start],
                        packet[rd_start + 1],
                        packet[rd_start + 2],
                        packet[rd_start + 3],
                    );
                    ip_by_host.insert(rr_lower, ip.to_string());
                }
            }
            _ => {}
        }

        offset += rd_len;
    }

    let mut candidates: HashSet<String> = ptr_instances.into_iter().collect();
    for k in txt_by_inst.keys() {
        if k.contains("_blackmagic._tcp") {
            candidates.insert(k.clone());
        }
    }

    for inst in candidates {
        let key = inst.to_lowercase();
        let txt = txt_by_inst.get(&key);
        let cls = txt.and_then(|m| m.get("class")).map(|s| s.as_str()).unwrap_or("");
        let mut friendly = txt.and_then(|m| m.get("name")).cloned().unwrap_or_default();
        let release = txt
            .and_then(|m| m.get("release version"))
            .cloned()
            .unwrap_or_default();

        let is_atem = cls.to_lowercase().contains("atem")
            || friendly.to_lowercase().contains("atem")
            || key.contains("atem");
        if !is_atem {
            continue;
        }

        if friendly.trim().is_empty() {
            friendly = inst
                .split("._blackmagic")
                .next()
                .unwrap_or(&inst)
                .to_string();
        }

        let resolved_ip = srv_by_inst
            .get(&key)
            .and_then(|host| ip_by_host.get(host))
            .cloned()
            .or_else(|| {
                if ip_by_host.len() == 1 {
                    ip_by_host.values().next().cloned()
                } else if !sender_ip.is_loopback() && !sender_ip.is_unspecified() {
                    Some(sender_ip.to_string())
                } else {
                    None
                }
            });

        if let Some(ip_str) = resolved_ip {
            if let Ok(mut map) = found.lock() {
                map.insert(
                    ip_str.clone(),
                    DiscoveredAtemDevice {
                        name: friendly.trim().to_string(),
                        ip_address: ip_str,
                        release_version: release.trim().to_string(),
                    },
                );
            }
        }
    }
}

fn parse_txt(data: &[u8]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut i = 0usize;
    while i < data.len() {
        let len = data[i] as usize;
        i += 1;
        if len == 0 || i + len > data.len() {
            break;
        }
        let s = String::from_utf8_lossy(&data[i..i + len]);
        i += len;
        if let Some(eq) = s.find('=') {
            map.insert(
                s[..eq].trim().to_lowercase(),
                s[eq + 1..].trim().to_string(),
            );
        }
    }
    map
}

fn read_dns_name(packet: &[u8], offset: &mut usize) -> Option<String> {
    let mut out = String::new();
    let mut current = *offset;
    let mut jumped = false;
    let mut guard = 0usize;

    while current < packet.len() && guard < 64 {
        guard += 1;
        let len = packet[current];
        if len == 0 {
            if !jumped {
                *offset = current + 1;
            }
            return Some(out);
        }

        if (len & 0xC0) == 0xC0 {
            if current + 1 >= packet.len() {
                return None;
            }
            let ptr = (((len & 0x3F) as usize) << 8) | (packet[current + 1] as usize);
            if !jumped {
                *offset = current + 2;
            }
            jumped = true;
            current = ptr;
            continue;
        }

        current += 1;
        let label_len = len as usize;
        if current + label_len > packet.len() {
            return None;
        }
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(&String::from_utf8_lossy(&packet[current..current + label_len]));
        current += label_len;
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beliebige, auch kaputte Pakete aus dem Netzwerk dürfen den Parser nie zum Absturz bringen
    /// (Release-Builds beenden sich bei einem Panic sofort).
    #[test]
    fn test_mdns_parser_survives_random_packets() {
        use rand::{Rng, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x4847_4d);
        let found = Mutex::new(HashMap::new());
        for i in 0..20_000 {
            let len = rng.gen_range(0..600);
            let mut packet: Vec<u8> = (0..len).map(|_| rng.gen()).collect();
            if packet.len() >= 12 {
                packet[2] |= 0x80; // als Antwort markieren, damit der Parser tief einsteigt
                for b in &mut packet[4..12] {
                    *b = if i % 2 == 0 { rng.gen_range(0..4) } else { rng.gen() };
                }
            }
            parse_and_collect_mdns_response(&packet, Ipv4Addr::new(192, 168, 1, 10), &found);
        }
    }
}
