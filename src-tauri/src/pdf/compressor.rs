use crate::pdf::merger::merge_pdfs_rust;
use crate::pdf::{CompressionQuality, PdfError};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, RgbImage};
use lopdf::{Document, Object, ObjectId};
use std::io::Cursor;
use std::path::{Path, PathBuf};

fn quality_params(quality: CompressionQuality) -> (u32, u8) {
    // (max_pixel_dimension, jpeg_quality)
    match quality {
        CompressionQuality::Screen => (800, 45),
        CompressionQuality::Ebook => (1500, 72),
        CompressionQuality::Printer => (2400, 86),
        CompressionQuality::Prepress => (3200, 92),
    }
}

fn encode_jpeg(img: &DynamicImage, jpeg_quality: u8) -> Option<(Vec<u8>, bool)> {
    let mut out = Cursor::new(Vec::new());
    let is_gray = matches!(img, DynamicImage::ImageLuma8(_));
    let mut encoder = JpegEncoder::new_with_quality(&mut out, jpeg_quality);
    if is_gray {
        let gray = img.to_luma8();
        encoder.encode_image(&gray).ok()?;
    } else {
        let rgb = img.to_rgb8();
        encoder.encode_image(&rgb).ok()?;
    }
    Some((out.into_inner(), is_gray))
}

fn try_decode_image_xobject(stream: &lopdf::Stream) -> Option<DynamicImage> {
    let dict = &stream.dict;
    let subtype = dict.get(b"Subtype").ok()?.as_name().ok()?;
    if subtype != b"Image" {
        return None;
    }

    // Skip image masks or soft-mask-dependent images to preserve transparency fidelity
    if dict.has(b"ImageMask") || dict.has(b"SMask") || dict.has(b"Mask") {
        return None;
    }

    let width = dict.get(b"Width").ok()?.as_i64().ok()? as u32;
    let height = dict.get(b"Height").ok()?.as_i64().ok()? as u32;
    if width == 0 || height == 0 {
        return None;
    }

    let filter = dict
        .get(b"Filter")
        .ok()
        .and_then(|o| o.as_name().ok())
        .map(|n| n.to_vec());

    if filter.as_deref() == Some(b"DCTDecode") {
        return image::load_from_memory(&stream.content).ok();
    }

    // Handle FlateDecode or uncompressed DeviceRGB / DeviceGray 8-bit images
    let bpc = dict.get(b"BitsPerComponent").ok()?.as_i64().ok()?;
    if bpc != 8 {
        return None;
    }
    let cs = dict.get(b"ColorSpace").ok()?.as_name().ok()?;
    if filter.is_some() && filter.as_deref() != Some(b"FlateDecode") {
        return None;
    }

    let raw = if filter.as_deref() == Some(b"FlateDecode") {
        stream.decompressed_content().ok()?
    } else {
        stream.content.clone()
    };

    if cs == b"DeviceRGB" && raw.len() == (width as usize * height as usize * 3) {
        let rgb = RgbImage::from_raw(width, height, raw)?;
        Some(DynamicImage::ImageRgb8(rgb))
    } else if cs == b"DeviceGray" && raw.len() == (width as usize * height as usize) {
        let gray = GrayImage::from_raw(width, height, raw)?;
        Some(DynamicImage::ImageLuma8(gray))
    } else {
        None
    }
}

/// Pure-Rust fallback compressor used when Ghostscript is not installed.
/// Downsamples and JPEG-recompresses embedded image XObjects and compresses PDF streams.
pub fn compress_pdfs_rust(
    pdf_paths: &[PathBuf],
    output_path: &Path,
    quality: CompressionQuality,
    tmp_dir: &Path,
) -> Result<usize, PdfError> {
    let source_pdf = if pdf_paths.len() == 1 {
        pdf_paths[0].clone()
    } else {
        let merged_tmp = tmp_dir.join("rust_compress_merged.pdf");
        merge_pdfs_rust(pdf_paths, &merged_tmp)?;
        merged_tmp
    };

    let mut doc = Document::load(&source_pdf)
        .map_err(|e| PdfError::Pdf(format!("Failed to load PDF for compression: {e}")))?;

    let (max_dim, jpeg_quality) = quality_params(quality);
    let obj_ids: Vec<ObjectId> = doc.objects.keys().copied().collect();

    for obj_id in obj_ids {
        let replacement = {
            let Some(Object::Stream(stream)) = doc.objects.get(&obj_id) else {
                continue;
            };
            let orig_len = stream.content.len();
            let Some(img) = try_decode_image_xobject(stream) else {
                continue;
            };

            let resized = if img.width().max(img.height()) > max_dim {
                img.resize(max_dim, max_dim, FilterType::Lanczos3)
            } else {
                img
            };

            let Some((jpeg_bytes, is_gray)) = encode_jpeg(&resized, jpeg_quality) else {
                continue;
            };

            if jpeg_bytes.len() < orig_len {
                Some((resized.width(), resized.height(), is_gray, jpeg_bytes))
            } else {
                None
            }
        };

        if let Some((w, h, is_gray, jpeg_bytes)) = replacement {
            if let Some(Object::Stream(stream)) = doc.objects.get_mut(&obj_id) {
                stream.dict.set(b"Width", Object::Integer(w as i64));
                stream.dict.set(b"Height", Object::Integer(h as i64));
                stream.dict.set(b"BitsPerComponent", Object::Integer(8));
                stream.dict.set(
                    b"ColorSpace",
                    Object::Name(if is_gray { b"DeviceGray".to_vec() } else { b"DeviceRGB".to_vec() }),
                );
                stream.dict.set(b"Filter", Object::Name(b"DCTDecode".to_vec()));
                stream.dict.remove(b"DecodeParms");
                stream.dict.set(b"Length", Object::Integer(jpeg_bytes.len() as i64));
                stream.content = jpeg_bytes;
            }
        }
    }

    doc.prune_objects();
    doc.compress();
    let page_count = doc.get_pages().len();
    doc.save(output_path)
        .map_err(|e| PdfError::Pdf(format!("Failed to save compressed PDF: {e}")))?;

    Ok(page_count)
}
