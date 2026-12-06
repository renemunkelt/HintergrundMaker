//! LaMa-Modell: Download (nur HTTPS von Huggingface, feste Revision, SHA-256-Prüfung),
//! Laden mit tract (reines Rust, fest eingebaut) und Ausführen auf 512 × 512 Pixeln.
//!
//! Zur Laufzeit wird ausschließlich diese eine ONNX-Datei geladen, nie ausführbarer Code
//! und nie Pickle-Formate.

use image::{GrayImage, Rgb, RgbImage};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tract_linalg::multithread::{multithread_tract_scope, Executor};
use tract_onnx::pb::{ModelProto, TensorProto};
use tract_onnx::prelude::*;

use super::regions::TILE;

/// Feste Modellquelle: LaMa (big-lama), Gewichte int4/int8, Apache 2.0.
/// https://huggingface.co/othytenk/lama-int4-int8 (quantisierte Fassung von Carve/LaMa-ONNX)
pub struct ModelSpec {
    pub repo: &'static str,
    pub revision: &'static str,
    pub file_name: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

pub const LAMA: ModelSpec = ModelSpec {
    repo: "othytenk/lama-int4-int8",
    revision: "b52ebb642126086fe3da1524a3b1d7629ae4c6a9",
    file_name: "lama_int4_int8_r4.onnx",
    sha256: "4e3b78a253eb4abf21896811c928ffa91214b916e5d6ced24cecdd7999b4aaa1",
    size: 36_931_151,
};

impl ModelSpec {
    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, self.file_name
        )
    }
}

/// `%APPDATA%\HintergrundMaker\models` bzw. `~/Library/Application Support/HintergrundMaker/models`
pub fn default_models_dir() -> PathBuf {
    crate::settings::app_data_dir().join("models")
}

pub fn model_path(dir: &Path) -> PathBuf {
    dir.join(LAMA.file_name)
}

/// Schnelle Prüfung ohne Hash (Größe stimmt). Die vollständige SHA-256-Prüfung erfolgt
/// vor jedem Laden.
pub fn is_installed(dir: &Path) -> bool {
    fs::metadata(model_path(dir))
        .map(|m| m.is_file() && m.len() == LAMA.size)
        .unwrap_or(false)
}

