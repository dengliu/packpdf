use packpdf_lib::settings::{load_settings, save_settings, settings_file_path, AppSettings, ThemeMode};
use std::fs;
use tempfile::TempDir;

#[test]
fn settings_default_to_system_when_missing() {
    let dir = TempDir::new().unwrap();
    let path = settings_file_path(dir.path());
    assert!(!path.exists());

    let loaded = load_settings(&path);
    assert_eq!(loaded, AppSettings { theme: ThemeMode::System });
}

#[test]
fn settings_roundtrip_all_theme_modes() {
    let dir = TempDir::new().unwrap();
    let path = settings_file_path(dir.path());

    for theme in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System] {
        let expected = AppSettings { theme };
        save_settings(&path, &expected).unwrap();
        assert!(path.is_file());

        let reloaded = load_settings(&path);
        assert_eq!(reloaded, expected);
    }
}

#[test]
fn settings_recover_gracefully_from_corrupt_or_unknown_json() {
    let dir = TempDir::new().unwrap();
    let path = settings_file_path(dir.path());

    fs::write(&path, "{ not valid json").unwrap();
    assert_eq!(load_settings(&path).theme, ThemeMode::System);

    fs::write(&path, r#"{"theme":"neon-invalid"}"#).unwrap();
    assert_eq!(load_settings(&path).theme, ThemeMode::System);

    fs::write(&path, r#"{}"#).unwrap();
    assert_eq!(load_settings(&path).theme, ThemeMode::System);
}

#[test]
fn settings_creates_nested_parent_directories() {
    let dir = TempDir::new().unwrap();
    let nested = dir.path().join("nested").join("config").join("settings.json");

    save_settings(&nested, &AppSettings { theme: ThemeMode::Dark }).unwrap();
    assert_eq!(load_settings(&nested).theme, ThemeMode::Dark);
}
