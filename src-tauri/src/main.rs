#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod atem;
mod export;
mod fonts;
mod imaging;
mod inpaint;
mod library;
mod logos;
mod models;
mod settings;

use atem::{AtemConnectionSummary, DiscoveredAtemDevice};
use image::{DynamicImage, GenericImageView};
use models::{
    AppLanguage, AppSettings, AppThemeMode, BackgroundItem, ExportOutcome, ExportPlan,
    InpaintOutcome, InpaintProgress, InpaintStatus, LiveSyncPayload, LoadedImageMeta,
    ThumbnailResponse,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::Response as IpcResponse;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, Theme, WebviewUrl, WebviewWindowBuilder};

struct ActiveImage {
    file_path: Option<PathBuf>,
    image: DynamicImage,
    preview_bytes: Vec<u8>,
    had_exif_orientation: bool,
    /// Ändert sich bei jeder Änderung der Anzeige (auch nach dem Bereinigen)
    version: u64,
    /// Bleibt für dieses geladene Bild gleich
    load_id: u64,
    /// Bereinigte Fassung ("Logos und Text entfernen"), Grundlage für den Key
    cleaned: Option<CleanedImage>,
    /// Platzierte Logos und Texte ("Platzieren"), nur für Main
    overlay: Option<MainOverlay>,
}

struct CleanedImage {
    image: DynamicImage,
    preview_png: Vec<u8>,
}

/// Transparente Ebene in Originalgröße mit allen platzierten Logos und Texten.
struct MainOverlay {
    image: image::RgbaImage,
    /// Vorschau von Main (Original + Ebene)
    preview_png: Vec<u8>,
}

/// Setzt das Belegt-Flag der KI-Funktion auch bei Fehlern zuverlässig zurück.
struct BusyGuard<'a>(&'a AtomicBool);

impl<'a> BusyGuard<'a> {
    fn acquire(flag: &'a AtomicBool) -> Result<Self, String> {
        if flag.swap(true, Ordering::SeqCst) {
            Err("inpaint.err.busy".to_string())
        } else {
            Ok(Self(flag))
        }
    }
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

struct StaticPopupPreview {
    bytes: Vec<u8>,
    label: String,
    version: u64,
}

struct AppState {
    settings_path: PathBuf,
    settings: Mutex<AppSettings>,
    active_image: Mutex<Option<ActiveImage>>,
    static_popup: Mutex<Option<StaticPopupPreview>>,
    darkness_percent: Mutex<u8>,
    show_lyrics: Mutex<bool>,
    image_version_counter: Mutex<u64>,
    popup_monitor_index: Mutex<usize>,
    models_dir: PathBuf,
    inpaint_engine: Mutex<Option<Arc<inpaint::model::LamaEngine>>>,
    inpaint_busy: AtomicBool,
    logos_dir: PathBuf,
    font_families: Mutex<Option<Vec<String>>>,
}

impl AppState {
    fn new() -> Self {
        let settings_path = settings::default_settings_path();
        let loaded = settings::load_settings(&settings_path);
        let default_darkness = loaded.default_darkness_percent;
        let default_lyrics = loaded.show_lyrics_overlay_by_default;

        Self {
            settings_path,
            settings: Mutex::new(loaded),
            active_image: Mutex::new(None),
            static_popup: Mutex::new(None),
            darkness_percent: Mutex::new(default_darkness),
            show_lyrics: Mutex::new(default_lyrics),
            image_version_counter: Mutex::new(1),
            popup_monitor_index: Mutex::new(0),
            models_dir: inpaint::model::default_models_dir(),
            inpaint_engine: Mutex::new(None),
            inpaint_busy: AtomicBool::new(false),
            logos_dir: logos::default_logos_dir(),
            font_families: Mutex::new(None),
        }
    }

    fn next_version(&self) -> u64 {
        let mut v = self.image_version_counter.lock().unwrap();
        *v += 1;
        *v
    }

    fn current_live_payload(&self) -> LiveSyncPayload {
        let darkness = *self.darkness_percent.lock().unwrap();
        let show_lyrics = *self.show_lyrics.lock().unwrap();
        let language = self.settings.lock().unwrap().language;

        if let Some(st) = self.static_popup.lock().unwrap().as_ref() {
            return LiveSyncPayload {
                darkness_percent: darkness,
                show_lyrics,
                language,
                image_version: st.version,
                is_static_preview: true,
                static_label: st.label.clone(),
                has_image: true,
                has_cleaned: false,
                has_overlay: false,
            };
        }

        if let Some(img) = self.active_image.lock().unwrap().as_ref() {
            LiveSyncPayload {
                darkness_percent: darkness,
                show_lyrics,
                language,
                image_version: img.version,
                is_static_preview: false,
                static_label: String::new(),
                has_image: true,
                has_cleaned: img.cleaned.is_some(),
                has_overlay: img.overlay.is_some(),
            }
        } else {
            LiveSyncPayload {
                darkness_percent: darkness,
                show_lyrics,
                language,
                image_version: 0,
                is_static_preview: false,
                static_label: String::new(),
                has_image: false,
                has_cleaned: false,
                has_overlay: false,
            }
        }
    }
}

fn popup_window_title(lang: AppLanguage) -> &'static str {
    match lang {
        AppLanguage::De => "Live-Vorschau — HintergrundMaker",
        AppLanguage::En => "Live Preview — HintergrundMaker",
        AppLanguage::No => "Forhåndsvisning — HintergrundMaker",
    }
}

fn apply_main_window_theme(app: &AppHandle, mode: AppThemeMode) {
    if let Some(win) = app.get_webview_window("main") {
        let t = match mode {
            AppThemeMode::Dark => Theme::Dark,
            AppThemeMode::Light => Theme::Light,
        };
        let _ = win.set_theme(Some(t));
    }
}

fn sync_popup_language(app: &AppHandle, state: &AppState, lang: AppLanguage) {
    if let Some(win) = app.get_webview_window("live-popup") {
        let _ = win.set_title(popup_window_title(lang));
    }
    let mut payload = state.current_live_payload();
    payload.language = lang;
    let _ = app.emit("live-sync", payload);
}

// ==================== TAURI COMMANDS ====================

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn save_settings(app: AppHandle, state: State<'_, AppState>, updated: AppSettings) -> Result<AppSettings, String> {
    let saved = settings::save_settings(&state.settings_path, &updated)?;
    *state.settings.lock().unwrap() = saved.clone();
    apply_main_window_theme(&app, saved.theme);
    sync_popup_language(&app, &state, saved.language);
    Ok(saved)
}

#[tauri::command]
fn reset_settings(app: AppHandle, state: State<'_, AppState>) -> Result<AppSettings, String> {
    let defaults = AppSettings::default();
    let saved = settings::save_settings(&state.settings_path, &defaults)?;
    *state.settings.lock().unwrap() = saved.clone();
    apply_main_window_theme(&app, saved.theme);
    sync_popup_language(&app, &state, saved.language);
    Ok(saved)
}

#[tauri::command]
fn set_preview_language(app: AppHandle, state: State<'_, AppState>, language: AppLanguage) {
    sync_popup_language(&app, &state, language);
}

