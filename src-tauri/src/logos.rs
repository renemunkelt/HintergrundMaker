//! Logo- und Bilder-Bibliothek für den Platzieren-Modus.
//!
//! Die Dateien liegen flach in `<AppData>/HintergrundMaker/logos`. Importiert werden nur
//! Bilddateien, deren Inhalt geprüft ist (PNG, JPG, WebP, GIF, BMP, SVG). Beim ZIP-Import
//! werden Ordnerpfade im Archiv ignoriert (kein Zip-Slip), Größen sind begrenzt und
//! identische Dateien werden per SHA-256 erkannt und nicht doppelt abgelegt.

use crate::settings;
use image::{ImageFormat, ImageReader};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};

pub const RASTER_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];
pub const MAX_FILE_BYTES: u64 = 40 * 1024 * 1024;
pub const MAX_SVG_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_ZIP_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_ZIP_ENTRIES: usize = 5000;
pub const MAX_DIMENSION: u32 = 12_000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogoAsset {
    /// Dateiname im Bibliotheksordner (eindeutig)
    pub id: String,
    /// Anzeigename ohne Endung
    pub name: String,
    pub mime: String,
    pub size_bytes: u64,
    pub modified_unix: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogoImportReport {
    /// IDs der neu abgelegten Dateien
    pub added: Vec<String>,
    /// Bereits vorhandene (inhaltsgleiche) Dateien
    pub duplicates: usize,
    /// Nicht unterstützte oder ungültige Dateien
    pub skipped: usize,
    /// Bei Duplikaten: IDs der vorhandenen Dateien (zum direkten Platzieren)
    pub existing: Vec<String>,
}

pub fn default_logos_dir() -> PathBuf {
    settings::app_data_dir().join("logos")
}

fn ext_of(name: &str) -> Option<String> {
    let base = base_name(name);
    let (stem, ext) = base.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

/// Letzte Pfadkomponente, egal ob `/` oder `\` als Trenner verwendet wurde.
fn base_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

pub fn is_allowed_ext(ext: &str) -> bool {
    ext == "svg" || RASTER_EXTENSIONS.contains(&ext)
}

pub fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// Prüft, ob `id` ein einfacher Dateiname der Bibliothek ist (keine Pfade, keine versteckten Dateien).
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 255
        && !id.starts_with('.')
        && !id.contains(['/', '\\', '\0'])
        && !id.contains("..")
        && ext_of(id).is_some_and(|e| is_allowed_ext(&e))
}

pub fn list_logos(dir: &Path) -> Vec<LogoAsset> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<LogoAsset> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let id = entry.file_name().to_str()?.to_string();
            if !is_valid_id(&id) {
                return None;
            }
            let ext = ext_of(&id)?;
            let name = id.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or_else(|| id.clone());
            let modified_unix = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            Some(LogoAsset {
                mime: mime_for_ext(&ext).to_string(),
                id,
                name,
                size_bytes: meta.len(),
                modified_unix,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.modified_unix
            .cmp(&a.modified_unix)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

pub fn read_logo(dir: &Path, id: &str) -> Result<Vec<u8>, String> {
    if !is_valid_id(id) {
        return Err("logos.err.notFound".to_string());
    }
    fs::read(dir.join(id)).map_err(|_| "logos.err.notFound".to_string())
}

pub fn delete_logo(dir: &Path, id: &str) -> Result<(), String> {
    if !is_valid_id(id) {
        return Err("logos.err.notFound".to_string());
    }
    fs::remove_file(dir.join(id)).map_err(|e| format!("logos.err.io|{e}"))
}

/// Prüft den Inhalt einer Bilddatei. SVGs werden nur als Bild (`<img>`) angezeigt,
/// dort führt der Browser keine Skripte aus; Entity-Deklarationen werden trotzdem abgelehnt.
pub fn validate_logo_bytes(ext: &str, bytes: &[u8]) -> Result<(), String> {
    if ext == "svg" {
        if bytes.len() as u64 > MAX_SVG_BYTES {
            return Err("zu groß".to_string());
        }
        let text = std::str::from_utf8(bytes).map_err(|_| "kein UTF-8".to_string())?;
        let lower = text.to_ascii_lowercase();
        if !lower.contains("<svg") {
            return Err("kein SVG".to_string());
        }
        if lower.contains("<!entity") {
            return Err("SVG mit Entity-Deklaration".to_string());
        }
        return Ok(());
    }
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("zu groß".to_string());
    }
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    match reader.format() {
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif | ImageFormat::Bmp) => {}
        _ => return Err("kein unterstütztes Bildformat".to_string()),
    }
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if w == 0 || h == 0 || w > MAX_DIMENSION || h > MAX_DIMENSION {
        return Err(format!("ungültige Größe {w} × {h}"));
    }
    Ok(())
}

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1",
    "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Macht aus einem beliebigen (Archiv-)Namen einen sicheren, lesbaren Dateinamen.
pub fn sanitize_file_name(raw: &str, ext: &str) -> String {
    let base = base_name(raw);
    let stem = base.rsplit_once('.').map(|(s, _)| s).unwrap_or(base);
    let cleaned: String = stem
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .collect();
    let mut stem: String = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace()).chars().take(80).collect();
    stem = stem.trim_end_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    if stem.is_empty() {
        stem = "Logo".to_string();
    }
    let first = stem.split('.').next().unwrap_or("").to_ascii_lowercase();
    if RESERVED_WINDOWS_NAMES.contains(&first.as_str()) {
        stem = format!("_{stem}");
    }
    format!("{stem}.{ext}")
}

