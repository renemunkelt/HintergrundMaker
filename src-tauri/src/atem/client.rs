use crate::atem::encoder::{self, EncodedAtemStill};
use crate::atem::{resolve_video_mode, AtemConnectionSummary, AtemStillSlotInfo, AtemUploadResult};
use chrono::Local;
use image::DynamicImage;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::sync::oneshot;

pub const DEFAULT_PORT: u16 = 9910;

pub const FLAG_ACK_REQUEST: u8 = 0x08;
pub const FLAG_NEW_SESSION_ID: u8 = 0x10;
pub const FLAG_IS_RETRANSMIT: u8 = 0x20;
pub const FLAG_RETRANSMIT_REQUEST: u8 = 0x40;
pub const FLAG_ACK_REPLY: u8 = 0x80;

struct PendingPacket {
    bytes: Vec<u8>,
    last_sent: Instant,
    retries: u8,
    ack_tx: Option<oneshot::Sender<Result<(), String>>>,
}

struct SharedState {
    session_id: u16,
    product_name: String,
    video_mode_id: u8,
    still_slot_count: usize,
    still_slots: HashMap<u16, AtemStillSlotInfo>,
    active_transfer_id: u16,

    handshake_tx: Option<oneshot::Sender<Result<(), String>>>,
    init_complete_tx: Option<oneshot::Sender<()>>,
    lock_obtained_tx: Option<oneshot::Sender<u16>>,
    ftcd_tx: Option<oneshot::Sender<(u16, u16, u16)>>,
    transfer_done_tx: Option<oneshot::Sender<(bool, u8)>>,

    pending_acks: HashMap<u16, PendingPacket>,
    diag_log: Vec<String>,
}

pub struct AtemClient {
    socket: Arc<UdpSocket>,
    remote: SocketAddrV4,
    state: Arc<Mutex<SharedState>>,
    local_packet_id: AtomicU16,
    next_transfer_id: AtomicU16,
    stop_flag: Arc<tokio::sync::Notify>,
}

impl AtemClient {
    pub async fn test_connection(ip_address: &str) -> Result<AtemConnectionSummary, String> {
        let (client, summary) = Self::connect(ip_address).await?;
        client.shutdown();
        Ok(summary)
    }

    pub async fn upload_main_and_key<F>(
        ip_address: &str,
        base_name: &str,
        main_img: &DynamicImage,
        key_img: &DynamicImage,
        apply_to_media_players: bool,
        mut progress: F,
    ) -> AtemUploadResult
    where
        F: FnMut(&str),
    {
        progress("Verbinde mit ATEM…");
        let (client, summary) = match Self::connect(ip_address).await {
            Ok(v) => v,
            Err(err) => {
                return AtemUploadResult {
                    success: false,
                    main_slot_index: -1,
                    key_slot_index: -1,
                    applied_to_media_players: false,
                    switcher_name: String::new(),
                    error_message: Some(err),
                };
            }
        };

        let result = async {
            let mut free_slots: Vec<u16> = summary
                .slots
                .iter()
                .filter(|s| !s.is_used)
                .map(|s| s.index)
                .collect();
            free_slots.sort_unstable();

            if free_slots.len() < 2 {
                return Err(format!(
                    "Nicht genügend freie Standbild-Slots im ATEM Medienpool ({} von {} frei, benötigt werden 2).",
                    summary.free_still_slots, summary.total_still_slots
                ));
            }

            let main_slot = free_slots[0];
            let key_slot = free_slots[1];
            let tw = summary.video_mode.width;
            let th = summary.video_mode.height;

            progress(&format!("Konvertiere für {} ({tw}×{th})…", summary.video_mode.name));
            let main_clone = main_img.clone();
            let key_clone = key_img.clone();

            let encoded_main = tokio::task::spawn_blocking(move || encoder::encode_still(&main_clone, tw, th))
                .await
                .map_err(|e| format!("Encoding-Task-Fehler: {e}"))??;
            let encoded_key = tokio::task::spawn_blocking(move || encoder::encode_still(&key_clone, tw, th))
                .await
                .map_err(|e| format!("Encoding-Task-Fehler: {e}"))??;

            let main_label = format!("{base_name}_Main");
            let key_label = format!("{base_name}_Key");

            progress(&format!("Lade Main in Slot {}…", main_slot + 1));
            client.upload_still_to_slot(main_slot, &main_label, &encoded_main).await?;

            progress(&format!("Lade Key in Slot {}…", key_slot + 1));
            client.upload_still_to_slot(key_slot, &key_label, &encoded_key).await?;

            if apply_to_media_players {
                progress("Setze Media Player 1 (Main) & 2 (Key)…");
                client.set_media_player_still(0, main_slot as u8).await?;
                client.set_media_player_still(1, key_slot as u8).await?;
            }

            Ok((main_slot, key_slot))
        }
        .await;

        client.write_diagnostic_log();
        client.shutdown();

        match result {
            Ok((main_slot, key_slot)) => AtemUploadResult {
                success: true,
                main_slot_index: main_slot as i32,
                key_slot_index: key_slot as i32,
                applied_to_media_players: apply_to_media_players,
                switcher_name: summary.product_name,
                error_message: None,
            },
            Err(err) => AtemUploadResult {
                success: false,
                main_slot_index: -1,
                key_slot_index: -1,
                applied_to_media_players: false,
                switcher_name: summary.product_name,
                error_message: Some(err),
            },
        }
    }