#[tauri::command]
async fn pick_image_file(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let lang = state.settings.lock().unwrap().language;
    let (title, filter_name) = match lang {
        AppLanguage::De => ("Bild auswählen", "Bilddateien"),
        AppLanguage::En => ("Select Image", "Image Files"),
        AppLanguage::No => ("Velg bilde", "Bildefiler"),
    };
    let file = rfd::AsyncFileDialog::new()
        .set_title(title)
        .add_filter(filter_name, &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif"])
        .pick_file()
        .await;
    Ok(file.map(|f| f.path().to_string_lossy().to_string()))
}

#[tauri::command]
async fn pick_output_folder(state: State<'_, AppState>, initial_dir: String) -> Result<Option<String>, String> {
    let lang = state.settings.lock().unwrap().language;
    let title = match lang {
        AppLanguage::De => "Ausgabeordner wählen",
        AppLanguage::En => "Select Output Folder",
        AppLanguage::No => "Velg utdatamappe",
    };
    let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
    let p = Path::new(&initial_dir);
    if p.exists() && p.is_dir() {
        dialog = dialog.set_directory(p);
    }
    Ok(dialog.pick_folder().await.map(|f| f.path().to_string_lossy().to_string()))
}

#[tauri::command]
async fn load_image_file(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    reset_darkness: bool,
) -> Result<LoadedImageMeta, String> {
    let path_buf = PathBuf::from(&path);
    if !path_buf.exists() {
        return Err("Datei nicht gefunden.".to_string());
    }
    if !imaging::is_supported_image_file(&path_buf) {
        return Err("Format nicht unterstützt (PNG, JPG, WebP, BMP, TIFF).".to_string());
    }

    let path_for_decode = path_buf.clone();
    let decoded = tokio::task::spawn_blocking(move || imaging::load_full_resolution(&path_for_decode))
        .await
        .map_err(|e| format!("Ladefehler: {e}"))??;

    let (w, h) = decoded.image.dimensions();
    let file_name = path_buf
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Bild")
        .to_string();
    let ratio = imaging::format_aspect_ratio(w, h);
    let summary = if ratio.is_empty() {
        format!("{file_name}  ·  {w} × {h}")
    } else {
        format!("{file_name}  ·  {w} × {h}  ·  {ratio}")
    };

    let version = state.next_version();
    let mime = decoded.preview_mime.clone();

    {
        *state.static_popup.lock().unwrap() = None;
        *state.active_image.lock().unwrap() = Some(ActiveImage {
            file_path: Some(path_buf),
            image: decoded.image,
            preview_bytes: decoded.preview_bytes,
            had_exif_orientation: decoded.had_exif_orientation,
            version,
            load_id: version,
            cleaned: None,
            overlay: None,
        });
        if reset_darkness {
            let def = state.settings.lock().unwrap().default_darkness_percent;
            *state.darkness_percent.lock().unwrap() = def;
        }
    }

    let _ = app.emit("live-sync", state.current_live_payload());

    Ok(LoadedImageMeta {
        file_name,
        file_path: Some(path),
        width: w,
        height: h,
        aspect_ratio: ratio,
        meta_summary: summary,
        mime_type: mime,
        version,
    })
}

#[tauri::command]
async fn load_image_bytes(
    app: AppHandle,
    state: State<'_, AppState>,
    bytes: Vec<u8>,
    file_name: String,
) -> Result<LoadedImageMeta, String> {
    let ext = Path::new(&file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_string());

    let decoded = tokio::task::spawn_blocking(move || imaging::decode_image_bytes(bytes, ext.as_deref()))
        .await
        .map_err(|e| format!("Ladefehler: {e}"))??;

    let (w, h) = decoded.image.dimensions();
    let ratio = imaging::format_aspect_ratio(w, h);
    let summary = if ratio.is_empty() {
        format!("{file_name}  ·  {w} × {h}")
    } else {
        format!("{file_name}  ·  {w} × {h}  ·  {ratio}")
    };

    let version = state.next_version();
    let mime = decoded.preview_mime.clone();

    {
        *state.static_popup.lock().unwrap() = None;
        *state.active_image.lock().unwrap() = Some(ActiveImage {
            file_path: None,
            image: decoded.image,
            preview_bytes: decoded.preview_bytes,
            had_exif_orientation: decoded.had_exif_orientation,
            version,
            load_id: version,
            cleaned: None,
            overlay: None,
        });
        let def = state.settings.lock().unwrap().default_darkness_percent;
        *state.darkness_percent.lock().unwrap() = def;
    }

    let _ = app.emit("live-sync", state.current_live_payload());

    Ok(LoadedImageMeta {
        file_name,
        file_path: None,
        width: w,
        height: h,
        aspect_ratio: ratio,
        meta_summary: summary,
        mime_type: mime,
        version,
    })
}

/// Liest ein Bild direkt aus der System-Zwischenablage (macOS).
/// WKWebView liefert bei Cmd+V ohne fokussiertes Eingabefeld kein `paste`-Event,
/// daher wird die Zwischenablage hier nativ gelesen. Gibt `None` zurück, wenn kein Bild vorliegt.
#[tauri::command]
async fn load_clipboard_image(
    app: AppHandle,
    state: State<'_, AppState>,
    file_name: String,
) -> Result<Option<LoadedImageMeta>, String> {
    #[cfg(target_os = "macos")]
    {
        let png = tokio::task::spawn_blocking(read_clipboard_png)
            .await
            .map_err(|e| format!("Zwischenablage-Fehler: {e}"))??;
        match png {
            Some(bytes) => load_image_bytes(app, state, bytes, file_name).await.map(Some),
            None => Ok(None),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, state, file_name);
        Ok(None)
    }
}

#[cfg(target_os = "macos")]
fn read_clipboard_png() -> Result<Option<Vec<u8>>, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("Zwischenablage-Fehler: {e}"))?;
    let data = match clipboard.get_image() {
        Ok(d) => d,
        Err(_) => return Ok(None),
    };
    let rgba = image::RgbaImage::from_raw(data.width as u32, data.height as u32, data.bytes.into_owned())
        .ok_or_else(|| "Ungültige Bilddaten in der Zwischenablage.".to_string())?;
    let mut out = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(rgba)
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("Zwischenablage-Fehler: {e}"))?;
    Ok(Some(out.into_inner()))
}

#[tauri::command]
fn get_current_image_bytes(state: State<'_, AppState>) -> Result<IpcResponse, String> {
    let guard = state.active_image.lock().unwrap();
    let active = guard.as_ref().ok_or_else(|| "Kein Bild geladen.".to_string())?;
    Ok(IpcResponse::new(active.preview_bytes.clone()))
}

/// Vorschau von Main: Original mit platzierten Logos und Texten, sonst das Original.
#[tauri::command]
fn get_main_image_bytes(state: State<'_, AppState>) -> Result<IpcResponse, String> {
    let guard = state.active_image.lock().unwrap();
    let active = guard.as_ref().ok_or_else(|| "Kein Bild geladen.".to_string())?;
    let bytes = match &active.overlay {
        Some(o) => o.preview_png.clone(),
        None => active.preview_bytes.clone(),
    };
    Ok(IpcResponse::new(bytes))
}

