use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use lopdf::Document;
use packpdf_lib::bin_paths::resolve_ghostscript;
use packpdf_lib::converter::detect::{detect_format, InputFormat};
use packpdf_lib::converter::pdf_builder::DocumentBuilder;
use packpdf_lib::converter::{ensure_pdf, ConversionError};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn assert_valid_pdf(path: &Path, expected_min_pages: usize) {
    assert!(path.is_file(), "Expected PDF output at {}", path.display());
    let bytes = fs::read(path).unwrap();
    assert!(
        bytes.starts_with(b"%PDF-"),
        "Output {} does not start with %PDF- header",
        path.display()
    );
    let doc = Document::load(path)
        .unwrap_or_else(|e| panic!("lopdf failed to parse {}: {e}", path.display()));
    let page_count = doc.get_pages().len();
    assert!(
        page_count >= expected_min_pages,
        "Expected at least {expected_min_pages} pages in {}, got {page_count}",
        path.display()
    );
}

fn create_gradient_rgb(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        Rgb([
            ((x * 255) / width.max(1)) as u8,
            ((y * 255) / height.max(1)) as u8,
            (((x + y) * 127) / (width + height).max(1)) as u8,
        ])
    })
}

fn create_transparent_rgba(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let alpha = if (x + y) % 2 == 0 { 128 } else { 255 };
        Rgba([40, 120, 220, alpha])
    })
}

fn create_sample_docx(path: &Path) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default();

    zip.start_file("[Content_Types].xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#,
    )
    .unwrap();

    zip.start_file("word/document.xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
      <w:r><w:t>Quarterly Report</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t>PackPDF converts Word documents natively in Rust.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>
      <w:r><w:t>Bullet item one</w:t></w:r>
    </w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Metric</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Value</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Latency</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>12ms</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
  </w:body>
</w:document>"#,
    )
    .unwrap();
    zip.finish().unwrap();
}

fn create_sample_xlsx(path: &Path) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default();

    zip.start_file("[Content_Types].xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#,
    )
    .unwrap();

    zip.start_file("_rels/.rels", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#,
    )
    .unwrap();

    zip.start_file("xl/_rels/workbook.xml.rels", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#,
    )
    .unwrap();

    zip.start_file("xl/workbook.xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
          xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
    <sheet name="Summary" sheetId="1" r:id="rId1"/>
  </sheets>
</workbook>"#,
    )
    .unwrap();

    zip.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1" t="inlineStr"><is><t>Item</t></is></c>
      <c r="B1" t="inlineStr"><is><t>Count</t></is></c>
    </row>
    <row r="2">
      <c r="A2" t="inlineStr"><is><t>Widgets</t></is></c>
      <c r="B2"><v>42</v></c>
    </row>
  </sheetData>
</worksheet>"#,
    )
    .unwrap();
    zip.finish().unwrap();
}

fn create_sample_pptx(path: &Path) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default();

    zip.start_file("ppt/presentation.xml", opts).unwrap();
    zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#)
        .unwrap();

    zip.start_file("ppt/slides/slide1.xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp><p:txBody>
    <a:p><a:r><a:t>Architecture Deck</a:t></a:r></a:p>
    <a:p><a:r><a:t>Slide one key point</a:t></a:r></a:p>
  </p:txBody></p:sp></p:spTree></p:cSld>
</p:sld>"#,
    )
    .unwrap();

    zip.start_file("ppt/slides/slide2.xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp><p:txBody>
    <a:p><a:r><a:t>Benchmarks</a:t></a:r></a:p>
    <a:p><a:r><a:t>Fast Rust conversion</a:t></a:r></a:p>
  </p:txBody></p:sp></p:spTree></p:cSld>
</p:sld>"#,
    )
    .unwrap();
    zip.finish().unwrap();
}

