use crate::imaging;
use crate::models::BackgroundItem;
use chrono::{DateTime, Local};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

struct EntryBuilder {
    name: String,
    folder_path: Option<PathBuf>,
    main_file: Option<PathBuf>,
    key_file: Option<PathBuf>,
    last_modified_unix: i64,
    total_size_bytes: u64,
}

pub fn scan_library(output_dir: &Path) -> Vec<BackgroundItem> {
    if !output_dir.exists() || !output_dir.is_dir() {
        return Vec::new();
    }

    let mut groups: HashMap<String, EntryBuilder> = HashMap::new();

    // 1. Dateien direkt im Ausgabeordner (flache Struktur)
    scan_folder(output_dir, "root", false, &mut groups);

    // 2. Direkte Unterordner (Unterordner pro Bild + Main/Key-Struktur)
    if let Ok(entries) = fs::read_dir(output_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let dir_name = entry.file_name().to_string_lossy().to_string();
            let is_split = dir_name.eq_ignore_ascii_case("Main") || dir_name.eq_ignore_ascii_case("Key");
            let group_key = if is_split {
                "split_main_key".to_string()
            } else {
                format!("sub:{}", dir_name.to_lowercase())
            };
            scan_folder(&path, &group_key, is_split, &mut groups);
        }
    }

    let mut items: Vec<BackgroundItem> = groups
        .into_values()
        .map(|b| {
            let folder = b.folder_path.unwrap_or_else(|| output_dir.to_path_buf());
            let primary = b
                .key_file
                .as_ref()
                .or(b.main_file.as_ref())
                .unwrap_or(&folder)
                .to_string_lossy()
                .to_string();

            let dt_display = DateTime::from_timestamp(b.last_modified_unix, 0)
                .map(|utc| utc.with_timezone(&Local).format("%d.%m.%Y · %H:%M").to_string())
                .unwrap_or_default();

            BackgroundItem {
                name: b.name,
                has_main: b.main_file.is_some(),
                has_key: b.key_file.is_some(),
                main_file_path: b.main_file.map(|p| p.to_string_lossy().to_string()),
                key_file_path: b.key_file.map(|p| p.to_string_lossy().to_string()),
                folder_path: folder.to_string_lossy().to_string(),
                primary_explorer_path: primary,
                last_modified_unix: b.last_modified_unix,
                last_modified_display: dt_display,
                total_size_bytes: b.total_size_bytes,
            }
        })
        .collect();

    items.sort_by(|a, b| {
        b.last_modified_unix
            .cmp(&a.last_modified_unix)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    items
}

pub fn scan_existing_base_names(output_dir: &Path) -> HashSet<String> {
    let mut names = HashSet::new();
    if !output_dir.exists() {
        return names;
    }

    for item in scan_library(output_dir) {
        if !item.name.is_empty() {
            names.insert(item.name.to_lowercase());
        }
    }

    if let Ok(entries) = fs::read_dir(output_dir) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                let dname = entry.file_name().to_string_lossy().to_string();
                if !dname.eq_ignore_ascii_case("Main") && !dname.eq_ignore_ascii_case("Key") {
                    names.insert(dname.to_lowercase());
                }
            }
        }
    }

    names
}

/// Liegt `path` innerhalb von `root`? Beide Pfade werden aufgelöst (Symlinks, `..`), damit
/// sich der Ausgabeordner nicht über Umwege verlassen lässt.
fn is_inside(root: &Path, path: &Path) -> bool {
    match (fs::canonicalize(root), fs::canonicalize(path)) {
        (Ok(root), Ok(path)) => path != root && path.starts_with(&root),
        _ => false,
    }
}

pub fn delete_background_item(
    main_file: Option<&str>,
    key_file: Option<&str>,
    folder_path: &str,
    output_dir: &Path,
) -> Result<bool, String> {
    let mut deleted_any = false;

    // Gelöscht werden nur Dateien innerhalb des Ausgabeordners, nie etwas anderes auf dem Rechner
    for p in [main_file, key_file].into_iter().flatten() {
        let path = Path::new(p);
        if path.exists() && (!path.is_file() || !is_inside(output_dir, path)) {
            return Err("Nur Dateien im Ausgabeordner können gelöscht werden.".to_string());
        }
    }

    if let Some(p) = main_file {
        let path = Path::new(p);
        if path.exists() {
            fs::remove_file(path).map_err(|e| format!("Main konnte nicht gelöscht werden: {e}"))?;
            deleted_any = true;
        }
    }

    if let Some(p) = key_file {
        let path = Path::new(p);
        if path.exists() {
            fs::remove_file(path).map_err(|e| format!("Key konnte nicht gelöscht werden: {e}"))?;
            deleted_any = true;
        }
    }

    // Eigenen leeren Unterordner sauber mitentfernen (nie Root / Main / Key)
    let folder = Path::new(folder_path);
    if folder.exists() && folder.is_dir() && is_inside(output_dir, folder) {
        let norm_root = fs::canonicalize(output_dir).unwrap_or_else(|_| output_dir.to_path_buf());
        let norm_folder = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
        let folder_name = norm_folder.file_name().and_then(|n| n.to_str()).unwrap_or("");

        let is_own_sub = norm_folder != norm_root
            && !folder_name.eq_ignore_ascii_case("Main")
            && !folder_name.eq_ignore_ascii_case("Key");

        if is_own_sub {
            if let Ok(mut rd) = fs::read_dir(&norm_folder) {
                if rd.next().is_none() {
                    let _ = fs::remove_dir(&norm_folder);
                }
            }
        }
    }

    Ok(deleted_any)
}