/// Grundlage der Key-Vorschau: bereinigtes Bild, falls vorhanden, sonst das Original.
#[tauri::command]
fn get_key_image_bytes(state: State<'_, AppState>) -> Result<IpcResponse, String> {
    let guard = state.active_image.lock().unwrap();
    let active = guard.as_ref().ok_or_else(|| "Kein Bild geladen.".to_string())?;
    let bytes = match &active.cleaned {
        Some(c) => c.preview_png.clone(),
        None => active.preview_bytes.clone(),
    };
    Ok(IpcResponse::new(bytes))
}

#[tauri::command]
fn get_popup_image_bytes(state: State<'_, AppState>) -> Result<IpcResponse, String> {
    if let Some(st) = state.static_popup.lock().unwrap().as_ref() {
        return Ok(IpcResponse::new(st.bytes.clone()));
    }
    get_key_image_bytes(state)
}

#[tauri::command]
fn update_live_state(
    app: AppHandle,
    state: State<'_, AppState>,
    darkness_percent: u8,
    show_lyrics: bool,
    from_editor: Option<bool>,
) {
    *state.darkness_percent.lock().unwrap() = darkness_percent.min(100);
    *state.show_lyrics.lock().unwrap() = show_lyrics;
    // Nur wenn im Editor am Slider geschoben wird, zurück in den Live-Modus wechseln
    if from_editor.unwrap_or(false)
        && state.static_popup.lock().unwrap().is_some()
        && state.active_image.lock().unwrap().is_some()
    {
        *state.static_popup.lock().unwrap() = None;
    }
    let _ = app.emit("live-sync", state.current_live_payload());
}

#[tauri::command]
fn get_live_state(state: State<'_, AppState>) -> LiveSyncPayload {
    state.current_live_payload()
}

#[tauri::command]
fn build_export_plan(state: State<'_, AppState>, requested_name: String) -> ExportPlan {
    let cfg = state.settings.lock().unwrap().clone();
    let source_ext = state
        .active_image
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|a| a.file_path.as_ref())
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|s| s.to_string());

    export::build_export_plan(&requested_name, source_ext.as_deref(), &cfg)
}

#[tauri::command]
async fn execute_export(
    app: AppHandle,
    state: State<'_, AppState>,
    requested_name: String,
    darkness_percent: u8,
    upload_to_atem: bool,
    apply_to_media_players: bool,
) -> Result<ExportOutcome, String> {
    let cfg = state.settings.lock().unwrap().clone();

    let (source_path, source_img, cleaned_img, overlay_img, had_exif) = {
        let guard = state.active_image.lock().unwrap();
        let Some(active) = guard.as_ref() else {
            return Ok(ExportOutcome {
                success: false,
                base_name: String::new(),
                main_file_path: String::new(),
                key_file_path: String::new(),
                atem_uploaded: false,
                atem_main_slot: None,
                atem_key_slot: None,
                atem_applied: false,
                atem_error: None,
                error_message: Some("Kein Bild zum Exportieren geladen.".to_string()),
            });
        };
        (
            active.file_path.clone(),
            active.image.clone(),
            active.cleaned.as_ref().map(|c| c.image.clone()),
            active.overlay.as_ref().map(|o| o.image.clone()),
            active.had_exif_orientation,
        )
    };

    let source_ext = source_path
        .as_ref()
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|s| s.to_string());

    let plan = export::build_export_plan(&requested_name, source_ext.as_deref(), &cfg);
    let _ = app.emit("export-progress", "Exportiere…");

    let plan_for_io = plan.clone();
    let cfg_for_io = cfg.clone();
    let main_img = match overlay_img {
        Some(ov) => {
            let src = source_img.clone();
            let composed = tokio::task::spawn_blocking(move || imaging::composite_over(&src.to_rgba8(), &ov))
                .await
                .map_err(|e| format!("Export-Fehler: {e}"))?;
            Some(DynamicImage::ImageRgba8(composed))
        }
        None => None,
    };
    let main_for_atem = main_img.clone().unwrap_or_else(|| source_img.clone());
    let key_img_result = tokio::task::spawn_blocking(move || {
        export::export_pair(
            source_path.as_deref(),
            &source_img,
            main_img.as_ref(),
            cleaned_img.as_ref(),
            had_exif,
            darkness_percent,
            &plan_for_io,
            &cfg_for_io,
        )
    })
    .await;

    let key_img = match key_img_result {
        Ok(Ok(img)) => img,
        Ok(Err(e)) => {
            return Ok(ExportOutcome {
                success: false,
                base_name: plan.base_name,
                main_file_path: plan.main_file_path,
                key_file_path: plan.key_file_path,
                atem_uploaded: false,
                atem_main_slot: None,
                atem_key_slot: None,
                atem_applied: false,
                atem_error: None,
                error_message: Some(e),
            });
        }
        Err(e) => {
            return Ok(ExportOutcome {
                success: false,
                base_name: plan.base_name,
                main_file_path: plan.main_file_path,
                key_file_path: plan.key_file_path,
                atem_uploaded: false,
                atem_main_slot: None,
                atem_key_slot: None,
                atem_applied: false,
                atem_error: None,
                error_message: Some(format!("Export-Fehler: {e}")),
            });
        }
    };

    // Optionaler direkter ATEM Upload
    if upload_to_atem && !cfg.atem_ip_address.trim().is_empty() {
        let app_prog = app.clone();
        let atem_res = atem::client::AtemClient::upload_main_and_key(
            &cfg.atem_ip_address,
            &plan.base_name,
            &main_for_atem,
            &key_img,
            apply_to_media_players,
            |msg| {
                let _ = app_prog.emit("export-progress", msg);
            },
        )
        .await;

        return Ok(ExportOutcome {
            success: true,
            base_name: plan.base_name,
            main_file_path: plan.main_file_path,
            key_file_path: plan.key_file_path,
            atem_uploaded: atem_res.success,
            atem_main_slot: if atem_res.success { Some((atem_res.main_slot_index + 1) as u16) } else { None },
            atem_key_slot: if atem_res.success { Some((atem_res.key_slot_index + 1) as u16) } else { None },
            atem_applied: atem_res.applied_to_media_players,
            atem_error: atem_res.error_message,
            error_message: None,
        });
    }

    Ok(ExportOutcome {
        success: true,
        base_name: plan.base_name,
        main_file_path: plan.main_file_path,
        key_file_path: plan.key_file_path,
        atem_uploaded: false,
        atem_main_slot: None,
        atem_key_slot: None,
        atem_applied: false,
        atem_error: None,
        error_message: None,
    })
}

#[tauri::command]
async fn scan_library(state: State<'_, AppState>) -> Result<Vec<BackgroundItem>, String> {
    let out_dir = PathBuf::from(state.settings.lock().unwrap().output_directory.clone());
    tokio::task::spawn_blocking(move || library::scan_library(&out_dir))
        .await
        .map_err(|e| format!("Scan-Fehler: {e}"))
}

