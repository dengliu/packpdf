use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use lopdf::Document;
use packpdf_lib::bin_paths::resolve_ghostscript;
use packpdf_lib::converter::pdf_builder::DocumentBuilder;
use packpdf_lib::pdf::engine::{compress_files, merge_files, EngineConfig};
use packpdf_lib::pdf::{CompressionQuality, PdfError, ProgressEvent};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

fn create_text_pdf(path: &Path, pages: usize, prefix: &str) {
    let mut doc = DocumentBuilder::new(false);
    for i in 1..=pages {
        if i > 1 {
            doc.page_break();
        }
        doc.heading(1, &format!("{prefix} Page {i}"));
        doc.paragraph(&format!("Generated test content for {prefix} page {i}."));
    }
    doc.write_to_file(path).unwrap();
}

/// Creates a high-resolution noisy/textured PNG image that compresses meaningfully across 72 / 150 / 300 DPI.
fn create_large_photo_png(path: &Path, width: u32, height: u32) {
    let img = RgbImage::from_fn(width, height, |x, y| {
        let r = ((x * 7 + y * 3 + (x ^ y)) % 256) as u8;
        let g = ((x * 5 + y * 11 + ((x * y) % 97)) % 256) as u8;
        let b = ((x * 13 + y * 2 + ((x + y * 3) % 131)) % 256) as u8;
        Rgb([r, g, b])
    });
    DynamicImage::ImageRgb8(img)
        .save_with_format(path, ImageFormat::Png)
        .unwrap();
}

fn verify_pdf_pages(path: &Path, expected_pages: usize) {
    let doc = Document::load(path)
        .unwrap_or_else(|e| panic!("Failed to load PDF {}: {e}", path.display()));
    assert_eq!(
        doc.get_pages().len(),
        expected_pages,
        "Unexpected page count for {}",
        path.display()
    );
}

#[test]
fn merge_multiple_pdfs_preserves_page_count_and_emits_progress() {
    let dir = TempDir::new().unwrap();
    let pdf1 = dir.path().join("a.pdf");
    let pdf2 = dir.path().join("b.pdf");
    let pdf3 = dir.path().join("c.pdf");
    let output = dir.path().join("merged.pdf");

    create_text_pdf(&pdf1, 2, "DocA");
    create_text_pdf(&pdf2, 1, "DocB");
    create_text_pdf(&pdf3, 3, "DocC");

    let events: Arc<Mutex<Vec<ProgressEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let events_cb = Arc::clone(&events);

    let config = EngineConfig::default();
    let res = merge_files(&[pdf1, pdf2, pdf3], &output, &config, &|ev| {
        events_cb.lock().unwrap().push(ev);
    })
    .unwrap();

    assert_eq!(res.page_count, 6);
    assert_eq!(res.engine_used, "rust");
    assert!(res.output_size > 0);
    verify_pdf_pages(&output, 6);

    let captured = events.lock().unwrap();
    let stages: Vec<&str> = captured.iter().map(|e| e.stage.as_str()).collect();
    assert!(stages.contains(&"converting"));
    assert!(stages.contains(&"merging"));
    assert_eq!(stages.last().copied(), Some("done"));
}

#[test]
fn merge_mixed_input_formats_into_single_pdf() {
    let dir = TempDir::new().unwrap();

    let pdf_file = dir.path().join("01_cover.pdf");
    create_text_pdf(&pdf_file, 2, "Cover");

    let png_file = dir.path().join("02_chart.png");
    create_large_photo_png(&png_file, 320, 240);

    let jpg_file = dir.path().join("03_photo.jpg");
    let rgb = RgbImage::from_fn(240, 180, |x, y| Rgb([(x % 256) as u8, (y % 256) as u8, 128]));
    DynamicImage::ImageRgb8(rgb)
        .save_with_format(&jpg_file, ImageFormat::Jpeg)
        .unwrap();

    let svg_file = dir.path().join("04_diagram.svg");
    fs::write(
        &svg_file,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="100"><rect width="160" height="100" fill="#10b981"/></svg>"##,
    )
    .unwrap();

    let md_file = dir.path().join("05_notes.md");
    fs::write(&md_file, "# Release Notes\n\n- Universal formats\n- Light & Dark themes\n").unwrap();

    let csv_file = dir.path().join("06_data.csv");
    fs::write(&csv_file, "Key,Value\nVersion,2.0.0\nEngine,Hybrid\n").unwrap();

    let txt_file = dir.path().join("07_plain.txt");
    fs::write(&txt_file, "Final appendix page.\n").unwrap();

    let output = dir.path().join("mixed_merged.pdf");
    let inputs = vec![pdf_file, png_file, jpg_file, svg_file, md_file, csv_file, txt_file];

    let res = merge_files(&inputs, &output, &EngineConfig::default(), &|_| {}).unwrap();
    // 2 pages from PDF + 1 page each from PNG, JPG, SVG, MD, CSV, TXT = 8 pages
    assert_eq!(res.page_count, 8);
    verify_pdf_pages(&output, 8);
}

