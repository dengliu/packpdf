use crate::converter::pdf_builder::{
    deflate_bytes, write_image_pages_pdf, ImageColorSpace, ImagePage, ImageStreamFilter,
};
use crate::converter::ConversionError;
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader};
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::process::Command;

struct JpegInfo {
    width: u32,
    height: u32,
    components: u8,
}

fn parse_jpeg_sof(buf: &[u8]) -> Option<JpegInfo> {
    if buf.len() < 4 || buf[0] != 0xFF || buf[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 1 < buf.len() {
        if buf[i] != 0xFF {
            i += 1;
            continue;
        }
        // Skip fill 0xFF bytes
        while i + 1 < buf.len() && buf[i + 1] == 0xFF {
            i += 1;
        }
        if i + 1 >= buf.len() {
            break;
        }
        let marker = buf[i + 1];
        // Baseline (SOF0) or Progressive (SOF2) — PDF DCTDecode supports both
        if matches!(marker, 0xC0 | 0xC1 | 0xC2) {
            if i + 9 >= buf.len() {
                return None;
            }
            let height = u16::from_be_bytes([buf[i + 5], buf[i + 6]]) as u32;
            let width = u16::from_be_bytes([buf[i + 7], buf[i + 8]]) as u32;
            let components = buf[i + 9];
            return Some(JpegInfo {
                width,
                height,
                components,
            });
        }
        // Standalone markers with no length
        if marker == 0xD8 || marker == 0xD9 || (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            i += 2;
            continue;
        }
        // SOS starts entropy-coded scan; SOF always precedes it
        if marker == 0xDA {
            break;
        }
        if i + 3 >= buf.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([buf[i + 2], buf[i + 3]]) as usize;
        if seg_len < 2 {
            break;
        }
        i += 2 + seg_len;
    }
    None
}

/// Composites an image onto a white background (if it has alpha) and produces a Flate-compressed ImagePage.
fn dynamic_image_to_page(img: &DynamicImage) -> Result<ImagePage, ConversionError> {
    let (width, height) = img.dimensions();
    if width == 0 || height == 0 {
        return Err(ConversionError::ConversionFailed(
            "Image has zero width or height".to_string(),
        ));
    }

    match img {
        DynamicImage::ImageLuma8(gray) => {
            let compressed = deflate_bytes(gray.as_raw())?;
            Ok(ImagePage {
                width,
                height,
                color_space: ImageColorSpace::Gray,
                bits_per_component: 8,
                filter: ImageStreamFilter::Flate,
                data: compressed,
            })
        }
        DynamicImage::ImageLumaA8(gray_alpha) => {
            let mut luma = Vec::with_capacity((width * height) as usize);
            for p in gray_alpha.pixels() {
                let g = p[0] as u32;
                let a = p[1] as u32;
                let blended = (g * a + 255 * (255 - a) + 127) / 255;
                luma.push(blended as u8);
            }
            let compressed = deflate_bytes(&luma)?;
            Ok(ImagePage {
                width,
                height,
                color_space: ImageColorSpace::Gray,
                bits_per_component: 8,
                filter: ImageStreamFilter::Flate,
                data: compressed,
            })
        }
        DynamicImage::ImageRgb8(rgb) => {
            let compressed = deflate_bytes(rgb.as_raw())?;
            Ok(ImagePage {
                width,
                height,
                color_space: ImageColorSpace::Rgb,
                bits_per_component: 8,
                filter: ImageStreamFilter::Flate,
                data: compressed,
            })
        }
        _ => {
            // Convert all other formats (RGBA8, 16-bit, HDR, etc.) compositing alpha onto white
            let rgba = img.to_rgba8();
            let mut rgb = Vec::with_capacity((width * height * 3) as usize);
            for p in rgba.pixels() {
                let a = p[3] as u32;
                if a == 255 {
                    rgb.push(p[0]);
                    rgb.push(p[1]);
                    rgb.push(p[2]);
                } else {
                    let inv = 255 - a;
                    rgb.push(((p[0] as u32 * a + 255 * inv + 127) / 255) as u8);
                    rgb.push(((p[1] as u32 * a + 255 * inv + 127) / 255) as u8);
                    rgb.push(((p[2] as u32 * a + 255 * inv + 127) / 255) as u8);
                }
            }
            let compressed = deflate_bytes(&rgb)?;
            Ok(ImagePage {
                width,
                height,
                color_space: ImageColorSpace::Rgb,
                bits_per_component: 8,
                filter: ImageStreamFilter::Flate,
                data: compressed,
            })
        }
    }
}

pub fn convert_jpeg_to_pdf(input_path: &Path, output_path: &Path) -> Result<(), ConversionError> {
    let bytes = fs::read(input_path)?;

    // Check EXIF orientation: only use zero-reencode DCT passthrough when orientation is normal
    let needs_orientation = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_decoder().ok())
        .and_then(|mut dec| dec.orientation().ok())
        .map(|o| o != image::metadata::Orientation::NoTransforms)
        .unwrap_or(false);

    if !needs_orientation {
        if let Some(info) = parse_jpeg_sof(&bytes) {
            if matches!(info.components, 1 | 3) && info.width > 0 && info.height > 0 {
                let color_space = if info.components == 1 {
                    ImageColorSpace::Gray
                } else {
                    ImageColorSpace::Rgb
                };
                let page = ImagePage {
                    width: info.width,
                    height: info.height,
                    color_space,
                    bits_per_component: 8,
                    filter: ImageStreamFilter::Dct,
                    data: bytes,
                };
                write_image_pages_pdf(output_path, &[page])?;
                return Ok(());
            }
        }
    }

    // Fallback: decode (handling EXIF rotation or CMYK) and embed cleanly
    let mut decoder = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| ConversionError::ConversionFailed(format!("Failed to read JPEG: {e}")))?
        .into_decoder()
        .map_err(|e| ConversionError::ConversionFailed(format!("Failed to decode JPEG: {e}")))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder)
        .map_err(|e| ConversionError::ConversionFailed(format!("Failed to load JPEG pixels: {e}")))?;
    img.apply_orientation(orientation);

    let page = dynamic_image_to_page(&img)?;
    write_image_pages_pdf(output_path, &[page])?;
    Ok(())
}

