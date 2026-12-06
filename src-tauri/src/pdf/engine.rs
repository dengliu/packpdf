use crate::bin_paths::resolve_ghostscript;
use crate::converter::ensure_pdf;
use crate::pdf::compressor::compress_pdfs_rust;
use crate::pdf::ghostscript::{gs_compress_pdfs, gs_merge_pdfs};
use crate::pdf::merger::{count_pdf_pages, merge_pdfs_rust};
use crate::pdf::{CompressionQuality, PdfError, ProgressEvent};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

#[derive(Debug, Clone, Default)]
pub struct EngineConfig {
    pub resource_dir: Option<PathBuf>,
    /// When true, bypasses Ghostscript and uses the pure-Rust engine exclusively (useful for testing fallback behavior).
    pub force_rust_engine: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeResult {
    pub output_path: String,
    pub output_size: u64,
    pub page_count: usize,
    pub engine_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressResult {
    pub output_path: String,
    pub output_size: u64,
    pub original_size: u64,
    pub ratio: f64,
    pub page_count: usize,
    pub engine_used: String,
}

fn prepare_pdfs(
    input_files: &[PathBuf],
    tmp_dir: &Path,
    gs: Option<&crate::bin_paths::GhostscriptLocation>,
    on_progress: &dyn Fn(ProgressEvent),
) -> Result<Vec<PathBuf>, PdfError> {
    if input_files.is_empty() {
        return Err(PdfError::InvalidInput("No input files selected".to_string()));
    }

    let total = input_files.len();
    let mut pdf_paths = Vec::with_capacity(total);

    for (idx, input_path) in input_files.iter().enumerate() {
        let file_name = input_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();

        on_progress(ProgressEvent {
            stage: "converting".to_string(),
            current: Some(idx + 1),
            total: Some(total),
            file: Some(file_name),
            page: None,
        });

        let converted = ensure_pdf(input_path, tmp_dir, idx, gs)?;
        pdf_paths.push(converted.path);
    }

    Ok(pdf_paths)
}

/// Hybrid Merge pipeline:
/// 1. Converts all non-PDF inputs to PDF natively in Rust (plus OS/GS converters where needed).
/// 2. Merges losslessly in pure Rust (`lopdf`) for maximum speed and vector fidelity.
/// 3. Automatically falls back to Ghostscript if `lopdf` encounters a malformed or encrypted PDF.
pub fn merge_files(
    input_files: &[PathBuf],
    output_path: &Path,
    config: &EngineConfig,
    on_progress: &dyn Fn(ProgressEvent),
) -> Result<MergeResult, PdfError> {
    let tmp_dir = TempDir::new()?;
    let gs = if config.force_rust_engine {
        None
    } else {
        resolve_ghostscript(config.resource_dir.as_deref())
    };

    let pdf_paths = prepare_pdfs(input_files, tmp_dir.path(), gs.as_ref(), on_progress)?;

    on_progress(ProgressEvent {
        stage: "merging".to_string(),
        current: Some(0),
        total: Some(pdf_paths.len()),
        file: None,
        page: None,
    });

    let (page_count, engine_used) = match merge_pdfs_rust(&pdf_paths, output_path) {
        Ok(pages) => (pages, "rust".to_string()),
        Err(rust_err) => {
            if let Some(gs_loc) = gs.as_ref() {
                gs_merge_pdfs(gs_loc, &pdf_paths, output_path, on_progress)?;
                (count_pdf_pages(output_path), "ghostscript-fallback".to_string())
            } else {
                return Err(rust_err);
            }
        }
    };

    on_progress(ProgressEvent {
        stage: "done".to_string(),
        current: None,
        total: None,
        file: None,
        page: None,
    });

    let output_size = fs::metadata(output_path)?.len();
    Ok(MergeResult {
        output_path: output_path.to_string_lossy().into_owned(),
        output_size,
        page_count,
        engine_used,
    })
}

/// Hybrid Compress pipeline:
/// 1. Converts all non-PDF inputs to PDF natively in Rust.
/// 2. Compresses with bundled/system Ghostscript when available for best compression ratio.
/// 3. Automatically falls back to the pure-Rust compressor when Ghostscript is unavailable.
pub fn compress_files(
    input_files: &[PathBuf],
    output_path: &Path,
    quality: CompressionQuality,
    config: &EngineConfig,
    on_progress: &dyn Fn(ProgressEvent),
) -> Result<CompressResult, PdfError> {
    if input_files.is_empty() {
        return Err(PdfError::InvalidInput("No input files selected".to_string()));
    }

    let mut original_size = 0u64;
    for path in input_files {
        original_size += fs::metadata(path)?.len();
    }

    let tmp_dir = TempDir::new()?;
    let gs = if config.force_rust_engine {
        None
    } else {
        resolve_ghostscript(config.resource_dir.as_deref())
    };

    let pdf_paths = prepare_pdfs(input_files, tmp_dir.path(), gs.as_ref(), on_progress)?;

    on_progress(ProgressEvent {
        stage: "compressing".to_string(),
        current: None,
        total: Some(pdf_paths.len()),
        file: None,
        page: None,
    });

    let (page_count, engine_used) = if let Some(gs_loc) = gs.as_ref() {
        match gs_compress_pdfs(gs_loc, &pdf_paths, output_path, quality, on_progress) {
            Ok(()) => (count_pdf_pages(output_path), "ghostscript".to_string()),
            Err(_) => {
                // Fallback to Rust compressor if Ghostscript invocation fails unexpectedly
                let pages = compress_pdfs_rust(&pdf_paths, output_path, quality, tmp_dir.path())?;
                (pages, "rust-fallback".to_string())
            }
        }
    } else {
        let pages = compress_pdfs_rust(&pdf_paths, output_path, quality, tmp_dir.path())?;
        (pages, "rust".to_string())
    };

    on_progress(ProgressEvent {
        stage: "done".to_string(),
        current: None,
        total: None,
        file: None,
        page: None,
    });

    let output_size = fs::metadata(output_path)?.len();
    let ratio = if original_size > 0 {
        ((1.0 - (output_size as f64 / original_size as f64)) * 1000.0).round() / 10.0
    } else {
        0.0
    };

    Ok(CompressResult {
        output_path: output_path.to_string_lossy().into_owned(),
        output_size,
        original_size,
        ratio,
        page_count,
        engine_used,
    })
}