    pub async fn connect(ip_address: &str) -> Result<(Self, AtemConnectionSummary), String> {
        let parsed_ip: Ipv4Addr = ip_address
            .trim()
            .parse()
            .map_err(|_| format!("Ungültige ATEM IP-Adresse: „{}“.", ip_address.trim()))?;

        let remote = SocketAddrV4::new(parsed_ip, DEFAULT_PORT);
        let socket = Arc::new(
            UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))
                .await
                .map_err(|e| format!("UDP-Socket-Fehler: {e}"))?,
        );

        let initial_session: u16 = rand::random::<u16>() & 0x7EFF | 0x0100;
        let (handshake_tx, mut handshake_rx) = oneshot::channel();
        let (init_tx, init_rx) = oneshot::channel();

        let state = Arc::new(Mutex::new(SharedState {
            session_id: initial_session,
            product_name: "Blackmagic ATEM".to_string(),
            video_mode_id: 12,
            still_slot_count: 20,
            still_slots: HashMap::new(),
            active_transfer_id: 0,
            handshake_tx: Some(handshake_tx),
            init_complete_tx: Some(init_tx),
            lock_obtained_tx: None,
            ftcd_tx: None,
            transfer_done_tx: None,
            pending_acks: HashMap::new(),
            diag_log: Vec::new(),
        }));

        let stop_flag = Arc::new(tokio::sync::Notify::new());

        let client = Self {
            socket: Arc::clone(&socket),
            remote,
            state: Arc::clone(&state),
            local_packet_id: AtomicU16::new(0),
            next_transfer_id: AtomicU16::new(1),
            stop_flag: Arc::clone(&stop_flag),
        };

        client.log(format!(
            "Connecting to {parsed_ip}:{DEFAULT_PORT} (clientSession=0x{initial_session:04X})"
        ));

        // Hintergrund-Empfangsschleife mit kumulativem ACK + Out-of-Order-Puffer
        {
            let rx_sock = Arc::clone(&socket);
            let rx_state = Arc::clone(&state);
            let rx_stop = Arc::clone(&stop_flag);
            tokio::spawn(async move {
                receive_loop(rx_sock, remote, rx_state, rx_stop).await;
            });
        }

        // Hintergrund-Retransmit-Schleife
        {
            let tx_sock = Arc::clone(&socket);
            let tx_state = Arc::clone(&state);
            let tx_stop = Arc::clone(&stop_flag);
            tokio::spawn(async move {
                retransmit_loop(tx_sock, remote, tx_state, tx_stop).await;
            });
        }

        // 1. Handshake SYN (bis zu 4 Versuche)
        let hello = build_hello_packet(initial_session);
        let mut handshake_ok = false;
        for _ in 0..4 {
            let _ = client.socket.send_to(&hello, client.remote).await;
            match tokio::time::timeout(Duration::from_millis(750), &mut handshake_rx).await {
                Ok(Ok(Ok(()))) => {
                    handshake_ok = true;
                    break;
                }
                Ok(Ok(Err(err))) => {
                    client.shutdown();
                    return Err(err);
                }
                Ok(Err(_)) => break,
                Err(_) => continue,
            }
        }

        if !handshake_ok {
            client.shutdown();
            return Err(format!("ATEM unter {parsed_ip} antwortet nicht (UDP Port {DEFAULT_PORT})."));
        }

        // 2. Handshake-ACK senden -> ATEM startet Initial-State-Dump
        let sess = client.current_session_id();
        let _ = client.socket.send_to(&build_ack_packet(sess, 0), client.remote).await;
        client.log(format!("Handshake accepted (session=0x{sess:04X}), waiting for InCm…"));

        // 3. Auf InCm warten
        if tokio::time::timeout(Duration::from_secs(8), init_rx).await.is_err() {
            client.shutdown();
            return Err("ATEM-Statusdaten wurden nicht vollständig empfangen.".to_string());
        }

        let summary = {
            let g = client.state.lock().unwrap();
            let mut slots = Vec::with_capacity(g.still_slot_count);
            for i in 0..g.still_slot_count {
                let idx = i as u16;
                if let Some(info) = g.still_slots.get(&idx) {
                    slots.push(info.clone());
                } else {
                    slots.push(AtemStillSlotInfo {
                        index: idx,
                        is_used: false,
                        file_name: String::new(),
                    });
                }
            }
            let vm = resolve_video_mode(g.video_mode_id);
            let free = slots.iter().filter(|s| !s.is_used).count();
            AtemConnectionSummary {
                product_name: g.product_name.clone(),
                video_mode: vm,
                total_still_slots: g.still_slot_count,
                free_still_slots: free,
                slots,
            }
        };

        client.log(format!(
            "Connected: '{}', Mode={} ({}x{}), Stills={}/{} free",
            summary.product_name,
            summary.video_mode.name,
            summary.video_mode.width,
            summary.video_mode.height,
            summary.free_still_slots,
            summary.total_still_slots
        ));

        Ok((client, summary))
    }

    pub async fn upload_still_to_slot(
        &self,
        slot_index: u16,
        display_name: &str,
        encoded: &EncodedAtemStill,
    ) -> Result<(), String> {
        const STILL_STORE_ID: u16 = 0;
        let transfer_id = self.next_transfer_id.fetch_add(1, Ordering::Relaxed);
        let acquired_full_lock = self.acquire_still_lock(STILL_STORE_ID, slot_index).await?;

        let upload_res = async {
            let (ftcd_tx, ftcd_rx) = oneshot::channel();
            let (done_tx, mut done_rx) = oneshot::channel();
            {
                let mut g = self.state.lock().unwrap();
                g.active_transfer_id = transfer_id;
                g.ftcd_tx = Some(ftcd_tx);
                g.transfer_done_tx = Some(done_tx);
            }

            let ftsd = build_ftsd_command(
                transfer_id,
                STILL_STORE_ID,
                slot_index,
                encoded.uncompressed_byte_len as u32,
                0x0001, // Write + RLE
            );
            self.log(format!(
                "Slot {}: Sending FTSD (tid={transfer_id}, raw={}, rle={})",
                slot_index + 1,
                encoded.uncompressed_byte_len,
                encoded.rle_payload.len()
            ));
            self.send_reliable_command(&ftsd, true).await?;

            let (_, raw_chunk_size, first_count) = tokio::time::timeout(Duration::from_secs(5), ftcd_rx)
                .await
                .map_err(|_| "ATEM hat den Media-Pool-Transfer (FTCD) nicht bestätigt.".to_string())?
                .map_err(|_| "Transferkanal unterbrochen.".to_string())?;

            let chunk_size = if raw_chunk_size > 0 { raw_chunk_size as usize } else { 1392 };
            let chunks = encoder::split_rle_into_safe_chunks(&encoded.rle_payload, chunk_size);
            self.log(format!(
                "Slot {}: Streaming {} FTDa chunks (maxChunk={chunk_size}, firstWindow={first_count})",
                slot_index + 1,
                chunks.len()
            ));

            let mut idx = 0usize;
            let mut allowed = (first_count as usize).max(1);

            while idx < chunks.len() {
                let burst = allowed.min(chunks.len() - idx);
                let has_more = idx + burst < chunks.len();

                let next_ftcd_rx = if has_more {
                    let (tx, rx) = oneshot::channel();
                    self.state.lock().unwrap().ftcd_tx = Some(tx);
                    Some(rx)
                } else {
                    None
                };

                for _ in 0..burst {
                    let ftda = build_ftda_command(transfer_id, &chunks[idx]);
                    idx += 1;
                    self.send_reliable_command(&ftda, false).await?;
                }

                if let Ok((ok, err_code)) = done_rx.try_recv() {
                    if !ok {
                        return Err(format!("ATEM hat den Upload mit Fehlercode {err_code} abgebrochen."));
                    }
                    return Ok(());
                }

                if let Some(rx) = next_ftcd_rx {
                    let (_, _, next_count) = tokio::time::timeout(Duration::from_secs(8), rx)
                        .await
                        .map_err(|_| "Timeout beim Warten auf nächstes FTCD-Fenster vom ATEM.".to_string())?
                        .map_err(|_| "Transfer abgebrochen.".to_string())?;
                    allowed = (next_count as usize).max(1);
                }
            }

            let ftfd = build_ftfd_command(transfer_id, display_name, "", &encoded.uncompressed_md5);
            self.log(format!("Slot {}: Sending FTFD (name='{display_name}')", slot_index + 1));
            self.send_reliable_command(&ftfd, true).await?;

            let (ok, err_code) = tokio::time::timeout(Duration::from_secs(10), done_rx)
                .await
                .map_err(|_| "ATEM hat den Abschluss des Uploads (FTDC) nicht bestätigt.".to_string())?
                .map_err(|_| "Transfer-Bestätigung unterbrochen.".to_string())?;

            if !ok {
                return Err(format!("ATEM Upload-Fehler in Slot {} (Fehlercode {err_code}).", slot_index + 1));
            }
            self.log(format!("Slot {}: Upload complete (FTDC)", slot_index + 1));
            Ok(())
        }
        .await;

        if acquired_full_lock {
            let unlock = build_lock_command(STILL_STORE_ID, false);
            let _ = self.send_reliable_command(&unlock, true).await;
            self.log("Released still store LOCK".to_string());
        }

        upload_res
    }

    pub async fn set_media_player_still(&self, media_player_index: u8, still_slot_index: u8) -> Result<(), String> {
        let mpss = build_mpss_still_command(media_player_index, still_slot_index);
        self.log(format!(
            "Sending MPSS: MP{} -> Still Slot {}",
            media_player_index + 1,
            still_slot_index + 1
        ));
        self.send_reliable_command(&mpss, true).await
    }

    async fn acquire_still_lock(&self, store_id: u16, slot_index: u16) -> Result<bool, String> {
        let (tx, rx) = oneshot::channel();
        self.state.lock().unwrap().lock_obtained_tx = Some(tx);
        self.send_reliable_command(&build_lock_command(store_id, true), true).await?;

        if tokio::time::timeout(Duration::from_millis(1500), rx).await.is_ok() {
            self.log(format!("Acquired LOCK on store {store_id}"));
            return Ok(true);
        }

        self.log(format!("LOCK timed out, trying PLCK (store={store_id}, slot={slot_index})"));
        let (tx2, rx2) = oneshot::channel();
        self.state.lock().unwrap().lock_obtained_tx = Some(tx2);
        self.send_reliable_command(&build_plck_command(store_id, slot_index), true).await?;

        tokio::time::timeout(Duration::from_secs(4), rx2)
            .await
            .map_err(|_| "Der ATEM Medienpool ist aktuell gesperrt (kein Lock erhalten).".to_string())?
            .map_err(|_| "Lock-Kanal unterbrochen.".to_string())?;

        self.log(format!("Acquired PLCK on store {store_id}, slot {slot_index}"));
        Ok(false)
    }

    async fn send_reliable_command(&self, cmd_chunk: &[u8], wait_for_ack: bool) -> Result<(), String> {
        let pkt_id = self.local_packet_id.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let sess = self.current_session_id();
        let pkt = build_command_packet(sess, pkt_id, cmd_chunk);

        let rx = {
            let (tx, rx) = oneshot::channel();
            let mut g = self.state.lock().unwrap();
            g.pending_acks.insert(
                pkt_id,
                PendingPacket {
                    bytes: pkt.clone(),
                    last_sent: Instant::now(),
                    retries: 0,
                    ack_tx: if wait_for_ack { Some(tx) } else { None },
                },
            );
            rx
        };

        self.socket
            .send_to(&pkt, self.remote)
            .await
            .map_err(|e| format!("UDP-Sendefehler: {e}"))?;

        if wait_for_ack {
            tokio::time::timeout(Duration::from_secs(5), rx)
                .await
                .map_err(|_| "ATEM hat ein Steuerpaket nicht bestätigt.".to_string())?
                .map_err(|_| "Verbindung unterbrochen.".to_string())??;
        }

        Ok(())
    }

    fn current_session_id(&self) -> u16 {
        self.state.lock().unwrap().session_id
    }

    fn log(&self, line: String) {
        let ts = Local::now().format("%H:%M:%S%.3f");
        if let Ok(mut g) = self.state.lock() {
            g.diag_log.push(format!("[{ts}] {line}"));
        }
    }

    fn write_diagnostic_log(&self) {
        if let Some(dir) = dirs::config_dir().map(|d| d.join("HintergrundMaker")) {
            let _ = fs::create_dir_all(&dir);
            if let Ok(g) = self.state.lock() {
                let _ = fs::write(dir.join("atem_last.log"), g.diag_log.join("\n"));
            }
        }
    }

    pub fn shutdown(&self) {
        self.stop_flag.notify_waiters();
    }
}

