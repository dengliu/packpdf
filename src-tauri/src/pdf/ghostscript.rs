use crate::bin_paths::{resolve_ghostscript, GhostscriptLocation};
use crate::pdf::{CompressionQuality, PdfError, ProgressEvent};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub gs_available: bool,
    pub gs_version: Option<String>,
    pub gs_path: Option<String>,
    pub gs_bundled: bool,
    pub rust_engine: bool,
}

fn parse_page_number(line: &str) -> Option<u32> {
    let idx = line.find("Page ")?;
    let rest = &line[idx + 5..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok()
}

fn run_gs(
    gs: &GhostscriptLocation,
    args: &[String],
    on_progress: Option<&dyn Fn(ProgressEvent)>,
) -> Result<String, PdfError> {
    let mut cmd = Command::new(&gs.binary);
    cmd.args(args)
        .envs(&gs.env)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| PdfError::Ghostscript(format!("Failed to start Ghostscript: {e}")))?;

    let mut stdout_acc = String::new();
    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(cb) = on_progress {
                if let Some(page) = parse_page_number(&line) {
                    cb(ProgressEvent {
                        stage: "processing".to_string(),
                        current: None,
                        total: None,
                        file: None,
                        page: Some(page),
                    });
                }
            }
            stdout_acc.push_str(&line);
            stdout_acc.push('\n');
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|e| PdfError::Ghostscript(format!("Failed waiting for Ghostscript: {e}")))?;

    if output.status.success() {
        Ok(stdout_acc)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let code = output
            .status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".to_string());
        Err(PdfError::Ghostscript(format!(
            "Ghostscript exited with code {code}: {stderr}"
        )))
    }
}

pub fn get_engine_info(resource_dir: Option<&Path>) -> EngineInfo {
    let Some(gs) = resolve_ghostscript(resource_dir) else {
        return EngineInfo {
            gs_available: false,
            gs_version: None,
            gs_path: None,
            gs_bundled: false,
            rust_engine: true,
        };
    };

    let version_out = run_gs(&gs, &["--version".to_string()], None).ok();
    let version = version_out.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

    EngineInfo {
        gs_available: version.is_some(),
        gs_version: version,
        gs_path: Some(gs.binary.to_string_lossy().into_owned()),
        gs_bundled: gs.bundled,
        rust_engine: true,
    }
}

pub fn gs_merge_pdfs(
    gs: &GhostscriptLocation,
    pdf_paths: &[PathBuf],
    output_path: &Path,
    on_progress: &dyn Fn(ProgressEvent),
) -> Result<(), PdfError> {
    let mut args = vec![
        "-dNOPAUSE".to_string(),
        "-dBATCH".to_string(),
        "-dSAFER".to_string(),
        "-sDEVICE=pdfwrite".to_string(),
        "-dCompatibilityLevel=1.4".to_string(),
        format!("-sOutputFile={}", output_path.display()),
    ];
    for p in pdf_paths {
        args.push(p.to_string_lossy().into_owned());
    }
    run_gs(gs, &args, Some(on_progress))?;
    Ok(())
}

pub fn gs_compress_pdfs(
    gs: &GhostscriptLocation,
    pdf_paths: &[PathBuf],
    output_path: &Path,
    quality: CompressionQuality,
    on_progress: &dyn Fn(ProgressEvent),
) -> Result<(), PdfError> {
    let color_dpi = quality.color_dpi();
    let mono_dpi = quality.mono_dpi();

    let mut args = vec![
        "-dNOPAUSE".to_string(),
        "-dBATCH".to_string(),
        "-dSAFER".to_string(),
        "-sDEVICE=pdfwrite".to_string(),
        "-dCompatibilityLevel=1.4".to_string(),
        format!("-dPDFSETTINGS={}", quality.gs_setting()),
        "-dDownsampleColorImages=true".to_string(),
        "-dDownsampleGrayImages=true".to_string(),
        "-dDownsampleMonoImages=true".to_string(),
        format!("-dColorImageResolution={color_dpi}"),
        format!("-dGrayImageResolution={color_dpi}"),
        format!("-dMonoImageResolution={mono_dpi}"),
        format!("-sOutputFile={}", output_path.display()),
    ];
    for p in pdf_paths {
        args.push(p.to_string_lossy().into_owned());
    }
    run_gs(gs, &args, Some(on_progress))?;
    Ok(())
}

pub fn gs_convert_ps(
    gs: &GhostscriptLocation,
    input_path: &Path,
    output_path: &Path,
) -> Result<(), PdfError> {
    let args = vec![
        "-dNOPAUSE".to_string(),
        "-dBATCH".to_string(),
        "-dSAFER".to_string(),
        "-sDEVICE=pdfwrite".to_string(),
        "-dCompatibilityLevel=1.4".to_string(),
        format!("-sOutputFile={}", output_path.display()),
        input_path.to_string_lossy().into_owned(),
    ];
    run_gs(gs, &args, None)?;
    Ok(())
}
