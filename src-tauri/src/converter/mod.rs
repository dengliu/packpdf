pub mod detect;
pub mod image;
pub mod office;
pub mod pdf_builder;
pub mod svg;
pub mod text;

use crate::bin_paths::GhostscriptLocation;
use crate::converter::detect::{detect_format, InputFormat};
use crate::pdf::ghostscript::gs_convert_ps;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConversionError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Unsupported file format: {0}")]
    UnsupportedFormat(String),

    #[error("Conversion failed: {0}")]
    ConversionFailed(String),
}

pub struct ConvertedPdf {
    pub path: PathBuf,
    pub format: InputFormat,
    pub is_temp: bool,
}

/// Ensures any supported input file is available as a valid PDF file.
/// PDF inputs are passed through directly; all other supported formats are converted into `tmp_dir`.
pub fn ensure_pdf(
    input_path: &Path,
    tmp_dir: &Path,
    index: usize,
    gs: Option<&GhostscriptLocation>,
) -> Result<ConvertedPdf, ConversionError> {
    if !input_path.exists() {
        return Err(ConversionError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("File not found: {}", input_path.display()),
        )));
    }
    if input_path.is_dir() {
        return Err(ConversionError::UnsupportedFormat(format!(
            "'{}' is a directory, not a file",
            input_path.display()
        )));
    }

    let format = detect_format(input_path)?;
    if format == InputFormat::Pdf {
        return Ok(ConvertedPdf {
            path: input_path.to_path_buf(),
            format,
            is_temp: false,
        });
    }

    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("converted");
    let sanitized_stem: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let out_pdf = tmp_dir.join(format!("{index:04}_{sanitized_stem}.pdf"));

    match format {
        InputFormat::Pdf => unreachable!(),
        InputFormat::Jpeg => image::convert_jpeg_to_pdf(input_path, &out_pdf)?,
        InputFormat::Png | InputFormat::RasterImage => {
            image::convert_raster_to_pdf(input_path, &out_pdf)?
        }
        InputFormat::AppleImage => {
            image::convert_apple_image_to_pdf(input_path, &out_pdf, tmp_dir)?
        }
        InputFormat::Svg => svg::convert_svg_to_pdf(input_path, &out_pdf)?,
        InputFormat::Markdown => text::convert_markdown_to_pdf(input_path, &out_pdf)?,
        InputFormat::Csv => text::convert_csv_to_pdf(input_path, &out_pdf)?,
        InputFormat::PlainText => text::convert_plain_text_to_pdf(input_path, &out_pdf)?,
        InputFormat::Docx => office::convert_docx_to_pdf(input_path, &out_pdf, tmp_dir)?,
        InputFormat::Xlsx => office::convert_spreadsheet_to_pdf(input_path, &out_pdf, tmp_dir)?,
        InputFormat::Pptx => office::convert_pptx_to_pdf(input_path, &out_pdf, tmp_dir)?,
        InputFormat::Html => office::convert_html_to_pdf(input_path, &out_pdf, tmp_dir)?,
        InputFormat::RichDoc => office::convert_rich_doc_to_pdf(input_path, &out_pdf, tmp_dir)?,
        InputFormat::PostScript => {
            if let Some(gs_loc) = gs {
                gs_convert_ps(gs_loc, input_path, &out_pdf)
                    .map_err(|e| ConversionError::ConversionFailed(e.to_string()))?;
            } else {
                #[cfg(target_os = "macos")]
                {
                    if office::try_cupsfilter_to_pdf(input_path, &out_pdf).is_none() {
                        return Err(ConversionError::ConversionFailed(format!(
                            "Ghostscript or cupsfilter required to convert PostScript '{}'",
                            input_path.display()
                        )));
                    }
                }
                #[cfg(not(target_os = "macos"))]
                {
                    return Err(ConversionError::ConversionFailed(format!(
                        "Ghostscript is required to convert PostScript '{}'",
                        input_path.display()
                    )));
                }
            }
        }
        InputFormat::Unsupported => {
            let name = input_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown");
            return Err(ConversionError::UnsupportedFormat(format!(
                "Cannot convert binary file '{name}' to PDF (unrecognized format)"
            )));
        }
    }

    Ok(ConvertedPdf {
        path: out_pdf,
        format,
        is_temp: true,
    })
}