// ==================== RECEIVE & RETRANSMIT LOOPS ====================

async fn receive_loop(
    socket: Arc<UdpSocket>,
    remote: SocketAddrV4,
    state: Arc<Mutex<SharedState>>,
    stop: Arc<tokio::sync::Notify>,
) {
    let mut buf = [0u8; 4096];
    let mut has_remote_id = false;
    let mut last_contiguous: u16 = 0;
    let mut processed: HashSet<u16> = HashSet::new();
    let mut out_of_order: HashMap<u16, Vec<u8>> = HashMap::new();

    loop {
        let recv_len = tokio::select! {
            _ = stop.notified() => break,
            res = socket.recv_from(&mut buf) => match res {
                Ok((n, _)) => n,
                Err(_) => break,
            }
        };

        if recv_len < 12 {
            continue;
        }
        let data = &buf[..recv_len];
        let flags = data[0] & 0xF8;
        let length = ((((data[0] & 0x07) as usize) << 8) | (data[1] as usize)).min(recv_len);
        let session_id = u16::from_be_bytes([data[2], data[3]]);
        let ack_id = u16::from_be_bytes([data[4], data[5]]);
        let remote_pkt_id = u16::from_be_bytes([data[10], data[11]]);

        // 1. Handshake SYN-ACK
        if (flags & FLAG_NEW_SESSION_ID) != 0 {
            let status = if length > 12 { data[12] } else { 0 };
            let mut g = state.lock().unwrap();
            g.session_id = session_id;
            g.diag_log.push(format!("RX NewSessionId: session=0x{session_id:04X}, status=0x{status:02X}"));
            if status == 0x02 {
                if let Some(tx) = g.handshake_tx.take() {
                    let _ = tx.send(Ok(()));
                }
            } else if status == 0x03 {
                if let Some(tx) = g.handshake_tx.take() {
                    let _ = tx.send(Err("ATEM-Verbindung abgelehnt (maximale Client-Anzahl erreicht).".to_string()));
                }
            }
            continue;
        }

        let current_sess = {
            let mut g = state.lock().unwrap();
            if session_id != 0 {
                g.session_id = session_id;
            }
            if (flags & FLAG_ACK_REPLY) != 0 {
                acknowledge_outgoing_up_to(&mut g, ack_id);
            }
            g.session_id
        };

        // 2. Zuverlässige Pakete geordnet verarbeiten & kumulativ quittieren
        if (flags & FLAG_ACK_REQUEST) != 0 {
            let payload = if length > 12 { &data[12..length] } else { &[] };

            if !has_remote_id {
                has_remote_id = true;
                last_contiguous = remote_pkt_id;
                processed.insert(remote_pkt_id);
                if !payload.is_empty() {
                    parse_commands(&state, payload);
                }
            } else if remote_pkt_id == last_contiguous.wrapping_add(1) {
                last_contiguous = remote_pkt_id;
                processed.insert(remote_pkt_id);
                if !payload.is_empty() {
                    parse_commands(&state, payload);
                }

                while let Some(buffered) = out_of_order.remove(&last_contiguous.wrapping_add(1)) {
                    last_contiguous = last_contiguous.wrapping_add(1);
                    processed.insert(last_contiguous);
                    if !buffered.is_empty() {
                        parse_commands(&state, &buffered);
                    }
                }
            } else if is_newer_packet_id(remote_pkt_id, last_contiguous) {
                if !processed.contains(&remote_pkt_id) {
                    out_of_order.entry(remote_pkt_id).or_insert_with(|| payload.to_vec());
                }
                let missing = last_contiguous.wrapping_add(1);
                let _ = socket.send_to(&build_retransmit_request_packet(current_sess, missing), remote).await;
            }

            let _ = socket.send_to(&build_ack_packet(current_sess, last_contiguous), remote).await;
        }
    }
}

