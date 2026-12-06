use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use zip::ZipArchive;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InputFormat {
    Pdf,
    Jpeg,
    Png,
    RasterImage,
    AppleImage,
    Svg,
    PostScript,
    Docx,
    Xlsx,
    Pptx,
    RichDoc,
    Html,
    Markdown,
    Csv,
    PlainText,
    Unsupported,
}

impl InputFormat {
    pub fn category(self) -> &'static str {
        match self {
            InputFormat::Pdf => "pdf",
            InputFormat::Jpeg
            | InputFormat::Png
            | InputFormat::RasterImage
            | InputFormat::AppleImage
            | InputFormat::Svg => "image",
            InputFormat::Docx
            | InputFormat::RichDoc
            | InputFormat::Html
            | InputFormat::PostScript => "document",
            InputFormat::Xlsx | InputFormat::Csv => "spreadsheet",
            InputFormat::Pptx => "presentation",
            InputFormat::Markdown | InputFormat::PlainText => "text",
            InputFormat::Unsupported => "unknown",
        }
    }

    pub fn display_label(self, ext: &str) -> String {
        let clean_ext = ext.trim_start_matches('.').to_uppercase();
        if !clean_ext.is_empty() && clean_ext.len() <= 5 {
            return clean_ext;
        }
        match self {
            InputFormat::Pdf => "PDF".to_string(),
            InputFormat::Jpeg => "JPG".to_string(),
            InputFormat::Png => "PNG".to_string(),
            InputFormat::RasterImage => "IMG".to_string(),
            InputFormat::AppleImage => "IMG".to_string(),
            InputFormat::Svg => "SVG".to_string(),
            InputFormat::PostScript => "PS".to_string(),
            InputFormat::Docx => "DOCX".to_string(),
            InputFormat::Xlsx => "XLSX".to_string(),
            InputFormat::Pptx => "PPTX".to_string(),
            InputFormat::RichDoc => "DOC".to_string(),
            InputFormat::Html => "HTML".to_string(),
            InputFormat::Markdown => "MD".to_string(),
            InputFormat::Csv => "CSV".to_string(),
            InputFormat::PlainText => "TXT".to_string(),
            InputFormat::Unsupported => "BIN".to_string(),
        }
    }
}

fn inspect_zip_office_format(path: &Path) -> Option<InputFormat> {
    let file = File::open(path).ok()?;
    let mut archive = ZipArchive::new(BufReader::new(file)).ok()?;

    let mut has_word = false;
    let mut has_xl = false;
    let mut has_ppt = false;
    let mut is_ods = false;
    let mut is_odf = false;

    for i in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(i) else {
            continue;
        };
        let Ok(name_cow) = entry.name() else {
            continue;
        };
        let name = name_cow.into_owned();
        if name == "word/document.xml" {
            has_word = true;
            break;
        } else if name == "xl/workbook.xml" {
            has_xl = true;
            break;
        } else if name == "ppt/presentation.xml" {
            has_ppt = true;
            break;
        } else if name == "mimetype" {
            let mut mime = String::new();
            if entry.read_to_string(&mut mime).is_ok() {
                if mime.contains("opendocument.spreadsheet") {
                    is_ods = true;
                } else if mime.contains("opendocument.") {
                    is_odf = true;
                }
            }
        }
    }

    if has_word {
        Some(InputFormat::Docx)
    } else if has_xl || is_ods {
        Some(InputFormat::Xlsx)
    } else if has_ppt {
        Some(InputFormat::Pptx)
    } else if is_odf {
        Some(InputFormat::RichDoc)
    } else {
        None
    }
}

fn is_probably_text(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }

    // UTF-16 BOM check
    if bytes.len() >= 2 && ((bytes[0] == 0xFF && bytes[1] == 0xFE) || (bytes[0] == 0xFE && bytes[1] == 0xFF)) {
        return true;
    }

    // NUL bytes indicate binary content
    if bytes.contains(&0) {
        return false;
    }

    // Strip UTF-8 BOM if present
    let slice = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);

    // Trim up to 3 trailing bytes in case the buffer cut a multi-byte UTF-8 sequence
    let valid_utf8 = match std::str::from_utf8(slice) {
        Ok(s) => Some(s),
        Err(err) => {
            if err.error_len().is_none() {
                std::str::from_utf8(&slice[..err.valid_up_to()]).ok()
            } else {
                None
            }
        }
    };

    let Some(text) = valid_utf8 else {
        return false;
    };

    // Ensure non-whitespace control characters are rare
    let total = text.chars().count();
    if total == 0 {
        return true;
    }
    let bad_controls = text
        .chars()
        .filter(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\x0C'))
        .count();

    (bad_controls * 100) / total < 2
}

