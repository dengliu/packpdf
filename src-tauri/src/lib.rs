pub mod bin_paths;
pub mod commands;
pub mod converter;
pub mod pdf;
pub mod settings;

use crate::commands::apply_window_theme;
use crate::settings::{load_settings, settings_file_path};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            if let Ok(config_dir) = app.path().app_config_dir() {
                let settings = load_settings(&settings_file_path(&config_dir));
                apply_window_theme(app.handle(), settings.theme);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::inspect_files,
            commands::merge_pdfs,
            commands::compress_pdf,
            commands::get_settings,
            commands::set_settings,
            commands::get_engine_info,
            commands::reveal_in_finder,
            commands::get_default_save_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PackPDF application");
}