fn unique_target(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, ext) = file_name.rsplit_once('.').unwrap_or((file_name, ""));
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .expect("unendlicher Zähler")
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

struct Importer<'a> {
    dir: &'a Path,
    /// Prüfsumme → ID der vorhandenen Datei
    hashes: Vec<([u8; 32], String)>,
    seen: HashSet<[u8; 32]>,
    report: LogoImportReport,
}

impl<'a> Importer<'a> {
    fn new(dir: &'a Path) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|e| format!("logos.err.io|{e}"))?;
        let mut hashes = Vec::new();
        let mut seen = HashSet::new();
        for asset in list_logos(dir) {
            if let Ok(bytes) = fs::read(dir.join(&asset.id)) {
                let h = sha256(&bytes);
                seen.insert(h);
                hashes.push((h, asset.id));
            }
        }
        Ok(Self { dir, hashes, seen, report: LogoImportReport::default() })
    }

    fn add_bytes(&mut self, raw_name: &str, bytes: &[u8]) -> Result<(), String> {
        let Some(ext) = ext_of(raw_name).filter(|e| is_allowed_ext(e)) else {
            self.report.skipped += 1;
            return Ok(());
        };
        if validate_logo_bytes(&ext, bytes).is_err() {
            self.report.skipped += 1;
            return Ok(());
        }
        let hash = sha256(bytes);
        if self.seen.contains(&hash) {
            self.report.duplicates += 1;
            if let Some((_, id)) = self.hashes.iter().find(|(h, _)| *h == hash) {
                if !self.report.existing.contains(id) {
                    self.report.existing.push(id.clone());
                }
            }
            return Ok(());
        }
        let ext = if ext == "jpeg" { "jpg".to_string() } else { ext };
        let target = unique_target(self.dir, &sanitize_file_name(raw_name, &ext));
        let id = target
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "logos.err.io|Dateiname".to_string())?
            .to_string();
        let tmp = self.dir.join(format!(".{id}.part"));
        let write = (|| -> std::io::Result<()> {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&tmp, &target)
        })();
        if let Err(e) = write {
            let _ = fs::remove_file(&tmp);
            return Err(format!("logos.err.io|{e}"));
        }
        self.seen.insert(hash);
        self.hashes.push((hash, id.clone()));
        self.report.added.push(id);
        Ok(())
    }

    fn add_path(&mut self, path: &Path) -> Result<(), String> {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let meta = match fs::metadata(path) {
            Ok(m) if m.is_file() => m,
            _ => {
                self.report.skipped += 1;
                return Ok(());
            }
        };
        if ext_of(&name).as_deref() == Some("zip") {
            let file = fs::File::open(path).map_err(|e| format!("logos.err.io|{e}"))?;
            return self.add_zip(file);
        }
        if meta.len() > MAX_FILE_BYTES {
            self.report.skipped += 1;
            return Ok(());
        }
        let bytes = fs::read(path).map_err(|e| format!("logos.err.io|{e}"))?;
        self.add_bytes(&name, &bytes)
    }

    fn add_zip<R: Read + Seek>(&mut self, reader: R) -> Result<(), String> {
        let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("logos.err.zip|{e}"))?;
        if archive.len() > MAX_ZIP_ENTRIES {
            return Err("logos.err.zipTooLarge".to_string());
        }
        let mut total: u64 = 0;
        for i in 0..archive.len() {
            let mut entry = match archive.by_index(i) {
                Ok(e) => e,
                Err(_) => {
                    self.report.skipped += 1;
                    continue;
                }
            };
            if entry.is_dir() {
                continue;
            }
            let full_name = match entry.name() {
                Ok(n) => n.to_string(),
                Err(_) => {
                    self.report.skipped += 1;
                    continue;
                }
            };
            let base = base_name(&full_name).to_string();
            if base.is_empty() || base.starts_with('.') || full_name.contains("__MACOSX") {
                continue;
            }
            let Some(ext) = ext_of(&base).filter(|e| is_allowed_ext(e)) else {
                self.report.skipped += 1;
                continue;
            };
            let limit = if ext == "svg" { MAX_SVG_BYTES } else { MAX_FILE_BYTES };
            if entry.size() > limit {
                self.report.skipped += 1;
                continue;
            }
            // Nie mehr lesen als erlaubt, auch wenn die Größenangabe im Archiv lügt
            let mut bytes = Vec::new();
            if entry.by_ref().take(limit + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > limit {
                self.report.skipped += 1;
                continue;
            }
            total += bytes.len() as u64;
            if total > MAX_ZIP_TOTAL_BYTES {
                return Err("logos.err.zipTooLarge".to_string());
            }
            self.add_bytes(&base, &bytes)?;
        }
        Ok(())
    }
}