async fn retransmit_loop(
    socket: Arc<UdpSocket>,
    remote: SocketAddrV4,
    state: Arc<Mutex<SharedState>>,
    stop: Arc<tokio::sync::Notify>,
) {
    loop {
        tokio::select! {
            _ = stop.notified() => break,
            _ = tokio::time::sleep(Duration::from_millis(120)) => {}
        }

        let to_resend: Vec<Vec<u8>> = {
            let mut g = state.lock().unwrap();
            let now = Instant::now();
            let mut resend = Vec::new();
            let mut expired = Vec::new();

            for (&pkt_id, pending) in g.pending_acks.iter_mut() {
                if now.duration_since(pending.last_sent) >= Duration::from_millis(160) {
                    if pending.retries >= 15 {
                        expired.push(pkt_id);
                    } else {
                        pending.retries += 1;
                        pending.last_sent = now;
                        let mut retry_bytes = pending.bytes.clone();
                        retry_bytes[0] |= FLAG_IS_RETRANSMIT;
                        resend.push(retry_bytes);
                    }
                }
            }

            for pkt_id in expired {
                if let Some(mut p) = g.pending_acks.remove(&pkt_id) {
                    if let Some(tx) = p.ack_tx.take() {
                        let _ = tx.send(Err("Keine Quittierung vom ATEM erhalten.".to_string()));
                    }
                }
            }
            resend
        };

        for pkt in to_resend {
            let _ = socket.send_to(&pkt, remote).await;
        }
    }
}