#[test]
fn compress_pure_rust_fallback_reduces_large_image_pdf_across_qualities() {
    let dir = TempDir::new().unwrap();
    let big_png = dir.path().join("large_photo.png");
    create_large_photo_png(&big_png, 2000, 1500);

    let rust_only = EngineConfig {
        resource_dir: None,
        force_rust_engine: true,
    };

    let out_screen = dir.path().join("rust_screen.pdf");
    let out_ebook = dir.path().join("rust_ebook.pdf");
    let out_printer = dir.path().join("rust_printer.pdf");

    let res_screen = compress_files(
        std::slice::from_ref(&big_png),
        &out_screen,
        CompressionQuality::Screen,
        &rust_only,
        &|_| {},
    )
    .unwrap();
    let res_ebook = compress_files(
        std::slice::from_ref(&big_png),
        &out_ebook,
        CompressionQuality::Ebook,
        &rust_only,
        &|_| {},
    )
    .unwrap();
    let res_printer = compress_files(
        std::slice::from_ref(&big_png),
        &out_printer,
        CompressionQuality::Printer,
        &rust_only,
        &|_| {},
    )
    .unwrap();

    assert_eq!(res_screen.engine_used, "rust");
    assert_eq!(res_ebook.engine_used, "rust");
    assert_eq!(res_printer.engine_used, "rust");

    verify_pdf_pages(&out_screen, 1);
    verify_pdf_pages(&out_ebook, 1);
    verify_pdf_pages(&out_printer, 1);

    assert!(
        res_screen.output_size < res_screen.original_size,
        "Expected screen compression ({}) to shrink original ({})",
        res_screen.output_size,
        res_screen.original_size
    );
    assert!(
        res_screen.output_size <= res_ebook.output_size,
        "Expected screen ({}) <= ebook ({})",
        res_screen.output_size,
        res_ebook.output_size
    );
    assert!(
        res_ebook.output_size <= res_printer.output_size,
        "Expected ebook ({}) <= printer ({})",
        res_ebook.output_size,
        res_printer.output_size
    );
}

#[test]
fn compress_with_ghostscript_when_available_achieves_high_compression() {
    let gs = resolve_ghostscript(None);
    if gs.is_none() {
        eprintln!("Skipping Ghostscript-specific compression assertion (gs not installed yet)");
        return;
    }

    let dir = TempDir::new().unwrap();
    let big_png = dir.path().join("large_scan.png");
    create_large_photo_png(&big_png, 1800, 1400);
    let txt_doc = dir.path().join("cover.txt");
    fs::write(&txt_doc, "Cover sheet for scanned document.\n").unwrap();

    let out_screen = dir.path().join("gs_screen.pdf");
    let out_ebook = dir.path().join("gs_ebook.pdf");
    let out_printer = dir.path().join("gs_printer.pdf");

    let config = EngineConfig::default();
    let inputs = vec![txt_doc, big_png];

    let res_screen = compress_files(&inputs, &out_screen, CompressionQuality::Screen, &config, &|_| {}).unwrap();
    let res_ebook = compress_files(&inputs, &out_ebook, CompressionQuality::Ebook, &config, &|_| {}).unwrap();
    let res_printer = compress_files(&inputs, &out_printer, CompressionQuality::Printer, &config, &|_| {}).unwrap();

    assert_eq!(res_screen.engine_used, "ghostscript");
    assert_eq!(res_ebook.engine_used, "ghostscript");
    assert_eq!(res_printer.engine_used, "ghostscript");

    verify_pdf_pages(&out_screen, 2);
    verify_pdf_pages(&out_ebook, 2);
    verify_pdf_pages(&out_printer, 2);

    assert!(res_screen.output_size < res_screen.original_size);
    assert!(res_screen.output_size <= res_ebook.output_size);
    assert!(res_ebook.output_size <= res_printer.output_size);
}

#[test]
fn engine_rejects_empty_missing_and_corrupt_inputs_cleanly() {
    let dir = TempDir::new().unwrap();
    let output = dir.path().join("out.pdf");
    let config = EngineConfig::default();

    // Empty list
    let err = merge_files(&[], &output, &config, &|_| {}).unwrap_err();
    assert!(matches!(err, PdfError::InvalidInput(_)));

    let err = compress_files(&[], &output, CompressionQuality::Ebook, &config, &|_| {}).unwrap_err();
    assert!(matches!(err, PdfError::InvalidInput(_)));

    // Missing file
    let missing = PathBuf::from(dir.path().join("nope.pdf"));
    assert!(merge_files(&[missing.clone()], &output, &config, &|_| {}).is_err());
    assert!(compress_files(&[missing], &output, CompressionQuality::Ebook, &config, &|_| {}).is_err());

    // Unsupported binary file
    let bin = dir.path().join("opaque.bin");
    fs::write(&bin, [0x00, 0x01, 0xFF, 0xFE, 0x00, 0xAA, 0xBB, 0xCC]).unwrap();
    assert!(merge_files(std::slice::from_ref(&bin), &output, &config, &|_| {}).is_err());
    assert!(compress_files(&[bin], &output, CompressionQuality::Ebook, &config, &|_| {}).is_err());
}