fn sha256_hex(bytes: impl AsRef<[u8]>) -> String {
    let digest = Sha256::digest(bytes.as_ref());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Nur HTTPS zu Huggingface (huggingface.co) und dessen CDN (*.hf.co) ist erlaubt.
pub fn is_allowed_download_url(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    if uri.scheme_str() != Some("https") || uri.port_u16().is_some_and(|p| p != 443) {
        return false;
    }
    let Some(host) = uri.host().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    host == "huggingface.co"
        || host.ends_with(".huggingface.co")
        || host == "hf.co"
        || host.ends_with(".hf.co")
}

fn map_net_error(err: ureq::Error) -> String {
    use ureq::Error as E;
    match err {
        E::HostNotFound | E::ConnectionFailed | E::Timeout(_) | E::Io(_) => {
            format!("inpaint.err.offline|{err}")
        }
        E::StatusCode(code) => format!("inpaint.err.http|{code}"),
        other => format!("inpaint.err.download|{other}"),
    }
}

/// Lädt das Modell herunter: zuerst in eine temporäre Datei, SHA-256 prüfen, dann umbenennen.
/// `progress(empfangen, gesamt)` wird regelmäßig aufgerufen.
pub fn download_model(dir: &Path, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let final_path = model_path(dir);
    if is_installed(dir) && verify_model_file(&final_path).is_ok() {
        return Ok(final_path);
    }
    fs::create_dir_all(dir).map_err(|e| format!("inpaint.err.io|{e}"))?;

    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .user_agent(concat!("HintergrundMaker/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();

    // Umleitungen von Hand verfolgen, damit jedes Ziel geprüft wird
    let mut url = LAMA.url();
    let mut response = None;
    for _ in 0..6 {
        if !is_allowed_download_url(&url) {
            return Err(format!("inpaint.err.download|blocked: {url}"));
        }
        let res = agent.get(&url).call().map_err(map_net_error)?;
        let status = res.status().as_u16();
        if (300..400).contains(&status) {
            let location = res
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "inpaint.err.download|redirect".to_string())?;
            url = if location.starts_with('/') {
                let base = url.parse::<ureq::http::Uri>().map_err(|e| format!("inpaint.err.download|{e}"))?;
                format!("https://{}{}", base.host().unwrap_or_default(), location)
            } else {
                location.to_string()
            };
            continue;
        }
        if status != 200 {
            return Err(format!("inpaint.err.http|{status}"));
        }
        response = Some(res);
        break;
    }
    let response = response.ok_or_else(|| "inpaint.err.download|redirects".to_string())?;

    if let Some(len) = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    {
        if len != LAMA.size {
            return Err(format!("inpaint.err.download|size {len}"));
        }
    }

    let part_path = dir.join(format!("{}.part", LAMA.file_name));
    let result = (|| -> Result<(), String> {
        let mut file = fs::File::create(&part_path).map_err(|e| format!("inpaint.err.io|{e}"))?;
        let mut reader = response.into_body().into_with_config().limit(LAMA.size + 1).reader();
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut received: u64 = 0;
        progress(0, LAMA.size);
        loop {
            let n = reader.read(&mut buf).map_err(|e| format!("inpaint.err.offline|{e}"))?;
            if n == 0 {
                break;
            }
            received += n as u64;
            if received > LAMA.size {
                return Err("inpaint.err.download|size".to_string());
            }
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n]).map_err(|e| format!("inpaint.err.io|{e}"))?;
            progress(received, LAMA.size);
        }
        file.sync_all().map_err(|e| format!("inpaint.err.io|{e}"))?;
        drop(file);
        if received != LAMA.size {
            return Err("inpaint.err.offline|incomplete".to_string());
        }
        let hex: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if hex != LAMA.sha256 {
            return Err("inpaint.err.checksum".to_string());
        }
        Ok(())
    })();

    if let Err(e) = result {
        let _ = fs::remove_file(&part_path);
        return Err(e);
    }
    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path).map_err(|e| {
        let _ = fs::remove_file(&part_path);
        format!("inpaint.err.io|{e}")
    })?;
    Ok(final_path)
}

/// Prüft die SHA-256 der Modelldatei. Stimmt sie nicht, wird die Datei gelöscht.
pub fn verify_model_file(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = fs::read(path).map_err(|_| "inpaint.err.modelMissing".to_string())?;
    if bytes.len() as u64 != LAMA.size || sha256_hex(&bytes) != LAMA.sha256 {
        let _ = fs::remove_file(path);
        return Err("inpaint.err.checksum".to_string());
    }
    Ok(bytes)
}

// ==================== GEWICHTE ENTPACKEN (int4/int8 -> fp16) ====================

const DT_FLOAT: i32 = 1;
const DT_INT8: i32 = 3;
const DT_FLOAT16: i32 = 10;
const DT_INT4: i32 = 22;

fn element_count(t: &TensorProto) -> usize {
    t.dims.iter().map(|&d| d.max(0) as usize).product()
}

fn quantized_values(t: &TensorProto) -> Result<Vec<i8>, String> {
    let n = element_count(t);
    let bytes: Vec<u8> = if !t.raw_data.is_empty() {
        t.raw_data.clone()
    } else {
        t.int32_data.iter().map(|&v| v as u8).collect()
    };
    let values: Vec<i8> = match t.data_type {
        DT_INT8 => bytes.into_iter().map(|b| b as i8).collect(),
        // INT4: zwei Werte pro Byte, erster Wert im unteren Halbbyte, vorzeichenbehaftet
        DT_INT4 => bytes
            .into_iter()
            .flat_map(|b| [((b << 4) as i8) >> 4, (b as i8) >> 4])
            .take(n)
            .collect(),
        other => return Err(format!("Gewichtstyp {other} nicht unterstützt")),
    };
    if values.len() != n {
        return Err(format!("Gewichtsdaten unvollständig ({} von {n})", values.len()));
    }
    Ok(values)
}