pub fn open_in_explorer(path_str: &str, select_item: bool) -> Result<(), String> {
    if path_str.trim().is_empty() {
        return Ok(());
    }
    let path = Path::new(path_str);

    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if select_item && path.exists() {
            Command::new("explorer.exe")
                .raw_arg(format!("/select,\"{}\"", path.display()))
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Explorer konnte nicht geöffnet werden: {e}"))?;
            return Ok(());
        }

        let target_dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent().unwrap_or(path).to_path_buf()
        };
        let _ = fs::create_dir_all(&target_dir);
        Command::new("explorer.exe")
            .arg(&target_dir)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Explorer konnte nicht geöffnet werden: {e}"))?;
    }

    #[cfg(target_os = "macos")]
    {
        if select_item && path.exists() {
            // `open -R` reveals and selects the item in Finder
            Command::new("open")
                .arg("-R")
                .arg(path)
                .spawn()
                .map_err(|e| format!("Finder konnte nicht geöffnet werden: {e}"))?;
            return Ok(());
        }

        let target_dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent().unwrap_or(path).to_path_buf()
        };
        let _ = fs::create_dir_all(&target_dir);
        // Ordner mit Endung (z. B. .app-Bundles) würde `open` starten statt anzeigen: nur markieren
        let mut cmd = Command::new("open");
        if target_dir.extension().is_some() {
            cmd.arg("-R");
        }
        cmd.arg(&target_dir)
            .spawn()
            .map_err(|e| format!("Finder konnte nicht geöffnet werden: {e}"))?;
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = select_item;
        let target_dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent().unwrap_or(path).to_path_buf()
        };
        let _ = fs::create_dir_all(&target_dir);
        Command::new("xdg-open")
            .arg(&target_dir)
            .spawn()
            .map_err(|e| format!("Dateimanager konnte nicht geöffnet werden: {e}"))?;
    }

    Ok(())
}

fn scan_folder(
    folder: &Path,
    group_prefix: &str,
    is_split_mode: bool,
    groups: &mut HashMap<String, EntryBuilder>,
) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !imaging::is_supported_image_file(&path) {
            continue;
        }

        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };

        let (base_name, is_main) = if let Some(base) = strip_suffix_ignore_ascii_case(stem, "_Main") {
            (base, true)
        } else if let Some(base) = strip_suffix_ignore_ascii_case(stem, "_Key") {
            (base, false)
        } else {
            continue;
        };

        if base_name.is_empty() {
            continue;
        }

        let dict_key = format!("{}|{}", group_prefix, base_name.to_lowercase());
        let builder = groups.entry(dict_key).or_insert_with(|| EntryBuilder {
            name: base_name.to_string(),
            folder_path: if is_split_mode {
                None
            } else {
                Some(folder.to_path_buf())
            },
            main_file: None,
            key_file: None,
            last_modified_unix: 0,
            total_size_bytes: 0,
        });

        if is_main {
            builder.main_file = Some(path.clone());
        } else {
            builder.key_file = Some(path.clone());
        }

        if let Ok(meta) = entry.metadata() {
            builder.total_size_bytes += meta.len();
            if let Ok(mod_time) = meta.modified() {
                if let Ok(dur) = mod_time.duration_since(UNIX_EPOCH) {
                    let secs = dur.as_secs() as i64;
                    if secs > builder.last_modified_unix {
                        builder.last_modified_unix = secs;
                    }
                }
            }
        }
    }
}

fn strip_suffix_ignore_ascii_case<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    if value.len() <= suffix.len() {
        return None;
    }
    let split_idx = value.len() - suffix.len();
    if !value.is_char_boundary(split_idx) {
        return None;
    }
    if value[split_idx..].eq_ignore_ascii_case(suffix) {
        Some(&value[..split_idx])
    } else {
        None
    }
}