#[tauri::command]
async fn get_item_thumbnails(
    main_file_path: Option<String>,
    key_file_path: Option<String>,
) -> ThumbnailResponse {
    tokio::task::spawn_blocking(move || {
        let mut width = 0u32;
        let mut height = 0u32;

        let key_data_url = key_file_path.as_deref().and_then(|p| {
            imaging::load_thumbnail_data_url(Path::new(p), 420).map(|(url, w, h)| {
                width = w;
                height = h;
                url
            })
        });

        let main_data_url = main_file_path.as_deref().and_then(|p| {
            imaging::load_thumbnail_data_url(Path::new(p), 420).map(|(url, w, h)| {
                if width == 0 {
                    width = w;
                    height = h;
                }
                url
            })
        });

        let resolution_text = if width > 0 && height > 0 {
            format!("{width} × {height}")
        } else {
            String::new()
        };

        ThumbnailResponse {
            key_data_url,
            main_data_url,
            resolution_text,
        }
    })
    .await
    .unwrap_or(ThumbnailResponse {
        key_data_url: None,
        main_data_url: None,
        resolution_text: String::new(),
    })
}

#[tauri::command]
fn delete_library_item(
    state: State<'_, AppState>,
    main_file_path: Option<String>,
    key_file_path: Option<String>,
    folder_path: String,
) -> Result<bool, String> {
    let out_dir = PathBuf::from(state.settings.lock().unwrap().output_directory.clone());
    library::delete_background_item(
        main_file_path.as_deref(),
        key_file_path.as_deref(),
        &folder_path,
        &out_dir,
    )
}

#[tauri::command]
fn open_in_explorer(path: String, select_item: bool) -> Result<(), String> {
    library::open_in_explorer(&path, select_item)
}

// ==================== LIVE POPUP WINDOW MANAGEMENT ====================

#[tauri::command]
async fn open_live_popup(
    app: AppHandle,
    state: State<'_, AppState>,
    static_file_path: Option<String>,
    static_label: Option<String>,
) -> Result<(), String> {
    if let Some(path_str) = static_file_path {
        let p = PathBuf::from(&path_str);
        let decoded = tokio::task::spawn_blocking(move || imaging::load_full_resolution(&p))
            .await
            .map_err(|e| format!("Ladefehler: {e}"))??;
        let ver = state.next_version();
        *state.static_popup.lock().unwrap() = Some(StaticPopupPreview {
            bytes: decoded.preview_bytes,
            label: static_label.unwrap_or_else(|| "Vorschau".to_string()),
            version: ver,
        });
    } else {
        *state.static_popup.lock().unwrap() = None;
    }

    if let Some(existing) = app.get_webview_window("live-popup") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
    } else {
        let lang = state.settings.lock().unwrap().language;
        let mut builder = WebviewWindowBuilder::new(
            &app,
            "live-popup",
            WebviewUrl::App("popup.html".into()),
        )
        .title(popup_window_title(lang))
        .inner_size(1280.0, 760.0)
        .min_inner_size(640.0, 400.0)
        .maximized(true)
        .theme(Some(Theme::Dark));

        if let Some(icon) = app.default_window_icon() {
            builder = builder
                .icon(icon.clone())
                .map_err(|e| format!("Icon-Fehler: {e}"))?;
        }

        let popup = builder
            .build()
            .map_err(|e| format!("Popup konnte nicht geöffnet werden: {e}"))?;

        let app_for_close = app.clone();
        popup.on_window_event(move |event| {
            if let tauri::WindowEvent::Destroyed = event {
                let _ = app_for_close.emit("popup-status", false);
            }
        });
    }

    let _ = app.emit("popup-status", true);
    let _ = app.emit("live-sync", state.current_live_payload());
    Ok(())
}

#[tauri::command]
fn close_live_popup(app: AppHandle) {
    if let Some(win) = app.get_webview_window("live-popup") {
        let _ = win.close();
    }
    let _ = app.emit("popup-status", false);
}

#[tauri::command]
fn toggle_popup_fullscreen(app: AppHandle) -> bool {
    if let Some(win) = app.get_webview_window("live-popup") {
        let current = win.is_fullscreen().unwrap_or(false);
        let next = !current;
        let _ = win.set_fullscreen(next);
        return next;
    }
    false
}

#[tauri::command]
fn set_popup_topmost(app: AppHandle, topmost: bool) {
    if let Some(win) = app.get_webview_window("live-popup") {
        let _ = win.set_always_on_top(topmost);
    }
}

#[tauri::command]
fn get_monitor_count(app: AppHandle) -> usize {
    app.get_webview_window("main")
        .or_else(|| app.get_webview_window("live-popup"))
        .and_then(|w| w.available_monitors().ok())
        .map(|m| m.len())
        .unwrap_or(1)
}

#[tauri::command]
fn move_popup_next_monitor(app: AppHandle, state: State<'_, AppState>) {
    let Some(win) = app.get_webview_window("live-popup") else {
        return;
    };
    let Ok(monitors) = win.available_monitors() else {
        return;
    };
    if monitors.len() <= 1 {
        return;
    }

    let target_idx = {
        let mut idx = state.popup_monitor_index.lock().unwrap();
        *idx = (*idx + 1) % monitors.len();
        *idx
    };

    let target = &monitors[target_idx];
    let was_fs = win.is_fullscreen().unwrap_or(false);
    if was_fs {
        let _ = win.set_fullscreen(false);
    }
    let _ = win.unmaximize();
    let pos = target.position();
    let size = target.size();
    let _ = win.set_position(PhysicalPosition::new(pos.x + 40, pos.y + 40));
    let _ = win.set_size(PhysicalSize::new(
        size.width.saturating_sub(80).min(1280),
        size.height.saturating_sub(80).min(760),
    ));
    let _ = win.maximize();
    if was_fs {
        let _ = win.set_fullscreen(true);
    }
}

// ==================== LOGOS UND TEXT ENTFERNEN (KI-INPAINTING) ====================

fn emit_inpaint_progress(app: &AppHandle, stage: &str, done: u64, total: u64) {
    let _ = app.emit(
        "inpaint-progress",
        InpaintProgress { stage: stage.to_string(), done, total },
    );
}

#[tauri::command]
fn inpaint_status(state: State<'_, AppState>) -> InpaintStatus {
    let has_cleaned = state
        .active_image
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|a| a.cleaned.is_some());
    InpaintStatus {
        model_installed: inpaint::model::is_installed(&state.models_dir),
        model_size_bytes: inpaint::model::LAMA.size,
        has_cleaned,
    }
}

/// Lädt das KI-Modell einmalig herunter (nur die ONNX-Datei, mit SHA-256-Prüfung).
#[tauri::command]
async fn inpaint_download_model(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let _busy = BusyGuard::acquire(&state.inpaint_busy)?;
    let dir = state.models_dir.clone();
    let app_prog = app.clone();
    tokio::task::spawn_blocking(move || {
        let mut last = 0u64;
        inpaint::model::download_model(&dir, |done, total| {
            if done == 0 || done == total || done - last >= 512 * 1024 {
                last = done;
                emit_inpaint_progress(&app_prog, "download", done, total);
            }
        })
    })
    .await
    .map_err(|e| format!("inpaint.err.download|{e}"))??;
    Ok(())
}