fn scale_values(t: &TensorProto) -> Result<Vec<f32>, String> {
    match t.data_type {
        DT_FLOAT if !t.raw_data.is_empty() => Ok(t
            .raw_data
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect()),
        DT_FLOAT => Ok(t.float_data.clone()),
        DT_FLOAT16 if !t.raw_data.is_empty() => Ok(t
            .raw_data
            .chunks_exact(2)
            .map(|c| f16::from_bits(u16::from_le_bytes([c[0], c[1]])).to_f32())
            .collect()),
        DT_FLOAT16 => Ok(t.int32_data.iter().map(|&v| f16::from_bits(v as u16).to_f32()).collect()),
        other => Err(format!("Skalentyp {other} nicht unterstützt")),
    }
}

/// Ersetzt jeden `DequantizeLinear`-Knoten, dessen Eingaben feste Gewichte sind, durch das
/// fertig entpackte Gewicht (blockweise, symmetrisch, ONNX-Opset 21). Genau das macht
/// ONNX Runtime mit `session.disable_quant_qdq = 1` beim Laden; danach rechnet das Modell
/// wie die fp32-Fassung. Unbekannte Varianten führen zu einem Fehler statt zu falschen Werten.
pub fn fold_weight_dequantization(model: &mut ModelProto) -> Result<usize, String> {
    let graph = model.graph.as_mut().ok_or("ONNX ohne Graph")?;
    let index: HashMap<String, usize> = graph
        .initializer
        .iter()
        .enumerate()
        .map(|(i, t)| (t.name.clone(), i))
        .collect();

    let mut folded = Vec::new();
    let mut removed = HashSet::new();
    for (node_idx, node) in graph.node.iter().enumerate() {
        if node.op_type != "DequantizeLinear" || !node.domain.is_empty() {
            continue;
        }
        let (Some(&xi), Some(&si)) = (
            node.input.first().and_then(|n| index.get(n)),
            node.input.get(1).and_then(|n| index.get(n)),
        ) else {
            continue;
        };
        if node.input.get(2).is_some_and(|zp| !zp.is_empty()) {
            return Err(format!("{}: Nullpunkt nicht unterstützt", node.name));
        }
        let mut axis = 1i64;
        let mut block = 0i64;
        for a in &node.attribute {
            match a.name.as_str() {
                "axis" => axis = a.i,
                "block_size" => block = a.i,
                _ => {}
            }
        }
        let x = &graph.initializer[xi];
        let s = &graph.initializer[si];
        if x.dims.len() != 2 || s.dims.len() != 2 || axis != 1 || block <= 0 {
            return Err(format!("{}: Quantisierungsform nicht unterstützt", node.name));
        }
        let rows = x.dims[0] as usize;
        let cols = x.dims[1] as usize;
        let block = block as usize;
        let blocks = s.dims[1] as usize;
        if s.dims[0] as usize != rows || blocks != cols.div_ceil(block) {
            return Err(format!("{}: Skalenform passt nicht", node.name));
        }
        let q = quantized_values(x)?;
        let sc = scale_values(s)?;

        // Ausgabetyp = Typ der Skala (hier fp16), wie in der ONNX-Spezifikation
        let mut raw = Vec::with_capacity(rows * cols * if s.data_type == DT_FLOAT16 { 2 } else { 4 });
        for r in 0..rows {
            for c in 0..cols {
                let v = q[r * cols + c] as f32 * sc[r * blocks + c / block];
                if s.data_type == DT_FLOAT16 {
                    raw.extend_from_slice(&f16::from_f32(v).to_bits().to_le_bytes());
                } else {
                    raw.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        folded.push(TensorProto {
            name: node.output[0].clone(),
            dims: x.dims.clone(),
            data_type: s.data_type,
            raw_data: raw,
            ..Default::default()
        });
        removed.insert(node_idx);
    }

    let count = removed.len();
    let mut i = 0;
    graph.node.retain(|_| {
        let keep = !removed.contains(&i);
        i += 1;
        keep
    });
    let used: HashSet<String> = graph
        .node
        .iter()
        .flat_map(|n| n.input.iter().cloned())
        .chain(graph.output.iter().map(|o| o.name.clone()))
        .collect();
    graph.initializer.retain(|t| used.contains(&t.name));
    graph.initializer.extend(folded);
    Ok(count)
}

// ==================== INFERENZ ====================

pub struct LamaEngine {
    plan: Arc<TypedRunnableModel>,
    executor: Executor,
}

impl LamaEngine {
    /// Lädt das geprüfte Modell (dauert einige Sekunden, nur im Hintergrund-Thread aufrufen).
    pub fn load(path: &Path) -> Result<Self, String> {
        if path.extension().and_then(|e| e.to_str()) != Some("onnx") {
            return Err("inpaint.err.modelLoad|onnx".to_string());
        }
        let bytes = verify_model_file(path)?;
        let load_err = |e: String| format!("inpaint.err.modelLoad|{e}");

        let onnx = tract_onnx::onnx();
        let mut proto = onnx
            .proto_model_for_read(&mut bytes.as_slice())
            .map_err(|e| load_err(e.to_string()))?;
        drop(bytes);
        fold_weight_dequantization(&mut proto).map_err(load_err)?;

        let plan = (|| -> TractResult<Arc<TypedRunnableModel>> {
            let mut model = onnx.model_for_proto_model(&proto)?;
            model.set_input_fact(0, f32::fact([1, 3, TILE as usize, TILE as usize]).into())?;
            model.set_input_fact(1, f32::fact([1, 1, TILE as usize, TILE as usize]).into())?;
            model.into_optimized()?.into_runnable()
        })()
        .map_err(|e| load_err(e.to_string()))?;

        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 16);
        Ok(Self { plan, executor: Executor::multithread_with_name(threads, "hgm-inpaint") })
    }

    /// Füllt die Löcher (Maske ≠ 0) eines 512 × 512-Ausschnitts.
    pub fn inpaint_tile(&self, rgb: &RgbImage, mask: &GrayImage) -> Result<RgbImage, String> {
        let n = TILE as usize;
        if rgb.dimensions() != (TILE, TILE) || mask.dimensions() != (TILE, TILE) {
            return Err("inpaint.err.model|input size".to_string());
        }
        let mut img_data = vec![0f32; 3 * n * n];
        for (i, px) in rgb.pixels().enumerate() {
            for c in 0..3 {
                img_data[c * n * n + i] = px.0[c] as f32 / 255.0;
            }
        }
        let mask_data: Vec<f32> = mask.pixels().map(|p| if p.0[0] != 0 { 1.0 } else { 0.0 }).collect();

        let image = Tensor::from_shape(&[1, 3, n, n], &img_data).map_err(|e| format!("inpaint.err.model|{e}"))?;
        let mask_t = Tensor::from_shape(&[1, 1, n, n], &mask_data).map_err(|e| format!("inpaint.err.model|{e}"))?;
        let outputs = multithread_tract_scope(self.executor.clone(), || {
            self.plan.run(tvec!(image.into_tvalue(), mask_t.into_tvalue()))
        })
        .map_err(|e| format!("inpaint.err.model|{e}"))?;

        // Ausgabe: [1, 3, 512, 512], Werte bereits 0..255
        let out = outputs[0]
            .to_plain_array_view::<f32>()
            .map_err(|e| format!("inpaint.err.model|{e}"))?;
        if out.shape() != [1, 3, n, n] {
            return Err(format!("inpaint.err.model|output {:?}", out.shape()));
        }
        let mut result = RgbImage::new(TILE, TILE);
        for y in 0..n {
            for x in 0..n {
                let v = |c: usize| out[[0, c, y, x]].round().clamp(0.0, 255.0) as u8;
                result.put_pixel(x as u32, y as u32, Rgb([v(0), v(1), v(2)]));
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Luma, Rgba, RgbaImage};
    use tract_onnx::pb::{AttributeProto, GraphProto, NodeProto};

    /// 5×7-Pixelschrift für den synthetischen Testtext
    fn glyph(c: char) -> [u8; 7] {
        match c {
            'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
            'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
            'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
            'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
            'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
            'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
            _ => [0; 7],
        }
    }

    fn draw_text(img: &mut RgbaImage, text: &str, x0: u32, y0: u32, scale: u32) -> Vec<(u32, u32)> {
        let mut pixels = Vec::new();
        for (i, c) in text.chars().enumerate() {
            let g = glyph(c);
            for (row, bits) in g.iter().enumerate() {
                for col in 0..5 {
                    if bits & (0x10 >> col) != 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let x = x0 + (i as u32 * 6 + col) * scale + dx;
                                let y = y0 + row as u32 * scale + dy;
                                img.put_pixel(x, y, Rgba([255, 255, 255, 255]));
                                pixels.push((x, y));
                            }
                        }
                    }
                }
            }
        }
        pixels
    }

    /// Lädt das echte Modell (Download nach `HGM_MODEL_DIR`, falls noch nicht vorhanden, immer
    /// mit SHA-256-Prüfung) und bereinigt einen Farbverlauf mit weißer Schrift.
    /// In CI: `cargo test --profile modeltest -- --ignored inpaint`
    #[test]
    #[ignore = "lädt das KI-Modell (37 MB), läuft in CI mit --ignored"]
    fn test_real_model_removes_white_text_from_gradient() {
        let dir = std::env::var("HGM_MODEL_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir().join("hgm_model_cache"));
        let t0 = std::time::Instant::now();
        let path = download_model(&dir, |_, _| {}).expect("Modell-Download");
        verify_model_file(&path).expect("SHA-256 der Modelldatei");
        println!("Modell bereit nach {:?}", t0.elapsed());

        let t1 = std::time::Instant::now();
        let engine = LamaEngine::load(&path).expect("Modell laden");
        println!("Modell geladen in {:?}", t1.elapsed());

        let (w, h) = (1280u32, 720u32);
        let clean = RgbaImage::from_fn(w, h, |x, y| {
            Rgba([
                (30 + x * 90 / w) as u8,
                (40 + y * 120 / h) as u8,
                (200 - (x + y) * 100 / (w + h)) as u8,
                255,
            ])
        });
        let mut base = clean.clone();
        let mut text_px = draw_text(&mut base, "LOGO", 80, 70, 9);
        text_px.extend(draw_text(&mut base, "TEXT", 760, 520, 12));

        // Maske wie mit dem Pinsel: Schrift plus 4 Pixel Rand
        let mut mask = GrayImage::new(w, h);
        for &(x, y) in &text_px {
            for yy in y.saturating_sub(4)..(y + 5).min(h) {
                for xx in x.saturating_sub(4)..(x + 5).min(w) {
                    mask.put_pixel(xx, yy, Luma([255]));
                }
            }
        }

        let t2 = std::time::Instant::now();
        let mut regions = 0;
        let out = crate::inpaint::regions::inpaint_regions(
            &base,
            &mask,
            |rgb, m| engine.inpaint_tile(rgb, m),
            |_, n| regions = n,
        )
        .expect("Bereinigen");
        println!("{regions} Bereiche bereinigt in {:?}", t2.elapsed());
        assert_eq!(regions, 2);

        let mut masked = 0usize;
        let mut changed = 0usize;
        let mut white_left = 0usize;
        let mut err_sum = 0f64;
        for (x, y, px) in out.enumerate_pixels() {
            if mask.get_pixel(x, y).0[0] == 0 {
                assert_eq!(px, base.get_pixel(x, y), "unmaskiertes Pixel {x},{y} verändert");
                continue;
            }
            masked += 1;
            if px != base.get_pixel(x, y) {
                changed += 1;
            }
            if px.0[..3].iter().all(|&v| v > 220) {
                white_left += 1;
            }
            let c = clean.get_pixel(x, y).0;
            err_sum += (0..3).map(|i| (px.0[i] as f64 - c[i] as f64).abs()).sum::<f64>() / 3.0;
        }
        let mean_err = err_sum / masked as f64;
        println!("maskiert {masked}, verändert {changed}, weiß übrig {white_left}, mittlere Abweichung zum Verlauf {mean_err:.2}");
        assert!(changed as f64 > masked as f64 * 0.9, "maskierter Bereich kaum verändert");
        assert!(white_left as f64 <= masked as f64 * 0.002, "Schrift nicht entfernt");
        assert!(mean_err < 12.0, "Füllung passt nicht zum Farbverlauf ({mean_err:.2})");

        if let Ok(out_dir) = std::env::var("HGM_TEST_OUTPUT") {
            let _ = fs::create_dir_all(&out_dir);
            let _ = base.save(Path::new(&out_dir).join("inpaint_input.png"));
            let _ = out.save(Path::new(&out_dir).join("inpaint_output.png"));
        }
    }

    #[test]
    fn test_download_url_allowlist() {
        assert!(is_allowed_download_url(&LAMA.url()));
        assert!(LAMA.url().contains(LAMA.revision));
        assert!(is_allowed_download_url("https://us.aws.cdn.hf.co/xet-bridge-us/abc?x=1"));
        assert!(is_allowed_download_url("https://cdn-lfs.huggingface.co/repos/a/b"));
        assert!(!is_allowed_download_url("http://huggingface.co/x"));
        assert!(!is_allowed_download_url("https://huggingface.co.evil.com/x"));
        assert!(!is_allowed_download_url("https://evilhf.co/x"));
        assert!(!is_allowed_download_url("https://huggingface.co:8443/x"));
        assert!(!is_allowed_download_url("https://example.com/lama.onnx"));
    }

    #[test]
    fn test_verify_rejects_and_deletes_tampered_file() {
        let dir = std::env::temp_dir().join(format!("hgm_model_{}", rand::random::<u32>()));
        fs::create_dir_all(&dir).unwrap();
        let p = model_path(&dir);
        fs::write(&p, b"kein echtes Modell").unwrap();
        assert!(!is_installed(&dir));
        assert_eq!(verify_model_file(&p).unwrap_err(), "inpaint.err.checksum");
        assert!(!p.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_fold_blockwise_int4_and_int8_weights() {
        // int4: Werte [-8, 7, 1, -1, 3, 0] in 2 Zeilen à 3, Blockgröße 2 -> 2 Blöcke pro Zeile
        let nib = |v: i8| (v as u8) & 0x0F;
        let vals: [i8; 6] = [-8, 7, 1, -1, 3, 0];
        let packed: Vec<u8> = vals.chunks(2).map(|p| nib(p[0]) | (nib(p[1]) << 4)).collect();
        let scales = [0.5f32, 2.0, 1.0, 0.25];
        let int4 = TensorProto { name: "w4".into(), dims: vec![2, 3], data_type: DT_INT4, raw_data: packed, ..Default::default() };
        let s4 = TensorProto {
            name: "s4".into(),
            dims: vec![2, 2],
            data_type: DT_FLOAT16,
            raw_data: scales.iter().flat_map(|v| f16::from_f32(*v).to_bits().to_le_bytes()).collect(),
            ..Default::default()
        };
        let int8 = TensorProto { name: "w8".into(), dims: vec![1, 2], data_type: DT_INT8, raw_data: vec![200u8, 5], ..Default::default() };
        let s8 = TensorProto { name: "s8".into(), dims: vec![1, 1], data_type: DT_FLOAT, raw_data: 0.1f32.to_le_bytes().to_vec(), ..Default::default() };
        let dq = |x: &str, s: &str, out: &str, block: i64| NodeProto {
            op_type: "DequantizeLinear".into(),
            name: out.into(),
            input: vec![x.into(), s.into()],
            output: vec![out.into()],
            attribute: vec![
                AttributeProto { name: "axis".into(), i: 1, r#type: 2, ..Default::default() },
                AttributeProto { name: "block_size".into(), i: block, r#type: 2, ..Default::default() },
            ],
            ..Default::default()
        };
        let cast = |i: &str, o: &str| NodeProto { op_type: "Cast".into(), input: vec![i.into()], output: vec![o.into()], ..Default::default() };
        let mut model = ModelProto {
            graph: Some(GraphProto {
                node: vec![dq("w4", "s4", "d4", 2), dq("w8", "s8", "d8", 2), cast("d4", "o4"), cast("d8", "o8")],
                initializer: vec![int4, s4, int8, s8],
                ..Default::default()
            }),
            ..Default::default()
        };

        assert_eq!(fold_weight_dequantization(&mut model).unwrap(), 2);
        let g = model.graph.unwrap();
        assert_eq!(g.node.len(), 2);
        assert!(g.node.iter().all(|n| n.op_type == "Cast"));
        let names: Vec<&str> = g.initializer.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["d4", "d8"]);

        let d4 = scale_values(&g.initializer[0]).unwrap();
        assert_eq!(g.initializer[0].data_type, DT_FLOAT16);
        assert_eq!(d4, vec![-4.0, 3.5, 2.0, -1.0, 3.0, 0.0]);
        let d8 = scale_values(&g.initializer[1]).unwrap();
        assert!((d8[0] - (-5.6)).abs() < 1e-5 && (d8[1] - 0.5).abs() < 1e-6);
    }
}