fn acknowledge_outgoing_up_to(g: &mut SharedState, ack_id: u16) {
    let acked_ids: Vec<u16> = g
        .pending_acks
        .keys()
        .copied()
        .filter(|&k| k == ack_id || is_older_or_equal_packet_id(k, ack_id))
        .collect();
    for id in acked_ids {
        if let Some(mut pending) = g.pending_acks.remove(&id) {
            if let Some(tx) = pending.ack_tx.take() {
                let _ = tx.send(Ok(()));
            }
        }
    }
}

fn is_newer_packet_id(candidate: u16, current: u16) -> bool {
    (candidate.wrapping_sub(current) as i16) > 0
}

fn is_older_or_equal_packet_id(candidate: u16, ack_id: u16) -> bool {
    (ack_id.wrapping_sub(candidate) as i16) >= 0
}

fn parse_commands(state: &Arc<Mutex<SharedState>>, payload: &[u8]) {
    let mut offset = 0usize;
    let mut g = state.lock().unwrap();

    while offset + 8 <= payload.len() {
        let cmd_len = u16::from_be_bytes([payload[offset], payload[offset + 1]]) as usize;
        if cmd_len < 8 || offset + cmd_len > payload.len() {
            break;
        }
        let cmd_name = &payload[offset + 4..offset + 8];
        let cmd_data = &payload[offset + 8..offset + cmd_len];

        match cmd_name {
            b"_pin" => {
                let zero = cmd_data.iter().position(|&b| b == 0).unwrap_or(cmd_data.len());
                let name = String::from_utf8_lossy(&cmd_data[..zero]).trim().to_string();
                if !name.is_empty() {
                    g.product_name = name;
                }
            }
            b"_MPL" => {
                if !cmd_data.is_empty() && cmd_data[0] > 0 {
                    g.still_slot_count = cmd_data[0] as usize;
                }
            }
            b"VidM" => {
                if !cmd_data.is_empty() {
                    g.video_mode_id = cmd_data[0];
                }
            }
            b"MPfe" => {
                if cmd_data.len() >= 5 && cmd_data[0] == 0 {
                    let slot_idx = u16::from_be_bytes([cmd_data[2], cmd_data[3]]);
                    let is_used = cmd_data[4] != 0;
                    let mut file_name = String::new();
                    if is_used && cmd_data.len() >= 22 {
                        let name_len = cmd_data[21] as usize;
                        if name_len > 0 && 22 + name_len <= cmd_data.len() {
                            file_name = String::from_utf8_lossy(&cmd_data[22..22 + name_len])
                                .trim_end_matches('\0')
                                .to_string();
                        }
                    }
                    g.still_slots.insert(
                        slot_idx,
                        AtemStillSlotInfo {
                            index: slot_idx,
                            is_used,
                            file_name,
                        },
                    );
                    if (slot_idx as usize) + 1 > g.still_slot_count {
                        g.still_slot_count = (slot_idx as usize) + 1;
                    }
                }
            }
            b"InCm" => {
                if let Some(tx) = g.init_complete_tx.take() {
                    let _ = tx.send(());
                }
            }
            b"LKOB" => {
                if cmd_data.len() >= 2 {
                    let store_id = u16::from_be_bytes([cmd_data[0], cmd_data[1]]);
                    if let Some(tx) = g.lock_obtained_tx.take() {
                        let _ = tx.send(store_id);
                    }
                }
            }
            b"FTCD" => {
                if cmd_data.len() >= 10 {
                    let tid = u16::from_be_bytes([cmd_data[0], cmd_data[1]]);
                    let chunk_size = u16::from_be_bytes([cmd_data[6], cmd_data[7]]);
                    let chunk_count = u16::from_be_bytes([cmd_data[8], cmd_data[9]]);
                    if tid == g.active_transfer_id {
                        if let Some(tx) = g.ftcd_tx.take() {
                            let _ = tx.send((tid, chunk_size, chunk_count));
                        }
                    }
                }
            }
            b"FTDC" => {
                if cmd_data.len() >= 2 {
                    let tid = u16::from_be_bytes([cmd_data[0], cmd_data[1]]);
                    if tid == g.active_transfer_id {
                        if let Some(tx) = g.transfer_done_tx.take() {
                            let _ = tx.send((true, 0));
                        }
                    }
                }
            }
            b"FTDE" => {
                if cmd_data.len() >= 3 {
                    let tid = u16::from_be_bytes([cmd_data[0], cmd_data[1]]);
                    let err = cmd_data[2];
                    if tid == g.active_transfer_id {
                        if let Some(tx) = g.transfer_done_tx.take() {
                            let _ = tx.send((false, err));
                        }
                    }
                }
            }
            _ => {}
        }

        offset += cmd_len;
    }
}