async fn ensure_inpaint_engine(
    app: &AppHandle,
    state: &AppState,
) -> Result<Arc<inpaint::model::LamaEngine>, String> {
    if let Some(engine) = state.inpaint_engine.lock().unwrap().clone() {
        return Ok(engine);
    }
    if !inpaint::model::is_installed(&state.models_dir) {
        return Err("inpaint.err.modelMissing".to_string());
    }
    emit_inpaint_progress(app, "load", 0, 1);
    let path = inpaint::model::model_path(&state.models_dir);
    let engine = tokio::task::spawn_blocking(move || inpaint::model::LamaEngine::load(&path))
        .await
        .map_err(|e| format!("inpaint.err.modelLoad|{e}"))??;
    let engine = Arc::new(engine);
    *state.inpaint_engine.lock().unwrap() = Some(engine.clone());
    Ok(engine)
}

/// Entfernt die markierten Stellen (Maske als PNG in Bildgröße) aus der Key-Grundlage.
/// Mehrfach aufrufbar: jede Runde arbeitet auf dem zuletzt bereinigten Bild weiter.
#[tauri::command]
async fn inpaint_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    mask_png: Vec<u8>,
) -> Result<InpaintOutcome, String> {
    let _busy = BusyGuard::acquire(&state.inpaint_busy)?;

    let (load_id, base) = {
        let guard = state.active_image.lock().unwrap();
        let active = guard.as_ref().ok_or_else(|| "inpaint.err.noImage".to_string())?;
        let base = match &active.cleaned {
            Some(c) => c.image.to_rgba8(),
            None => active.image.to_rgba8(),
        };
        (active.load_id, base)
    };

    let (w, h) = base.dimensions();
    let mask = tokio::task::spawn_blocking(move || inpaint::regions::mask_from_png(&mask_png, w, h))
        .await
        .map_err(|e| format!("inpaint.err.mask|{e}"))??;

    let engine = ensure_inpaint_engine(&app, &state).await?;

    let app_prog = app.clone();
    let (cleaned, preview_png, regions) = tokio::task::spawn_blocking(move || {
        let mut region_count = 0usize;
        let out = inpaint::regions::inpaint_regions(
            &base,
            &mask,
            |rgb, m| engine.inpaint_tile(rgb, m),
            |i, n| {
                region_count = n;
                emit_inpaint_progress(&app_prog, "run", i as u64, n as u64);
            },
        )?;
        let preview = imaging::encode_preview_png(&out)?;
        Ok::<_, String>((out, preview, region_count))
    })
    .await
    .map_err(|e| format!("inpaint.err.model|{e}"))??;

    let version = state.next_version();
    {
        let mut guard = state.active_image.lock().unwrap();
        let active = guard
            .as_mut()
            .filter(|a| a.load_id == load_id)
            .ok_or_else(|| "inpaint.err.imageChanged".to_string())?;
        active.cleaned = Some(CleanedImage {
            image: DynamicImage::ImageRgba8(cleaned),
            preview_png,
        });
        active.version = version;
    }
    let _ = app.emit("live-sync", state.current_live_payload());
    Ok(InpaintOutcome { version, regions })
}

/// Verwirft die Bereinigung: Key basiert wieder auf dem Original.
#[tauri::command]
fn inpaint_reset(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if state.inpaint_busy.load(Ordering::SeqCst) {
        return Err("inpaint.err.busy".to_string());
    }
    let changed = {
        let mut guard = state.active_image.lock().unwrap();
        match guard.as_mut() {
            Some(active) if active.cleaned.is_some() => {
                active.cleaned = None;
                active.version = state.next_version();
                true
            }
            _ => false,
        }
    };
    if changed {
        let _ = app.emit("live-sync", state.current_live_payload());
    }
    Ok(())
}

/// Gibt den Arbeitsspeicher des Modells frei (beim Verlassen des Bereinigen-Modus).
#[tauri::command]
fn inpaint_release(state: State<'_, AppState>) {
    if !state.inpaint_busy.load(Ordering::SeqCst) {
        *state.inpaint_engine.lock().unwrap() = None;
    }
}

// ==================== PLATZIEREN (LOGOS UND TEXTE AUF MAIN) ====================

/// Übernimmt die im Frontend gerenderte Ebene (PNG in Originalgröße, transparent) für Main.
/// Erwartet die PNG-Bytes als rohen Request-Body.
#[tauri::command]
async fn overlay_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<u64, String> {
    let png = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.clone(),
        _ => return Err("place.err.payload".to_string()),
    };
    let (load_id, base) = {
        let guard = state.active_image.lock().unwrap();
        let active = guard.as_ref().ok_or_else(|| "place.err.noImage".to_string())?;
        (active.load_id, active.image.to_rgba8())
    };
    let (overlay, preview_png) = tokio::task::spawn_blocking(move || {
        let overlay = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .map_err(|e| format!("place.err.render|{e}"))?
            .to_rgba8();
        if overlay.dimensions() != base.dimensions() {
            return Err("place.err.render|Größe".to_string());
        }
        let composed = imaging::composite_over(&base, &overlay);
        let preview = imaging::encode_preview_png(&composed)?;
        Ok::<_, String>((overlay, preview))
    })
    .await
    .map_err(|e| format!("place.err.render|{e}"))??;

    let version = state.next_version();
    {
        let mut guard = state.active_image.lock().unwrap();
        let active = guard
            .as_mut()
            .filter(|a| a.load_id == load_id)
            .ok_or_else(|| "place.err.imageChanged".to_string())?;
        active.overlay = Some(MainOverlay { image: overlay, preview_png });
        active.version = version;
    }
    let _ = app.emit("live-sync", state.current_live_payload());
    Ok(version)
}

/// Entfernt alle platzierten Logos und Texte: Main ist wieder das Original.
#[tauri::command]
fn overlay_clear(app: AppHandle, state: State<'_, AppState>) {
    let changed = {
        let mut guard = state.active_image.lock().unwrap();
        match guard.as_mut() {
            Some(active) if active.overlay.is_some() => {
                active.overlay = None;
                active.version = state.next_version();
                true
            }
            _ => false,
        }
    };
    if changed {
        let _ = app.emit("live-sync", state.current_live_payload());
    }
}

#[tauri::command]
async fn logos_list(state: State<'_, AppState>) -> Result<Vec<logos::LogoAsset>, String> {
    let dir = state.logos_dir.clone();
    tokio::task::spawn_blocking(move || logos::list_logos(&dir))
        .await
        .map_err(|e| format!("logos.err.io|{e}"))
}

#[tauri::command]
async fn logos_get_bytes(state: State<'_, AppState>, id: String) -> Result<IpcResponse, String> {
    let dir = state.logos_dir.clone();
    let bytes = tokio::task::spawn_blocking(move || logos::read_logo(&dir, &id))
        .await
        .map_err(|e| format!("logos.err.io|{e}"))??;
    Ok(IpcResponse::new(bytes))
}