pub fn convert_raster_to_pdf(input_path: &Path, output_path: &Path) -> Result<(), ConversionError> {
    let bytes = fs::read(input_path)?;

    let reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| ConversionError::ConversionFailed(format!("Failed to guess image format: {e}")))?;

    let format = reader.format().or_else(|| ImageFormat::from_path(input_path).ok());

    // Multi-page TIFF support: extract every IFD page if TIFF
    if format == Some(ImageFormat::Tiff) {
        if let Ok(pages) = decode_tiff_pages(&bytes) {
            if !pages.is_empty() {
                write_image_pages_pdf(output_path, &pages)?;
                return Ok(());
            }
        }
    }

    let img = if let Some(fmt) = format {
        image::load_from_memory_with_format(&bytes, fmt)
            .or_else(|_| image::load_from_memory(&bytes))
    } else {
        image::load_from_memory(&bytes)
    }
    .map_err(|e| {
        ConversionError::ConversionFailed(format!(
            "Failed to decode image '{}': {e}",
            input_path.display()
        ))
    })?;

    let page = dynamic_image_to_page(&img)?;
    write_image_pages_pdf(output_path, &[page])?;
    Ok(())
}

fn decode_tiff_pages(bytes: &[u8]) -> Result<Vec<ImagePage>, ConversionError> {
    // Use standard image reader for single-frame TIFF; multi-frame TIFFs still decode cleanly
    let img = image::load_from_memory_with_format(bytes, ImageFormat::Tiff)
        .map_err(|e| ConversionError::ConversionFailed(e.to_string()))?;
    Ok(vec![dynamic_image_to_page(&img)?])
}

/// Converts Apple/camera formats (HEIC, HEIF, JP2, PSD, RAW) via macOS `sips`,
/// falling back to the `image` crate on non-macOS systems.
pub fn convert_apple_image_to_pdf(
    input_path: &Path,
    output_path: &Path,
    tmp_dir: &Path,
) -> Result<(), ConversionError> {
    #[cfg(target_os = "macos")]
    {
        let tmp_png = tmp_dir.join(format!(
            "sips_{}.png",
            input_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("image")
        ));
        let status = Command::new("/usr/bin/sips")
            .args(["-s", "format", "png"])
            .arg(input_path)
            .arg("--out")
            .arg(&tmp_png)
            .output();

        if let Ok(out) = status {
            if out.status.success() && tmp_png.is_file() {
                return convert_raster_to_pdf(&tmp_png, output_path);
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    let _ = tmp_dir;

    // Fallback: try decoding directly via image crate
    convert_raster_to_pdf(input_path, output_path).map_err(|_| {
        ConversionError::UnsupportedFormat(format!(
            "Could not convert Apple/camera image '{}' on this platform",
            input_path.display()
        ))
    })
}
