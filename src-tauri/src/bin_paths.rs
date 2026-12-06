use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct GhostscriptLocation {
    pub binary: PathBuf,
    pub env: HashMap<String, String>,
    pub bundled: bool,
}

fn gs_binary_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "gswin64c.exe"
    }
    #[cfg(not(target_os = "windows"))]
    {
        "gs"
    }
}

fn push_gs_resource_paths(base: &Path, paths: &mut Vec<String>) {
    for rel in [
        "Resource/Init",
        "Resource",
        "Resource/Font",
        "lib",
        "fonts",
        "iccprofiles",
    ] {
        let candidate = base.join(rel);
        if candidate.is_dir() {
            paths.push(candidate.to_string_lossy().into_owned());
        }
    }
}

fn build_bundled_env(bin_dir: &Path) -> HashMap<String, String> {
    let mut env_map = HashMap::new();
    let mut share_paths: Vec<String> = Vec::new();

    let share_gs_dir = bin_dir.join("share").join("ghostscript");
    if share_gs_dir.is_dir() {
        // Direct layout (Ghostscript 10.05+ Homebrew bottles): share/ghostscript/Resource/Init
        push_gs_resource_paths(&share_gs_dir, &mut share_paths);

        // Versioned layout (older bottles): share/ghostscript/<ver>/Resource/Init
        if let Ok(entries) = fs::read_dir(&share_gs_dir) {
            for entry in entries.flatten() {
                let ver_dir = entry.path();
                if ver_dir.is_dir() {
                    let name = entry.file_name();
                    let name_str = name.to_string_lossy();
                    if !matches!(
                        name_str.as_ref(),
                        "Resource" | "lib" | "fonts" | "iccprofiles" | "doc" | "examples"
                    ) {
                        push_gs_resource_paths(&ver_dir, &mut share_paths);
                    }
                }
            }
        }
    }

    let glib_dir = bin_dir.join("glib");
    if glib_dir.exists() {
        share_paths.push(glib_dir.to_string_lossy().into_owned());
    }

    if !share_paths.is_empty() {
        let sep = if cfg!(target_os = "windows") { ";" } else { ":" };
        env_map.insert("GS_LIB".to_string(), share_paths.join(sep));
    }

    let lib_dir = bin_dir.join("lib");
    if lib_dir.exists() {
        let lib_str = lib_dir.to_string_lossy().into_owned();
        #[cfg(target_os = "macos")]
        {
            env_map.insert("DYLD_LIBRARY_PATH".to_string(), lib_str);
        }
        #[cfg(target_os = "linux")]
        {
            env_map.insert("LD_LIBRARY_PATH".to_string(), lib_str);
        }
    }

    let fontconfig_dir = bin_dir.join("etc").join("fonts");
    if fontconfig_dir.exists() {
        env_map.insert(
            "FONTCONFIG_PATH".to_string(),
            fontconfig_dir.to_string_lossy().into_owned(),
        );
    }

    env_map
}

fn check_bin_dir(bin_dir: &Path) -> Option<GhostscriptLocation> {
    let binary = bin_dir.join(gs_binary_name());
    if binary.is_file() {
        Some(GhostscriptLocation {
            binary,
            env: build_bundled_env(bin_dir),
            bundled: true,
        })
    } else {
        None
    }
}

fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Resolves Ghostscript in priority order:
/// 1. Tauri packaged resource directory (`resources/bin/gs` or `bin/gs`)
/// 2. Development checkout (`src-tauri/resources/bin/gs` or legacy `bin/<os>-<arch>/gs`)
/// 3. System PATH (`gs`)
pub fn resolve_ghostscript(resource_dir: Option<&Path>) -> Option<GhostscriptLocation> {
    if let Some(res_dir) = resource_dir {
        for rel in ["resources/bin", "bin"] {
            if let Some(loc) = check_bin_dir(&res_dir.join(rel)) {
                return Some(loc);
            }
        }
    }

    // Check relative to current working directory and manifest directory in dev/test
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut dev_candidates = vec![
        manifest_dir.join("resources").join("bin"),
    ];

    if let Ok(cwd) = env::current_dir() {
        dev_candidates.push(cwd.join("src-tauri").join("resources").join("bin"));
        dev_candidates.push(cwd.join("resources").join("bin"));

        let platform = match env::consts::OS {
            "macos" => "darwin",
            other => other,
        };
        let arch = match env::consts::ARCH {
            "aarch64" => "arm64",
            "x86_64" => "x64",
            other => other,
        };
        dev_candidates.push(cwd.join("bin").join(format!("{platform}-{arch}")));
        if let Some(parent) = manifest_dir.parent() {
            dev_candidates.push(parent.join("bin").join(format!("{platform}-{arch}")));
        }
    }

    for dir in dev_candidates {
        if let Some(loc) = check_bin_dir(&dir) {
            return Some(loc);
        }
    }

    #[cfg(target_os = "windows")]
    let system_names = &["gswin64c.exe", "gswin32c.exe", "gs.exe"];
    #[cfg(not(target_os = "windows"))]
    let system_names = &["gs"];

    find_in_path(system_names).map(|binary| GhostscriptLocation {
        binary,
        env: HashMap::new(),
        bundled: false,
    })
}