/// Importiert Bilddateien und ZIP-Archive (z. B. per Drag & Drop).
#[tauri::command]
async fn logos_import_paths(state: State<'_, AppState>, paths: Vec<String>) -> Result<logos::LogoImportReport, String> {
    let dir = state.logos_dir.clone();
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tokio::task::spawn_blocking(move || logos::import_paths(&dir, &paths))
        .await
        .map_err(|e| format!("logos.err.io|{e}"))?
}

/// Dateiauswahl für Bilder und ZIP-Archive, danach Import.
#[tauri::command]
async fn logos_pick_and_import(state: State<'_, AppState>) -> Result<Option<logos::LogoImportReport>, String> {
    let lang = state.settings.lock().unwrap().language;
    let (title, filter_name) = match lang {
        AppLanguage::De => ("Logos und Bilder hinzufügen", "Bilder und ZIP"),
        AppLanguage::En => ("Add logos and images", "Images and ZIP"),
        AppLanguage::No => ("Legg til logoer og bilder", "Bilder og ZIP"),
    };
    let files = rfd::AsyncFileDialog::new()
        .set_title(title)
        .add_filter(filter_name, &["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg", "zip"])
        .pick_files()
        .await;
    let Some(files) = files else { return Ok(None) };
    let paths: Vec<String> = files.iter().map(|f| f.path().to_string_lossy().to_string()).collect();
    logos_import_paths(state, paths).await.map(Some)
}

/// Speichert die ganze Bibliothek als ZIP (zum Teilen). Gibt den Zielpfad zurück.
#[tauri::command]
async fn logos_export_zip(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let lang = state.settings.lock().unwrap().language;
    let (title, file_name) = match lang {
        AppLanguage::De => ("Bibliothek exportieren", "Logos-HintergrundMaker.zip"),
        AppLanguage::En => ("Export library", "Logos-HintergrundMaker.zip"),
        AppLanguage::No => ("Eksporter bibliotek", "Logoer-HintergrundMaker.zip"),
    };
    let target = rfd::AsyncFileDialog::new()
        .set_title(title)
        .set_file_name(file_name)
        .add_filter("ZIP", &["zip"])
        .save_file()
        .await;
    let Some(target) = target else { return Ok(None) };
    let mut path = target.path().to_path_buf();
    if path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() != Some("zip") {
        path.set_extension("zip");
    }
    let dir = state.logos_dir.clone();
    let out = path.clone();
    tokio::task::spawn_blocking(move || logos::export_zip(&dir, &out))
        .await
        .map_err(|e| format!("logos.err.io|{e}"))??;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
fn logos_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    logos::delete_logo(&state.logos_dir, &id)
}

#[tauri::command]
fn logos_dir(state: State<'_, AppState>) -> String {
    let _ = std::fs::create_dir_all(&state.logos_dir);
    state.logos_dir.to_string_lossy().to_string()
}

/// Lokal installierte Schriftfamilien (einmal pro Sitzung eingelesen).
#[tauri::command]
async fn list_font_families(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    if let Some(list) = state.font_families.lock().unwrap().clone() {
        return Ok(list);
    }
    let list = tokio::task::spawn_blocking(fonts::list_system_font_families)
        .await
        .map_err(|e| format!("Schriften: {e}"))?;
    *state.font_families.lock().unwrap() = Some(list.clone());
    Ok(list)
}

// ==================== ATEM COMMANDS ====================

#[tauri::command]
async fn discover_atem_devices() -> Vec<DiscoveredAtemDevice> {
    atem::discovery::discover_atem_devices(2200).await
}

#[tauri::command]
async fn test_atem_connection(ip_address: String) -> Result<AtemConnectionSummary, String> {
    atem::client::AtemClient::test_connection(&ip_address).await
}

// ==================== ENTRY POINT ====================