fn extension_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Detects the input format using magic bytes first, then ZIP/OOXML structure,
/// then text content sniffing and file extension.
pub fn detect_format(path: &Path) -> std::io::Result<InputFormat> {
    let mut file = File::open(path)?;
    let mut header = vec![0u8; 16 * 1024];
    let n = file.read(&mut header)?;
    header.truncate(n);

    let ext = extension_lower(path);

    // 1. Direct PDF magic signature (sometimes preceded by whitespace/junk up to 1024 bytes)
    if header.windows(5).take(1024).any(|w| w == b"%PDF-") {
        return Ok(InputFormat::Pdf);
    }

    // 2. PostScript / EPS magic bytes
    if header.starts_with(b"%!PS") || header.starts_with(&[0xC5, 0xD0, 0xD3, 0xC6]) {
        return Ok(InputFormat::PostScript);
    }

    // 3. RTF magic bytes
    if header.starts_with(b"{\\rtf") {
        return Ok(InputFormat::RichDoc);
    }

    // 4. Apple webarchive binary plist
    if header.starts_with(b"bplist00") && ext == "webarchive" {
        return Ok(InputFormat::RichDoc);
    }

    // 5. Infer library magic-byte detection
    if let Some(kind) = infer::get(&header) {
        match kind.mime_type() {
            "application/pdf" => return Ok(InputFormat::Pdf),
            "image/jpeg" => return Ok(InputFormat::Jpeg),
            "image/png" => return Ok(InputFormat::Png),
            "image/gif"
            | "image/bmp"
            | "image/tiff"
            | "image/webp"
            | "image/vnd.microsoft.icon"
            | "image/x-icon"
            | "image/avif"
            | "image/qoi"
            | "image/x-exr" => return Ok(InputFormat::RasterImage),
            "image/heif"
            | "image/heif-sequence"
            | "image/heic"
            | "image/jp2"
            | "image/jpx"
            | "image/vnd.adobe.photoshop" => return Ok(InputFormat::AppleImage),
            "application/postscript" => return Ok(InputFormat::PostScript),
            "application/rtf" => return Ok(InputFormat::RichDoc),
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => {
                return Ok(InputFormat::Docx)
            }
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            | "application/vnd.oasis.opendocument.spreadsheet"
            | "application/vnd.ms-excel" => return Ok(InputFormat::Xlsx),
            "application/vnd.openxmlformats-officedocument.presentationml.presentation" => {
                return Ok(InputFormat::Pptx)
            }
            "application/vnd.oasis.opendocument.text"
            | "application/vnd.oasis.opendocument.presentation"
            | "application/msword"
            | "application/vnd.ms-powerpoint" => return Ok(InputFormat::RichDoc),
            "application/zip" => {
                if let Some(office) = inspect_zip_office_format(path) {
                    return Ok(office);
                }
                return Ok(InputFormat::Unsupported);
            }
            _ => {}
        }
    }

    // 5b. Fallback ZIP signature check for OOXML / ODF archives
    if header.starts_with(b"PK\x03\x04") {
        if let Some(office) = inspect_zip_office_format(path) {
            return Ok(office);
        }
        return Ok(InputFormat::Unsupported);
    }

    // 6. OLE2 compound document header (legacy .xls / .doc / .ppt)
    if header.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Ok(match ext.as_str() {
            "xls" | "xlsb" => InputFormat::Xlsx,
            _ => InputFormat::RichDoc,
        });
    }

    // 7. Extension-based binary image formats without unambiguous magic bytes (e.g. TGA, HDR, PNM, RAW)
    match ext.as_str() {
        "tga" | "hdr" | "dds" | "ff" | "pnm" | "pbm" | "pgm" | "ppm" | "qoi" | "exr" | "ico"
        | "avif" | "webp" | "bmp" | "gif" | "tif" | "tiff" => {
            if image::guess_format(&header).is_ok()
                || matches!(ext.as_str(), "tga" | "pnm" | "pbm" | "pgm" | "ppm" | "hdr")
            {
                return Ok(InputFormat::RasterImage);
            }
        }
        "heic" | "heif" | "jp2" | "psd" | "dng" | "cr2" | "nef" | "arw" => {
            return Ok(InputFormat::AppleImage);
        }
        "ps" | "eps" => return Ok(InputFormat::PostScript),
        _ => {}
    }

    // 8. Text / markup / SVG / HTML / Markdown / CSV / arbitrary UTF-8 source & config files
    if is_probably_text(&header) {
        let preview = String::from_utf8_lossy(&header);
        let lower = preview.to_ascii_lowercase();
        let trimmed = lower.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}');

        if ext == "svg" || (trimmed.contains("<svg") && (trimmed.starts_with('<') || trimmed.starts_with("<?xml"))) {
            return Ok(InputFormat::Svg);
        }

        if matches!(ext.as_str(), "html" | "htm" | "xhtml")
            || trimmed.starts_with("<!doctype html")
            || trimmed.starts_with("<html")
        {
            return Ok(InputFormat::Html);
        }

        if matches!(ext.as_str(), "md" | "markdown" | "mdown" | "mkd") {
            return Ok(InputFormat::Markdown);
        }

        if matches!(ext.as_str(), "csv" | "tsv") {
            return Ok(InputFormat::Csv);
        }

        if ext == "rtf" {
            return Ok(InputFormat::RichDoc);
        }

        return Ok(InputFormat::PlainText);
    }

    // 9. Last check: let `image` crate guess from bytes
    if let Ok(img_fmt) = image::guess_format(&header) {
        return Ok(match img_fmt {
            image::ImageFormat::Jpeg => InputFormat::Jpeg,
            image::ImageFormat::Png => InputFormat::Png,
            _ => InputFormat::RasterImage,
        });
    }

    Ok(InputFormat::Unsupported)
}