#[test]
fn converts_all_raster_and_vector_image_formats_to_valid_pdf() {
    let dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();
    let rgb = create_gradient_rgb(120, 80);
    let rgba = create_transparent_rgba(96, 64);

    let fixtures: Vec<(PathBuf, InputFormat)> = vec![
        {
            let p = dir.path().join("photo.jpg");
            DynamicImage::ImageRgb8(rgb.clone())
                .save_with_format(&p, ImageFormat::Jpeg)
                .unwrap();
            (p, InputFormat::Jpeg)
        },
        {
            let p = dir.path().join("opaque.png");
            DynamicImage::ImageRgb8(rgb.clone())
                .save_with_format(&p, ImageFormat::Png)
                .unwrap();
            (p, InputFormat::Png)
        },
        {
            let p = dir.path().join("transparent.png");
            DynamicImage::ImageRgba8(rgba.clone())
                .save_with_format(&p, ImageFormat::Png)
                .unwrap();
            (p, InputFormat::Png)
        },
        {
            let p = dir.path().join("anim.gif");
            DynamicImage::ImageRgba8(rgba.clone())
                .save_with_format(&p, ImageFormat::Gif)
                .unwrap();
            (p, InputFormat::RasterImage)
        },
        {
            let p = dir.path().join("bitmap.bmp");
            DynamicImage::ImageRgb8(rgb.clone())
                .save_with_format(&p, ImageFormat::Bmp)
                .unwrap();
            (p, InputFormat::RasterImage)
        },
        {
            let p = dir.path().join("scan.tiff");
            DynamicImage::ImageRgb8(rgb.clone())
                .save_with_format(&p, ImageFormat::Tiff)
                .unwrap();
            (p, InputFormat::RasterImage)
        },
        {
            let p = dir.path().join("modern.webp");
            DynamicImage::ImageRgba8(rgba.clone())
                .save_with_format(&p, ImageFormat::WebP)
                .unwrap();
            (p, InputFormat::RasterImage)
        },
        {
            let p = dir.path().join("favicon.ico");
            DynamicImage::ImageRgba8(create_transparent_rgba(32, 32))
                .save_with_format(&p, ImageFormat::Ico)
                .unwrap();
            (p, InputFormat::RasterImage)
        },
        {
            let p = dir.path().join("raw.tga");
            DynamicImage::ImageRgb8(rgb.clone())
                .save_with_format(&p, ImageFormat::Tga)
                .unwrap();
            (p, InputFormat::RasterImage)
        },
        {
            let p = dir.path().join("vector.svg");
            fs::write(
                &p,
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="120" viewBox="0 0 200 120">
  <rect x="10" y="10" width="180" height="100" rx="12" fill="#2563eb"/>
  <circle cx="100" cy="60" r="32" fill="#ffffff"/>
</svg>"##,
            )
            .unwrap();
            (p, InputFormat::Svg)
        },
    ];

    for (idx, (path, expected_fmt)) in fixtures.iter().enumerate() {
        let detected = detect_format(path).unwrap();
        assert_eq!(detected, *expected_fmt, "Format detection mismatch for {}", path.display());

        let converted = ensure_pdf(path, out_dir.path(), idx, None).unwrap();
        assert!(converted.is_temp);
        assert_valid_pdf(&converted.path, 1);
    }

    // macOS HEIC conversion via sips
    #[cfg(target_os = "macos")]
    {
        let src_png = dir.path().join("opaque.png");
        let heic_path = dir.path().join("iphone.heic");
        let status = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "heic"])
            .arg(&src_png)
            .arg("--out")
            .arg(&heic_path)
            .output();
        if let Ok(out) = status {
            if out.status.success() && heic_path.is_file() {
                assert_eq!(detect_format(&heic_path).unwrap(), InputFormat::AppleImage);
                let converted = ensure_pdf(&heic_path, out_dir.path(), 99, None).unwrap();
                assert_valid_pdf(&converted.path, 1);
            }
        }
    }
}