// ==================== PACKET & COMMAND BUILDERS ====================

fn write_header(
    buf: &mut [u8],
    flags: u8,
    pkt_len: u16,
    session_id: u16,
    ack_id: u16,
    remote_id: u16,
    local_id: u16,
) {
    let flags_and_len = (((flags & 0xF8) as u16) << 8) | (pkt_len & 0x07FF);
    buf[0..2].copy_from_slice(&flags_and_len.to_be_bytes());
    buf[2..4].copy_from_slice(&session_id.to_be_bytes());
    buf[4..6].copy_from_slice(&ack_id.to_be_bytes());
    buf[6..8].copy_from_slice(&0u16.to_be_bytes());
    buf[8..10].copy_from_slice(&remote_id.to_be_bytes());
    buf[10..12].copy_from_slice(&local_id.to_be_bytes());
}

pub fn build_hello_packet(client_session_id: u16) -> Vec<u8> {
    let mut pkt = vec![0u8; 20];
    write_header(&mut pkt, FLAG_NEW_SESSION_ID, 20, client_session_id, 0, 0, 0);
    pkt[12] = 0x01;
    pkt
}

pub fn build_ack_packet(session_id: u16, ack_packet_id: u16) -> Vec<u8> {
    let mut pkt = vec![0u8; 12];
    write_header(&mut pkt, FLAG_ACK_REPLY, 12, session_id, ack_packet_id, 0, 0);
    pkt
}