/// Legt Bilddateien und ZIP-Inhalte in der Bibliothek ab.
pub fn import_paths(dir: &Path, paths: &[PathBuf]) -> Result<LogoImportReport, String> {
    let mut importer = Importer::new(dir)?;
    for p in paths {
        importer.add_path(p)?;
    }
    Ok(importer.report)
}

/// Legt eine einzelne Datei aus dem Speicher ab (z. B. aus der Zwischenablage).
pub fn import_bytes(dir: &Path, name: &str, bytes: &[u8]) -> Result<LogoImportReport, String> {
    let mut importer = Importer::new(dir)?;
    if ext_of(name).as_deref() == Some("zip") {
        importer.add_zip(Cursor::new(bytes))?;
    } else {
        importer.add_bytes(name, bytes)?;
    }
    Ok(importer.report)
}

/// Schreibt alle Dateien der Bibliothek flach in eine ZIP-Datei (zum Teilen).
pub fn export_zip(dir: &Path, target: &Path) -> Result<usize, String> {
    let assets = list_logos(dir);
    if assets.is_empty() {
        return Err("logos.err.exportEmpty".to_string());
    }
    let tmp = target.with_file_name(format!(
        ".{}.part",
        target.file_name().and_then(|n| n.to_str()).unwrap_or("logos.zip")
    ));
    let result = (|| -> Result<(), String> {
        let file = fs::File::create(&tmp).map_err(|e| format!("logos.err.io|{e}"))?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644);
        for asset in &assets {
            let bytes = fs::read(dir.join(&asset.id)).map_err(|e| format!("logos.err.io|{e}"))?;
            zip.start_file(asset.id.as_str(), options).map_err(|e| format!("logos.err.zip|{e}"))?;
            zip.write_all(&bytes).map_err(|e| format!("logos.err.io|{e}"))?;
        }
        zip.finish().map_err(|e| format!("logos.err.zip|{e}"))?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if target.exists() {
        fs::remove_file(target).map_err(|e| format!("logos.err.io|{e}"))?;
    }
    fs::rename(&tmp, target).map_err(|e| format!("logos.err.io|{e}"))?;
    Ok(assets.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use zip::write::SimpleFileOptions;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hgm_logos_{name}_{}", rand::random::<u32>()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn png_bytes(w: u32, h: u32, color: [u8; 4]) -> Vec<u8> {
        let img = RgbaImage::from_pixel(w, h, Rgba(color));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn zip_with(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn test_sanitize_file_name() {
        assert_eq!(sanitize_file_name("../../etc/evil.png", "png"), "evil.png");
        assert_eq!(sanitize_file_name("C:\\Users\\x\\Logo: Kirche?.PNG", "png"), "Logo Kirche.png");
        assert_eq!(sanitize_file_name("CON.png", "png"), "_CON.png");
        assert_eq!(sanitize_file_name("....png", "png"), "Logo.png");
        assert_eq!(sanitize_file_name("  .hidden  .svg", "svg"), "hidden.svg");
    }

    #[test]
    fn test_valid_ids() {
        assert!(is_valid_id("Logo.png"));
        assert!(is_valid_id("Mein Logo (2).svg"));
        assert!(!is_valid_id("../x.png"));
        assert!(!is_valid_id("a/b.png"));
        assert!(!is_valid_id(".x.png"));
        assert!(!is_valid_id("x.exe"));
        assert!(!is_valid_id("x.png.part"));
    }

    #[test]
    fn test_validate_rejects_fake_images() {
        assert!(validate_logo_bytes("png", &png_bytes(4, 4, [255, 0, 0, 255])).is_ok());
        assert!(validate_logo_bytes("png", b"MZ\x90\x00 not an image").is_err());
        assert!(validate_logo_bytes("svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_ok());
        assert!(validate_logo_bytes("svg", b"<!DOCTYPE x [<!ENTITY a 'b'>]><svg/>").is_err());
        assert!(validate_logo_bytes("svg", b"hello").is_err());
    }

    #[test]
    fn test_zip_import_is_flat_safe_and_deduplicated() {
        let dir = temp_dir("zip");
        let red = png_bytes(8, 8, [255, 0, 0, 255]);
        let blue = png_bytes(8, 8, [0, 0, 255, 255]);
        let zip = zip_with(&[
            ("../../../evil.png", red.clone()),
            ("logos/blau.png", blue.clone()),
            ("logos/kopie-von-rot.png", red.clone()),
            ("readme.txt", b"hallo".to_vec()),
            ("programm.exe", b"MZ".to_vec()),
            ("fake.png", b"MZ not a png".to_vec()),
            ("__MACOSX/._blau.png", b"junk".to_vec()),
            ("logo.svg", b"<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'/>".to_vec()),
        ]);
        let report = import_bytes(&dir, "paket.zip", &zip).unwrap();
        assert_eq!(report.added, vec!["evil.png", "blau.png", "logo.svg"]);
        assert_eq!(report.duplicates, 1);
        assert_eq!(report.skipped, 3);

        // Nichts außerhalb des Bibliotheksordners, keine Unterordner, keine fremden Dateien
        let mut names: Vec<String> =
            fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort();
        assert_eq!(names, vec!["blau.png", "evil.png", "logo.svg"]);
        assert!(!dir.parent().unwrap().join("evil.png").exists());

        // Erneuter Import: alles Duplikate
        let again = import_bytes(&dir, "paket.zip", &zip).unwrap();
        assert!(again.added.is_empty());
        assert_eq!(again.duplicates, 4);
        assert_eq!(list_logos(&dir).len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_name_collision_gets_suffix() {
        let dir = temp_dir("collide");
        let a = import_bytes(&dir, "Logo.png", &png_bytes(4, 4, [1, 2, 3, 255])).unwrap();
        let b = import_bytes(&dir, "Logo.png", &png_bytes(4, 4, [9, 9, 9, 255])).unwrap();
        assert_eq!(a.added, vec!["Logo.png"]);
        assert_eq!(b.added, vec!["Logo (2).png"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_export_and_reimport_roundtrip() {
        let src = temp_dir("export_src");
        let dst = temp_dir("export_dst");
        import_bytes(&src, "Rot.png", &png_bytes(4, 4, [255, 0, 0, 255])).unwrap();
        import_bytes(&src, "Grün.png", &png_bytes(4, 4, [0, 255, 0, 255])).unwrap();
        let zip_path = dst.join("Bibliothek.zip");
        assert_eq!(export_zip(&src, &zip_path).unwrap(), 2);

        let lib = dst.join("lib");
        let report = import_paths(&lib, &[zip_path.clone()]).unwrap();
        assert_eq!(report.added.len(), 2);
        let mut names: Vec<String> = list_logos(&lib).into_iter().map(|a| a.id).collect();
        names.sort();
        assert_eq!(names, vec!["Grün.png", "Rot.png"]);
        assert_eq!(read_logo(&lib, "Rot.png").unwrap(), png_bytes(4, 4, [255, 0, 0, 255]));
        assert!(read_logo(&lib, "../Bibliothek.zip").is_err());

        delete_logo(&lib, "Rot.png").unwrap();
        assert_eq!(list_logos(&lib).len(), 1);
        assert_eq!(export_zip(&temp_dir("empty"), &dst.join("leer.zip")).unwrap_err(), "logos.err.exportEmpty");
        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&dst);
    }
}
