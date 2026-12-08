use crate::clipboard::{read_system_clipboard, ClipboardStore};
use crate::converter::detect::{detect_format, InputFormat};
use crate::pdf::engine::{compress_files, merge_files, CompressResult, EngineConfig, MergeResult};
use crate::pdf::ghostscript::{get_engine_info as detect_engine_info, EngineInfo};
use crate::pdf::CompressionQuality;
use crate::settings::{load_settings, save_settings, settings_file_path, AppSettings, ThemeMode};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State, Theme};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub ext: String,
    pub format: InputFormat,
    pub category: String,
    pub label: String,
    pub supported: bool,
    #[serde(default)]
    pub from_clipboard: bool,
}

pub fn apply_window_theme(app: &AppHandle, theme: ThemeMode) {
    if let Some(window) = app.get_webview_window("main") {
        let native_theme = match theme {
            ThemeMode::System => None,
            ThemeMode::Light => Some(Theme::Light),
            ThemeMode::Dark => Some(Theme::Dark),
        };
        let _ = window.set_theme(native_theme);
    }
}

fn config_settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    let config_dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Failed to resolve app config directory: {e}"))?;
    Ok(settings_file_path(&config_dir))
}

#[tauri::command]
pub fn inspect_files(paths: Vec<String>) -> Result<Vec<FileEntry>, String> {
    let mut entries = Vec::with_capacity(paths.len());

    for raw in paths {
        let pb = PathBuf::from(&raw);
        let meta = match fs::metadata(&pb) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if !meta.is_file() {
            continue;
        }

        let name = pb
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();
        let ext = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{}", e.to_ascii_lowercase()))
            .unwrap_or_default();
        let format = detect_format(&pb).unwrap_or(InputFormat::Unsupported);
        let category = format.category().to_string();
        let label = format.display_label(&ext);
        let supported = format != InputFormat::Unsupported;

        entries.push(FileEntry {
            path: raw,
            name,
            size: meta.len(),
            ext,
            format,
            category,
            label,
            supported,
            from_clipboard: false,
        });
    }

    Ok(entries)
}

#[tauri::command]
pub async fn merge_pdfs(
    app: AppHandle,
    files: Vec<String>,
    output_path: String,
) -> Result<MergeResult, String> {
    let input_paths: Vec<PathBuf> = files.into_iter().map(PathBuf::from).collect();
    let out_path = PathBuf::from(output_path);
    let resource_dir = app.path().resource_dir().ok();
    let app_handle = app.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let config = EngineConfig {
            resource_dir,
            force_rust_engine: false,
        };
        merge_files(&input_paths, &out_path, &config, &|progress| {
            let _ = app_handle.emit("operation-progress", &progress);
        })
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("Background task error: {e}"))?
}

#[tauri::command]
pub async fn compress_pdf(
    app: AppHandle,
    files: Vec<String>,
    output_path: String,
    quality: CompressionQuality,
) -> Result<CompressResult, String> {
    let input_paths: Vec<PathBuf> = files.into_iter().map(PathBuf::from).collect();
    let out_path = PathBuf::from(output_path);
    let resource_dir = app.path().resource_dir().ok();
    let app_handle = app.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let config = EngineConfig {
            resource_dir,
            force_rust_engine: false,
        };
        compress_files(&input_paths, &out_path, quality, &config, &|progress| {
            let _ = app_handle.emit("operation-progress", &progress);
        })
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("Background task error: {e}"))?
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Result<AppSettings, String> {
    let path = config_settings_path(&app)?;
    Ok(load_settings(&path))
}

#[tauri::command]
pub fn set_settings(app: AppHandle, settings: AppSettings) -> Result<AppSettings, String> {
    let path = config_settings_path(&app)?;
    save_settings(&path, &settings).map_err(|e| format!("Failed to save settings: {e}"))?;
    apply_window_theme(&app, settings.theme);
    Ok(settings)
}

#[tauri::command]
pub fn get_engine_info(app: AppHandle) -> EngineInfo {
    let resource_dir = app.path().resource_dir().ok();
    detect_engine_info(resource_dir.as_deref())
}

#[tauri::command]
pub fn reveal_in_finder(path: String) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(&path)
        .map_err(|e| format!("Failed to reveal file: {e}"))
}

#[tauri::command]
pub fn get_default_save_dir(app: AppHandle) -> Option<String> {
    app.path()
        .download_dir()
        .ok()
        .or_else(|| app.path().home_dir().ok().map(|h| h.join("Downloads")))
        .map(|p| p.to_string_lossy().into_owned())
}

pub fn inspect_clipboard_paths(paths: Vec<PathBuf>) -> Result<Vec<FileEntry>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let path_strings: Vec<String> = paths
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let mut entries = inspect_files(path_strings)?;
    for entry in &mut entries {
        entry.from_clipboard = true;
    }
    Ok(entries)
}

#[tauri::command]
pub fn paste_from_clipboard(store: State<'_, ClipboardStore>) -> Result<Vec<FileEntry>, String> {
    let content = read_system_clipboard()?;
    let paths = store.materialize(content)?;
    inspect_clipboard_paths(paths)
}