pub fn build_retransmit_request_packet(session_id: u16, missing_packet_id: u16) -> Vec<u8> {
    let mut pkt = vec![0u8; 12];
    write_header(&mut pkt, FLAG_RETRANSMIT_REQUEST, 12, session_id, 0, missing_packet_id, 0);
    pkt
}

pub fn build_command_packet(session_id: u16, local_packet_id: u16, cmd_chunk: &[u8]) -> Vec<u8> {
    let total = 12 + cmd_chunk.len();
    let mut pkt = vec![0u8; total];
    write_header(&mut pkt, FLAG_ACK_REQUEST, total as u16, session_id, 0, 0, local_packet_id);
    pkt[12..].copy_from_slice(cmd_chunk);
    pkt
}

fn wrap_command<F>(fourcc: &[u8; 4], payload_len: usize, fill: F) -> Vec<u8>
where
    F: FnOnce(&mut [u8]),
{
    let aligned = (payload_len + 3) & !3;
    let total = 8 + aligned;
    let mut buf = vec![0u8; total];
    buf[0..2].copy_from_slice(&(total as u16).to_be_bytes());
    buf[4..8].copy_from_slice(fourcc);
    fill(&mut buf[8..8 + aligned]);
    buf
}

pub fn build_lock_command(store_id: u16, locked: bool) -> Vec<u8> {
    wrap_command(b"LOCK", 4, |p| {
        p[0..2].copy_from_slice(&store_id.to_be_bytes());
        p[2] = if locked { 1 } else { 0 };
    })
}

