use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppThemeMode {
    Light,
    Dark,
}

impl Default for AppThemeMode {
    fn default() -> Self {
        Self::Light
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppLanguage {
    #[serde(rename = "de")]
    De,
    #[serde(rename = "en")]
    En,
    #[serde(rename = "no")]
    No,
}

impl Default for AppLanguage {
    fn default() -> Self {
        Self::De
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FolderStructureMode {
    SubfolderPerBackground,
    FlatInOutputFolder,
    SeparateMainAndKeyFolders,
}

impl Default for FolderStructureMode {
    fn default() -> Self {
        Self::SubfolderPerBackground
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportImageFormat {
    KeepOriginal,
    Png,
    Jpeg,
}

impl Default for ExportImageFormat {
    fn default() -> Self {
        Self::KeepOriginal
    }
}

/// Compatible JSON schema with existing `%APPDATA%\HintergrundMaker\settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppSettings {
    pub theme: AppThemeMode,
    pub language: AppLanguage,
    pub default_darkness_percent: u8,
    pub output_directory: String,
    pub folder_structure: FolderStructureMode,
    pub export_format: ExportImageFormat,
    pub jpeg_quality: u8,
    pub auto_number_prefix: String,
    pub auto_number_digits: u8,
    pub show_lyrics_overlay_by_default: bool,
    pub atem_ip_address: String,
    pub atem_device_name: String,
    pub atem_upload_by_default: bool,
    pub atem_apply_media_players_by_default: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: AppThemeMode::Light,
            language: AppLanguage::De,
            default_darkness_percent: 50,
            output_directory: default_output_directory(),
            folder_structure: FolderStructureMode::SubfolderPerBackground,
            export_format: ExportImageFormat::KeepOriginal,
            jpeg_quality: 95,
            auto_number_prefix: String::new(),
            auto_number_digits: 3,
            show_lyrics_overlay_by_default: true,
            atem_ip_address: String::new(),
            atem_device_name: String::new(),
            atem_upload_by_default: false,
            atem_apply_media_players_by_default: false,
        }
    }
}

impl AppSettings {
    pub fn sanitized(&self) -> Self {
        let out_dir = self.output_directory.trim();
        Self {
            theme: self.theme,
            language: self.language,
            default_darkness_percent: self.default_darkness_percent.min(100),
            output_directory: if out_dir.is_empty() {
                default_output_directory()
            } else {
                out_dir.to_string()
            },
            folder_structure: self.folder_structure,
            export_format: self.export_format,
            jpeg_quality: self.jpeg_quality.clamp(70, 100),
            auto_number_prefix: self.auto_number_prefix.trim().to_string(),
            auto_number_digits: self.auto_number_digits.clamp(1, 6),
            show_lyrics_overlay_by_default: self.show_lyrics_overlay_by_default,
            atem_ip_address: self.atem_ip_address.trim().to_string(),
            atem_device_name: self.atem_device_name.trim().to_string(),
            atem_upload_by_default: self.atem_upload_by_default,
            atem_apply_media_players_by_default: self.atem_apply_media_players_by_default,
        }
    }
}

pub fn default_output_directory() -> String {
    let base = dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("HintergrundMaker").to_string_lossy().to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedImageMeta {
    pub file_name: String,
    pub file_path: Option<String>,
    pub width: u32,
    pub height: u32,
    pub aspect_ratio: String,
    pub meta_summary: String,
    pub mime_type: String,
    pub version: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPlan {
    pub base_name: String,
    pub next_auto_number: String,
    pub target_directory: String,
    pub main_file_path: String,
    pub key_file_path: String,
    pub main_relative: String,
    pub key_relative: String,
    pub output_extension: String,
    pub any_file_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOutcome {
    pub success: bool,
    pub base_name: String,
    pub main_file_path: String,
    pub key_file_path: String,
    pub atem_uploaded: bool,
    pub atem_main_slot: Option<u16>,
    pub atem_key_slot: Option<u16>,
    pub atem_applied: bool,
    pub atem_error: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundItem {
    pub name: String,
    pub main_file_path: Option<String>,
    pub key_file_path: Option<String>,
    pub folder_path: String,
    pub primary_explorer_path: String,
    pub has_main: bool,
    pub has_key: bool,
    pub last_modified_unix: i64,
    pub last_modified_display: String,
    pub total_size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailResponse {
    pub key_data_url: Option<String>,
    pub main_data_url: Option<String>,
    pub resolution_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSyncPayload {
    pub darkness_percent: u8,
    pub show_lyrics: bool,
    pub language: AppLanguage,
    pub image_version: u64,
    pub is_static_preview: bool,
    pub static_label: String,
    pub has_image: bool,
    /// Key basiert auf dem bereinigten Bild ("Logos und Text entfernen")
    pub has_cleaned: bool,
    /// Auf Main sind Logos oder Texte platziert
    pub has_overlay: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InpaintStatus {
    pub model_installed: bool,
    pub model_size_bytes: u64,
    pub has_cleaned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InpaintOutcome {
    pub version: u64,
    pub regions: usize,
}

/// Fortschritt für die Oberfläche: `stage` = "download" | "load" | "run"
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InpaintProgress {
    pub stage: String,
    pub done: u64,
    pub total: u64,
}