#[test]
fn converts_text_markdown_csv_code_html_rtf_and_office_formats_to_valid_pdf() {
    let dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();

    let txt = dir.path().join("notes.txt");
    fs::write(&txt, "PackPDF plain text test.\n\nSecond paragraph with smart quotes — “hello” → world.\n").unwrap();

    let md = dir.path().join("readme.md");
    fs::write(
        &md,
        "# Heading One\n\nIntro paragraph.\n\n## Details\n\n- Item A\n- Item B\n\n```rust\nfn main() { println!(\"hi\"); }\n```\n\n| Col1 | Col2 |\n| --- | --- |\n| Val1 | Val2 |\n",
    )
    .unwrap();

    let csv_file = dir.path().join("metrics.csv");
    fs::write(&csv_file, "Name,Score,Status\nAlice,98,Pass\nBob,91,Pass\n").unwrap();

    let rust_code = dir.path().join("sample.rs");
    fs::write(&rust_code, "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n").unwrap();

    let extensionless = dir.path().join("Makefile");
    fs::write(&extensionless, "build:\n\tcargo build --release\n").unwrap();

    let html = dir.path().join("page.html");
    fs::write(&html, "<!DOCTYPE html><html><body><h1>Invoice</h1><p>Amount due: $100</p></body></html>").unwrap();

    let rtf = dir.path().join("memo.rtf");
    fs::write(&rtf, r#"{\rtf1\ansi{\b Memo}\par Please review the attached report.}"#).unwrap();

    let docx = dir.path().join("report.docx");
    create_sample_docx(&docx);

    let xlsx = dir.path().join("sheet.xlsx");
    create_sample_xlsx(&xlsx);

    let pptx = dir.path().join("deck.pptx");
    create_sample_pptx(&pptx);

    let cases: Vec<(PathBuf, InputFormat, usize)> = vec![
        (txt, InputFormat::PlainText, 1),
        (md, InputFormat::Markdown, 1),
        (csv_file, InputFormat::Csv, 1),
        (rust_code, InputFormat::PlainText, 1),
        (extensionless, InputFormat::PlainText, 1),
        (html, InputFormat::Html, 1),
        (rtf, InputFormat::RichDoc, 1),
        (docx, InputFormat::Docx, 1),
        (xlsx, InputFormat::Xlsx, 1),
        (pptx, InputFormat::Pptx, 2),
    ];

    for (idx, (path, expected_fmt, min_pages)) in cases.iter().enumerate() {
        assert_eq!(
            detect_format(path).unwrap(),
            *expected_fmt,
            "Format mismatch for {}",
            path.display()
        );
        let converted = ensure_pdf(path, out_dir.path(), idx, None).unwrap();
        assert_valid_pdf(&converted.path, *min_pages);
    }
}

#[test]
fn converts_magic_byte_mismatched_files_and_rejects_unknown_binaries() {
    let dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();

    // PNG bytes saved with a .dat extension
    let misnamed_png = dir.path().join("mystery_image.dat");
    DynamicImage::ImageRgb8(create_gradient_rgb(64, 64))
        .save_with_format(&misnamed_png, ImageFormat::Png)
        .unwrap();
    assert_eq!(detect_format(&misnamed_png).unwrap(), InputFormat::Png);
    let converted_png = ensure_pdf(&misnamed_png, out_dir.path(), 0, None).unwrap();
    assert_valid_pdf(&converted_png.path, 1);

    // Real PDF saved with no extension at all
    let misnamed_pdf = dir.path().join("invoice_no_ext");
    let mut builder = DocumentBuilder::new(false);
    builder.heading(1, "Invoice #42");
    builder.write_to_file(&misnamed_pdf).unwrap();
    assert_eq!(detect_format(&misnamed_pdf).unwrap(), InputFormat::Pdf);
    let passthrough = ensure_pdf(&misnamed_pdf, out_dir.path(), 1, None).unwrap();
    assert!(!passthrough.is_temp);
    assert_eq!(passthrough.path, misnamed_pdf);

    // Random non-UTF8 binary file should be detected as Unsupported and return a clear error
    let random_bin = dir.path().join("video.bin");
    fs::write(&random_bin, [0x00, 0xFF, 0xFE, 0x13, 0x89, 0x00, 0xAA, 0xBB, 0x00, 0xCC]).unwrap();
    assert_eq!(detect_format(&random_bin).unwrap(), InputFormat::Unsupported);
    let err = ensure_pdf(&random_bin, out_dir.path(), 2, None).err().unwrap();
    assert!(
        matches!(err, ConversionError::UnsupportedFormat(_)),
        "Expected UnsupportedFormat error, got: {err}"
    );

    // Missing file should return NotFound I/O error
    let missing = dir.path().join("does_not_exist.pdf");
    let err = ensure_pdf(&missing, out_dir.path(), 3, None).err().unwrap();
    assert!(matches!(err, ConversionError::Io(_)));
}

#[test]
fn converts_postscript_when_gs_or_cupsfilter_available() {
    let dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();
    let ps = dir.path().join("sample.ps");
    fs::write(
        &ps,
        "%!PS-Adobe-3.0\n/Helvetica findfont 24 scalefont setfont\n72 720 moveto (Hello PostScript) show\nshowpage\n",
    )
    .unwrap();

    assert_eq!(detect_format(&ps).unwrap(), InputFormat::PostScript);
    let gs = resolve_ghostscript(None);
    if gs.is_some() {
        let converted = ensure_pdf(&ps, out_dir.path(), 0, gs.as_ref()).unwrap();
        assert_valid_pdf(&converted.path, 1);
    }
}