pub fn build_plck_command(store_id: u16, slot_index: u16) -> Vec<u8> {
    wrap_command(b"PLCK", 8, |p| {
        p[0..2].copy_from_slice(&store_id.to_be_bytes());
        p[2..4].copy_from_slice(&slot_index.to_be_bytes());
    })
}

pub fn build_ftsd_command(
    transfer_id: u16,
    store_id: u16,
    slot_index: u16,
    uncompressed_size: u32,
    mode: u16,
) -> Vec<u8> {
    wrap_command(b"FTSD", 16, |p| {
        p[0..2].copy_from_slice(&transfer_id.to_be_bytes());
        p[2..4].copy_from_slice(&store_id.to_be_bytes());
        p[6..8].copy_from_slice(&slot_index.to_be_bytes());
        p[8..12].copy_from_slice(&uncompressed_size.to_be_bytes());
        p[12..14].copy_from_slice(&mode.to_be_bytes());
    })
}

pub fn build_ftda_command(transfer_id: u16, chunk_data: &[u8]) -> Vec<u8> {
    wrap_command(b"FTDa", 4 + chunk_data.len(), |p| {
        p[0..2].copy_from_slice(&transfer_id.to_be_bytes());
        p[2..4].copy_from_slice(&(chunk_data.len() as u16).to_be_bytes());
        p[4..4 + chunk_data.len()].copy_from_slice(chunk_data);
    })
}

pub fn build_ftfd_command(transfer_id: u16, file_name: &str, description: &str, md5: &[u8; 16]) -> Vec<u8> {
    wrap_command(b"FTFD", 212, |p| {
        p[0..2].copy_from_slice(&transfer_id.to_be_bytes());

        let nb = file_name.as_bytes();
        let nlen = nb.len().min(63);
        p[2..2 + nlen].copy_from_slice(&nb[..nlen]);

        if !description.is_empty() {
            let db = description.as_bytes();
            let dlen = db.len().min(127);
            p[66..66 + dlen].copy_from_slice(&db[..dlen]);
        }

        p[194..210].copy_from_slice(md5);
    })
}

pub fn build_mpss_still_command(media_player_index: u8, still_slot_index: u8) -> Vec<u8> {
    wrap_command(b"MPSS", 8, |p| {
        p[0] = 0x03; // Mask: SourceType (0x01) | StillIndex (0x02)
        p[1] = media_player_index;
        p[2] = 0x01; // 1 = Still
        p[3] = still_slot_index;
        p[4] = 0x00;
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kaputte oder bösartige ATEM-Antworten dürfen den Befehls-Parser nie zum Absturz bringen.
    #[test]
    fn test_command_parser_survives_random_payloads() {
        use rand::{Rng, SeedableRng};
        let state = Arc::new(Mutex::new(SharedState {
            session_id: 0,
            product_name: String::new(),
            video_mode_id: 0,
            still_slot_count: 0,
            still_slots: HashMap::new(),
            active_transfer_id: 0,
            handshake_tx: None,
            init_complete_tx: None,
            lock_obtained_tx: None,
            ftcd_tx: None,
            transfer_done_tx: None,
            pending_acks: HashMap::new(),
            diag_log: Vec::new(),
        }));
        let names: [&[u8; 4]; 9] = [b"_pin", b"_MPL", b"VidM", b"MPfe", b"InCm", b"LKOB", b"FTCD", b"FTDC", b"FTDE"];
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x4154_454d);
        for _ in 0..20_000 {
            let mut payload = Vec::new();
            for _ in 0..rng.gen_range(1..4) {
                let data_len = rng.gen_range(0..40usize);
                let declared = if rng.gen_bool(0.8) { 8 + data_len } else { rng.gen_range(0..80) };
                payload.extend_from_slice(&(declared as u16).to_be_bytes());
                payload.extend_from_slice(&[0, 0]);
                payload.extend_from_slice(names[rng.gen_range(0..names.len())]);
                payload.extend((0..data_len).map(|_| rng.gen::<u8>()));
            }
            parse_commands(&state, &payload);
        }
    }
}