fn main() {
    let app_state = AppState::new();
    let initial_theme = app_state.settings.lock().unwrap().theme;

    tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            apply_main_window_theme(app.handle(), initial_theme);
            if let Some(main_win) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                main_win.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { .. } = event {
                        if let Some(popup) = handle.get_webview_window("live-popup") {
                            let _ = popup.close();
                        }
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            reset_settings,
            set_preview_language,
            pick_image_file,
            pick_output_folder,
            load_image_file,
            load_image_bytes,
            load_clipboard_image,
            get_current_image_bytes,
            get_key_image_bytes,
            get_main_image_bytes,
            get_popup_image_bytes,
            update_live_state,
            get_live_state,
            build_export_plan,
            execute_export,
            scan_library,
            get_item_thumbnails,
            delete_library_item,
            open_in_explorer,
            open_live_popup,
            close_live_popup,
            toggle_popup_fullscreen,
            set_popup_topmost,
            get_monitor_count,
            move_popup_next_monitor,
            discover_atem_devices,
            test_atem_connection,
            inpaint_status,
            inpaint_download_model,
            inpaint_apply,
            inpaint_reset,
            inpaint_release,
            overlay_apply,
            overlay_clear,
            logos_list,
            logos_get_bytes,
            logos_import_paths,
            logos_pick_and_import,
            logos_export_zip,
            logos_delete,
            logos_dir,
            list_font_families
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Starten von HintergrundMaker");
}

// ==================== UNIT TESTS ====================

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use models::{ExportImageFormat, FolderStructureMode};
    use std::collections::HashMap;
    use std::net::Ipv4Addr;

    fn solid_img(w: u32, h: u32, px: [u8; 4]) -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(w, h, Rgba(px)))
    }

    #[test]
    fn test_darkening_pixel_math() {
        let src = solid_img(16, 10, [200, 100, 50, 255]);

        let d0 = imaging::darken_image(&src, 0.0);
        assert_eq!(d0.get_pixel(0, 0).0, [200, 100, 50, 255]);

        let d50 = imaging::darken_image(&src, 0.5);
        assert_eq!(d50.get_pixel(0, 0).0, [100, 50, 25, 255]);

        let d100 = imaging::darken_image(&src, 1.0);
        assert_eq!(d100.get_pixel(0, 0).0, [0, 0, 0, 255]);

        // Semi-transparent PNG pixel
        let semi = solid_img(4, 4, [200, 200, 200, 128]);
        let d_semi = imaging::darken_image(&semi, 0.5);
        let p = d_semi.get_pixel(0, 0).0;
        assert!(p[3] > 180 && p[0] < 100);
    }

    #[test]
    fn test_filename_sanitization_and_auto_numbering() {
        assert_eq!(export::sanitize_file_name("  Sonntag: Blau / 2026* "), "Sonntag_ Blau _ 2026_");
        assert_eq!(export::sanitize_file_name("CON"), "CON_BG");
        assert_eq!(export::sanitize_file_name("  ... "), "");

        let tmp = std::env::temp_dir().join(format!("hgm_rust_num_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&tmp).unwrap();

        let mut cfg = AppSettings::default();
        cfg.output_directory = tmp.to_string_lossy().to_string();
        assert_eq!(export::get_next_auto_number_name(&cfg), "001");

        std::fs::create_dir_all(tmp.join("001")).unwrap();
        std::fs::write(tmp.join("001").join("001_Main.png"), [1, 2, 3]).unwrap();
        std::fs::write(tmp.join("004_Key.png"), [1, 2, 3]).unwrap();
        assert_eq!(export::get_next_auto_number_name(&cfg), "005");

        cfg.auto_number_prefix = "BG_".to_string();
        assert_eq!(export::get_next_auto_number_name(&cfg), "BG_001");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_export_library_all_structures_and_delete() {
        let tmp = std::env::temp_dir().join(format!("hgm_rust_exp_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&tmp).unwrap();
        let src_path = tmp.join("bright.png");
        let src = solid_img(64, 36, [240, 180, 120, 255]);
        imaging::save_image_atomic(&src, &src_path, 95).unwrap();
        let orig_bytes = std::fs::read(&src_path).unwrap();

        let out_dir = tmp.join("Output");

        // 1. Subfolder mode
        let mut cfg_sub = AppSettings::default();
        cfg_sub.output_directory = out_dir.to_string_lossy().to_string();
        cfg_sub.folder_structure = FolderStructureMode::SubfolderPerBackground;
        cfg_sub.export_format = ExportImageFormat::KeepOriginal;
        let plan_sub = export::build_export_plan("Sonntag_Blau", Some("png"), &cfg_sub);
        export::export_pair(Some(&src_path), &src, None, None, false, 50, &plan_sub, &cfg_sub).unwrap();
        assert_eq!(std::fs::read(&plan_sub.main_file_path).unwrap(), orig_bytes);

        let key_loaded = imaging::load_full_resolution(Path::new(&plan_sub.key_file_path)).unwrap();
        assert_eq!(key_loaded.image.to_rgba8().get_pixel(0, 0).0, [120, 90, 60, 255]);

        // Thumbnail check
        let thumb = imaging::load_thumbnail_data_url(Path::new(&plan_sub.key_file_path), 420);
        assert!(thumb.is_some());
        let (url, tw, th) = thumb.unwrap();
        assert!(url.starts_with("data:image/jpeg;base64,") && tw == 64 && th == 36);

        // 2. Flat mode auto-number
        let mut cfg_flat = cfg_sub.clone();
        cfg_flat.folder_structure = FolderStructureMode::FlatInOutputFolder;
        let plan_flat = export::build_export_plan("", Some("png"), &cfg_flat);
        assert_eq!(plan_flat.base_name, "001");
        export::export_pair(Some(&src_path), &src, None, None, false, 60, &plan_flat, &cfg_flat).unwrap();

        // 3. Separate Main/Key folders
        let mut cfg_split = cfg_sub.clone();
        cfg_split.folder_structure = FolderStructureMode::SeparateMainAndKeyFolders;
        cfg_split.export_format = ExportImageFormat::Jpeg;
        let plan_split = export::build_export_plan("Worship", Some("png"), &cfg_split);
        export::export_pair(Some(&src_path), &src, None, None, false, 40, &plan_split, &cfg_split).unwrap();

        let items = library::scan_library(&out_dir);
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|i| i.has_main && i.has_key));

        let sub_item = items.iter().find(|i| i.name == "Sonntag_Blau").unwrap();
        let deleted = library::delete_background_item(
            sub_item.main_file_path.as_deref(),
            sub_item.key_file_path.as_deref(),
            &sub_item.folder_path,
            &out_dir,
        )
        .unwrap();
        assert!(deleted);
        assert!(!out_dir.join("Sonntag_Blau").exists());
        assert_eq!(library::scan_library(&out_dir).len(), 2);

        // Dateien außerhalb des Ausgabeordners werden nie gelöscht (auch nicht über `..`)
        let outside = tmp.join("fremd.png");
        std::fs::write(&outside, b"x").unwrap();
        let sneaky = out_dir.join("..").join("fremd.png");
        for p in [outside.to_string_lossy().to_string(), sneaky.to_string_lossy().to_string()] {
            assert!(library::delete_background_item(Some(&p), None, "", &out_dir).is_err());
        }
        assert!(outside.exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_export_with_cleaned_key_keeps_main_original() {
        let tmp = std::env::temp_dir().join(format!("hgm_rust_clean_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&tmp).unwrap();
        let src_path = tmp.join("logo.png");
        let src = solid_img(32, 18, [240, 240, 240, 255]);
        imaging::save_image_atomic(&src, &src_path, 95).unwrap();
        let orig_bytes = std::fs::read(&src_path).unwrap();
        let cleaned = solid_img(32, 18, [100, 120, 140, 255]);

        let mut cfg = AppSettings::default();
        cfg.output_directory = tmp.join("Out").to_string_lossy().to_string();
        let plan = export::build_export_plan("Bereinigt", Some("png"), &cfg);
        let key = export::export_pair(Some(&src_path), &src, None, Some(&cleaned), false, 50, &plan, &cfg).unwrap();

        // Main: unverändertes Original (1:1-Kopie), Key: abgedunkeltes bereinigtes Bild
        assert_eq!(std::fs::read(&plan.main_file_path).unwrap(), orig_bytes);
        assert_eq!(key.to_rgba8().get_pixel(0, 0).0, [50, 60, 70, 255]);
        let key_loaded = imaging::load_full_resolution(Path::new(&plan.key_file_path)).unwrap();
        assert_eq!(key_loaded.image.to_rgba8().get_pixel(5, 5).0, [50, 60, 70, 255]);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_export_with_overlay_changes_only_main() {
        let tmp = std::env::temp_dir().join(format!("hgm_rust_overlay_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&tmp).unwrap();
        let src_path = tmp.join("bild.png");
        let src = solid_img(32, 18, [200, 200, 200, 255]);
        imaging::save_image_atomic(&src, &src_path, 95).unwrap();

        // Logo: weißes Quadrat oben links, Rest transparent
        let mut overlay = RgbaImage::new(32, 18);
        for y in 0..4 {
            for x in 0..4 {
                overlay.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let main = DynamicImage::ImageRgba8(imaging::composite_over(&src.to_rgba8(), &overlay));

        let mut cfg = AppSettings::default();
        cfg.output_directory = tmp.join("Out").to_string_lossy().to_string();
        let plan = export::build_export_plan("Logo", Some("png"), &cfg);
        let key = export::export_pair(Some(&src_path), &src, Some(&main), None, false, 50, &plan, &cfg).unwrap();

        let main_loaded = imaging::load_full_resolution(Path::new(&plan.main_file_path)).unwrap().image.to_rgba8();
        assert_eq!(main_loaded.get_pixel(1, 1).0, [255, 255, 255, 255]);
        assert_eq!(main_loaded.get_pixel(20, 10).0, [200, 200, 200, 255]);
        // Key bleibt ohne Logo
        assert_eq!(key.to_rgba8().get_pixel(1, 1).0, [100, 100, 100, 255]);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_atem_yuv422a_rle_and_safe_chunks() {
        let black = RgbaImage::from_pixel(16, 4, Rgba([0, 0, 0, 255]));
        let black_yuv = atem::encoder::rgba_to_atem_yuv422a(&black);
        assert_eq!(&black_yuv[0..8], &[0xFF, 0xF8, 0x00, 0x40, 0xFF, 0xF8, 0x00, 0x40]);

        let white = RgbaImage::from_pixel(16, 4, Rgba([255, 255, 255, 255]));
        let white_yuv = atem::encoder::rgba_to_atem_yuv422a(&white);
        assert_eq!(&white_yuv[0..8], &[0xFF, 0xF8, 0x03, 0xAC, 0xFF, 0xF8, 0x03, 0xAC]);

        let rle_solid = atem::encoder::encode_rle(&black_yuv);
        assert_eq!(rle_solid.len(), 24);
        assert_eq!(atem::encoder::decode_rle(&rle_solid).unwrap(), black_yuv);

        // Adversarial RLE test with literal 0xFEFEFEFEFEFEFEFE marker
        let mut synthetic = Vec::with_capacity(8 * 300);
        for b in 0..300u64 {
            let val = match b {
                0..=4 => 0x1122_3344_5566_7788,
                5 => atem::encoder::RLE_MARKER,
                10..=89 => 0xFFF8_0040_FFF8_0040,
                _ => b.wrapping_mul(0x0102_0304_0506_0708),
            };
            synthetic.extend_from_slice(&val.to_be_bytes());
        }
        let rle = atem::encoder::encode_rle(&synthetic);
        assert_eq!(atem::encoder::decode_rle(&rle).unwrap(), synthetic);

        let chunks = atem::encoder::split_rle_into_safe_chunks(&rle, 120);
        assert!(chunks.len() > 1);
        for ch in &chunks {
            assert!(ch.len() <= 120 && ch.len() % 8 == 0);
            atem::encoder::decode_rle(ch).unwrap();
        }
        let reassembled: Vec<u8> = chunks.into_iter().flatten().collect();
        assert_eq!(reassembled, rle);
    }

    #[test]
    fn test_atem_packets_and_mdns_parser() {
        let hello = atem::client::build_hello_packet(0x1234);
        assert_eq!(hello.len(), 20);
        assert_eq!(&hello[0..4], &[0x10, 0x14, 0x12, 0x34]);
        assert_eq!(hello[12], 0x01);

        let ftsd = atem::client::build_ftsd_command(3, 0, 7, 8_294_400, 0x0001);
        assert_eq!(ftsd.len(), 24);
        assert_eq!(&ftsd[4..8], b"FTSD");
        assert_eq!(u16::from_be_bytes([ftsd[14], ftsd[15]]), 7);
        assert_eq!(u32::from_be_bytes([ftsd[16], ftsd[17], ftsd[18], ftsd[19]]), 8_294_400);

        let md5: [u8; 16] = std::array::from_fn(|i| (i + 1) as u8);
        let ftfd = atem::client::build_ftfd_command(3, "Sonntag_Main", "", &md5);
        assert_eq!(ftfd.len(), 220);
        assert_eq!(&ftfd[10..22], b"Sonntag_Main");
        assert_eq!(&ftfd[8 + 194..8 + 210], &md5);

        let mpss = atem::client::build_mpss_still_command(1, 11);
        assert_eq!(mpss.len(), 16);
        assert_eq!(&mpss[8..12], &[0x03, 1, 1, 11]);

        // Synthetic mDNS response
        let mut pkt = Vec::new();
        let write_name = |v: &mut Vec<u8>, fqdn: &str| {
            for p in fqdn.split('.').filter(|s| !s.is_empty()) {
                v.push(p.len() as u8);
                v.extend_from_slice(p.as_bytes());
            }
            v.push(0);
        };
        pkt.extend_from_slice(&[0, 0, 0x84, 0x00, 0, 0, 0, 4, 0, 0, 0, 0]);
        let inst = "ATEM4ME._blackmagic._tcp.local";
        let host = "atem4me.local";

        write_name(&mut pkt, "_blackmagic._tcp.local");
        pkt.extend_from_slice(&12u16.to_be_bytes());
        pkt.extend_from_slice(&1u16.to_be_bytes());
        pkt.extend_from_slice(&120u32.to_be_bytes());
        let mut ptr_d = Vec::new();
        write_name(&mut ptr_d, inst);
        pkt.extend_from_slice(&(ptr_d.len() as u16).to_be_bytes());
        pkt.extend_from_slice(&ptr_d);

        write_name(&mut pkt, inst);
        pkt.extend_from_slice(&16u16.to_be_bytes());
        pkt.extend_from_slice(&1u16.to_be_bytes());
        pkt.extend_from_slice(&120u32.to_be_bytes());
        let mut txt_d = Vec::new();
        for t in ["txtvers=1", "class=AtemSwitcher", "name=ATEM 4 M/E Constellation HD", "release version=9.4"] {
            txt_d.push(t.len() as u8);
            txt_d.extend_from_slice(t.as_bytes());
        }
        pkt.extend_from_slice(&(txt_d.len() as u16).to_be_bytes());
        pkt.extend_from_slice(&txt_d);

        write_name(&mut pkt, inst);
        pkt.extend_from_slice(&33u16.to_be_bytes());
        pkt.extend_from_slice(&1u16.to_be_bytes());
        pkt.extend_from_slice(&120u32.to_be_bytes());
        let mut srv_d = vec![0, 0, 0, 0, 0x26, 0xB6];
        write_name(&mut srv_d, host);
        pkt.extend_from_slice(&(srv_d.len() as u16).to_be_bytes());
        pkt.extend_from_slice(&srv_d);

        write_name(&mut pkt, host);
        pkt.extend_from_slice(&1u16.to_be_bytes());
        pkt.extend_from_slice(&1u16.to_be_bytes());
        pkt.extend_from_slice(&120u32.to_be_bytes());
        pkt.extend_from_slice(&4u16.to_be_bytes());
        pkt.extend_from_slice(&[192, 168, 10, 240]);

        let found = Mutex::new(HashMap::new());
        atem::discovery::parse_and_collect_mdns_response(&pkt, Ipv4Addr::new(192, 168, 10, 240), &found);
        let map = found.lock().unwrap();
        assert_eq!(map.len(), 1);
        let dev = map.get("192.168.10.240").unwrap();
        assert_eq!(dev.name, "ATEM 4 M/E Constellation HD");
        assert_eq!(dev.release_version, "9.4");
    }

    #[test]
    fn test_settings_language_persistence() {
        let tmp = std::env::temp_dir().join(format!("hgm_rust_lang_{}", rand::random::<u32>()));
        std::fs::create_dir_all(&tmp).unwrap();
        let cfg_path = tmp.join("settings.json");

        // 1. Legacy JSON without "Language" field defaults safely to Deutsch ("de")
        std::fs::write(&cfg_path, r#"{"Theme":"Dark","DefaultDarknessPercent":65}"#).unwrap();
        let loaded_legacy = settings::load_settings(&cfg_path);
        assert_eq!(loaded_legacy.language, AppLanguage::De);
        assert_eq!(loaded_legacy.theme, AppThemeMode::Dark);
        assert_eq!(loaded_legacy.default_darkness_percent, 65);

        // 2. Saving English & Norwegian persists cleanly across restarts
        for lang in [AppLanguage::En, AppLanguage::No, AppLanguage::De] {
            let mut s = AppSettings::default();
            s.language = lang;
            settings::save_settings(&cfg_path, &s).unwrap();
            let reloaded = settings::load_settings(&cfg_path);
            assert_eq!(reloaded.language, lang);
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
