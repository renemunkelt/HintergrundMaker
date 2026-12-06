use crate::imaging;
use crate::library;
use crate::models::{AppSettings, ExportImageFormat, ExportPlan, FolderStructureMode};
use image::DynamicImage;
use std::fs;
use std::path::{Path, PathBuf};

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL",
    "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
    "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub fn sanitize_file_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        let invalid = matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || ch.is_control();
        out.push(if invalid { '_' } else { ch });
    }

    // Mehrfache Leerzeichen und Unterstriche normalisieren
    let mut collapsed = String::with_capacity(out.len());
    let mut prev_space = false;
    let mut prev_under = false;
    for ch in out.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                collapsed.push(' ');
            }
            prev_space = true;
            prev_under = false;
        } else if ch == '_' {
            if !prev_under {
                collapsed.push('_');
            }
            prev_under = true;
            prev_space = false;
        } else {
            collapsed.push(ch);
            prev_space = false;
            prev_under = false;
        }
    }

    let cleaned = collapsed.trim_matches(|c: char| c == ' ' || c == '.').to_string();
    if cleaned.is_empty() {
        return String::new();
    }

    if RESERVED_WINDOWS_NAMES.iter().any(|r| r.eq_ignore_ascii_case(&cleaned)) {
        format!("{cleaned}_BG")
    } else {
        cleaned
    }
}

pub fn determine_output_extension(source_ext: Option<&str>, format: ExportImageFormat) -> String {
    match format {
        ExportImageFormat::Png => ".png".to_string(),
        ExportImageFormat::Jpeg => ".jpg".to_string(),
        ExportImageFormat::KeepOriginal => {
            if let Some(ext) = source_ext {
                let lower = ext.trim_start_matches('.').to_ascii_lowercase();
                if matches!(lower.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "tif" | "tiff") {
                    return format!(".{lower}");
                }
            }
            ".png".to_string()
        }
    }
}

pub fn get_next_auto_number_name(settings: &AppSettings) -> String {
    let out_dir = Path::new(&settings.output_directory);
    let existing = library::scan_existing_base_names(out_dir);
    let prefix = sanitize_file_name(&settings.auto_number_prefix);
    let prefix_lower = prefix.to_lowercase();
    let digits = settings.auto_number_digits.clamp(1, 6) as usize;

    let mut max_num: u64 = 0;
    for name in &existing {
        if let Some(rest) = name.strip_prefix(&prefix_lower) {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(n) = rest.parse::<u64>() {
                    if n > max_num {
                        max_num = n;
                    }
                }
            }
        }
    }

    let mut next = max_num + 1;
    loop {
        let candidate = format!("{prefix}{next:0digits$}");
        if !existing.contains(&candidate.to_lowercase()) {
            return candidate;
        }
        next += 1;
    }
}

pub fn build_export_plan(
    requested_name: &str,
    source_ext: Option<&str>,
    settings: &AppSettings,
) -> ExportPlan {
    let next_auto = get_next_auto_number_name(settings);
    let clean_name = sanitize_file_name(requested_name);
    let base_name = if clean_name.is_empty() {
        next_auto.clone()
    } else {
        clean_name
    };

    let ext = determine_output_extension(source_ext, settings.export_format);
    let root = PathBuf::from(&settings.output_directory);

    let (target_dir, main_path, key_path) = match settings.folder_structure {
        FolderStructureMode::FlatInOutputFolder => (
            root.clone(),
            root.join(format!("{base_name}_Main{ext}")),
            root.join(format!("{base_name}_Key{ext}")),
        ),
        FolderStructureMode::SeparateMainAndKeyFolders => (
            root.clone(),
            root.join("Main").join(format!("{base_name}_Main{ext}")),
            root.join("Key").join(format!("{base_name}_Key{ext}")),
        ),
        FolderStructureMode::SubfolderPerBackground => {
            let sub = root.join(&base_name);
            (
                sub.clone(),
                sub.join(format!("{base_name}_Main{ext}")),
                sub.join(format!("{base_name}_Key{ext}")),
            )
        }
    };

    let main_rel = main_path
        .strip_prefix(&root)
        .unwrap_or(&main_path)
        .to_string_lossy()
        .to_string();
    let key_rel = key_path
        .strip_prefix(&root)
        .unwrap_or(&key_path)
        .to_string_lossy()
        .to_string();

    let any_exists = main_path.exists() || key_path.exists();

    ExportPlan {
        base_name,
        next_auto_number: next_auto,
        target_directory: target_dir.to_string_lossy().to_string(),
        main_file_path: main_path.to_string_lossy().to_string(),
        key_file_path: key_path.to_string_lossy().to_string(),
        main_relative: main_rel,
        key_relative: key_rel,
        output_extension: ext,
        any_file_exists: any_exists,
    }
}

/// Exportiert Main (verlustfreie 1:1 Kopie wenn Originalformat) und Key (pixelgenau abgedunkelt)
/// und gibt zusätzlich das fertige Key-`DynamicImage` (für optionalen direkten ATEM-Upload) zurück.
/// `key_source` ist das bereinigte Bild ("Logos und Text entfernen"); ohne Bereinigung wird
/// der Key wie bisher aus dem Original erzeugt. Main bleibt immer das unveränderte Original.
pub fn export_pair(
    source_path: Option<&Path>,
    source_image: &DynamicImage,
    main_override: Option<&DynamicImage>,
    key_source: Option<&DynamicImage>,
    had_exif_orientation: bool,
    darkness_percent: u8,
    plan: &ExportPlan,
    settings: &AppSettings,
) -> Result<DynamicImage, String> {
    let main_path = Path::new(&plan.main_file_path);
    let key_path = Path::new(&plan.key_file_path);

    if let Some(p) = main_path.parent() {
        fs::create_dir_all(p).map_err(|e| format!("Ordnerfehler: {e}"))?;
    }
    if let Some(p) = key_path.parent() {
        fs::create_dir_all(p).map_err(|e| format!("Ordnerfehler: {e}"))?;
    }

    // 1. Main-Bild speichern (verlustfreie 1:1 Kopie falls Originalformat unverändert und
    //    keine Logos/Texte platziert wurden)
    let can_copy = main_override.is_none()
        && settings.export_format == ExportImageFormat::KeepOriginal
        && !had_exif_orientation
        && source_path
            .and_then(|p| p.extension().and_then(|e| e.to_str()))
            .map(|e| format!(".{}", e.to_ascii_lowercase()) == plan.output_extension)
            .unwrap_or(false);

    if can_copy {
        if let Some(src) = source_path {
            if src.exists() {
                let same = fs::canonicalize(src).ok() == fs::canonicalize(main_path).ok();
                if !same {
                    fs::copy(src, main_path).map_err(|e| format!("Kopierfehler (Main): {e}"))?;
                }
            } else {
                imaging::save_image_atomic(source_image, main_path, settings.jpeg_quality)?;
            }
        }
    } else {
        imaging::save_image_atomic(main_override.unwrap_or(source_image), main_path, settings.jpeg_quality)?;
    }

    // 2. Key-Bild pixelgenau abdunkeln & speichern
    let opacity = (darkness_percent.min(100) as f64) / 100.0;
    let darkened_rgba = imaging::darken_image(key_source.unwrap_or(source_image), opacity);
    let key_image = DynamicImage::ImageRgba8(darkened_rgba);
    imaging::save_image_atomic(&key_image, key_path, settings.jpeg_quality)?;

    Ok(key_image)
}
