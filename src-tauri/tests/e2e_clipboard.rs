use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use lopdf::Document;
use packpdf_lib::clipboard::{ClipboardContent, ClipboardStore};
use packpdf_lib::commands::{inspect_clipboard_paths, inspect_files};
use packpdf_lib::converter::detect::InputFormat;
use packpdf_lib::pdf::engine::{compress_files, merge_files, EngineConfig};
use packpdf_lib::pdf::CompressionQuality;
use std::fs;
use std::io::Cursor;
use tempfile::TempDir;

fn encode_test_image(format: ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let img = RgbImage::from_fn(width, height, |x, y| {
        Rgb([
            ((x * 255) / width.max(1)) as u8,
            ((y * 255) / height.max(1)) as u8,
            (((x + y) * 127) / (width + height).max(1)) as u8,
        ])
    });
    let mut buf = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(img)
        .write_to(&mut buf, format)
        .unwrap();
    buf.into_inner()
}

#[test]
fn clipboard_store_materializes_png_jpeg_tiff_rgba_and_cleans_up_on_drop() {
    let temp_dir_path;
    {
        let store = ClipboardStore::new();

        // 1. Raw PNG bytes
        let png_bytes = encode_test_image(ImageFormat::Png, 160, 120);
        let p1 = store
            .materialize(ClipboardContent::RawImage {
                bytes: png_bytes,
                ext: "png",
            })
            .unwrap();
        assert_eq!(p1.len(), 1);
        assert_eq!(p1[0].file_name().unwrap(), "clipboard-image-1.png");

        // 2. Raw JPEG bytes
        let jpg_bytes = encode_test_image(ImageFormat::Jpeg, 160, 120);
        let p2 = store
            .materialize(ClipboardContent::RawImage {
                bytes: jpg_bytes,
                ext: "jpg",
            })
            .unwrap();
        assert_eq!(p2.len(), 1);
        assert_eq!(p2[0].file_name().unwrap(), "clipboard-image-2.jpg");

        // 3. macOS TIFF pasteboard bytes -> re-encoded as compact PNG
        let tiff_bytes = encode_test_image(ImageFormat::Tiff, 160, 120);
        let p3 = store
            .materialize(ClipboardContent::TiffImage(tiff_bytes))
            .unwrap();
        assert_eq!(p3.len(), 1);
        assert_eq!(p3[0].file_name().unwrap(), "clipboard-image-3.png");

        // 4. Cross-platform RGBA pixels -> encoded as PNG
        let rgba = RgbaImage::from_fn(80, 60, |x, y| Rgba([x as u8, y as u8, 200, 180]));
        let p4 = store
            .materialize(ClipboardContent::RgbaImage {
                width: 80,
                height: 60,
                bytes: rgba.into_raw(),
            })
            .unwrap();
        assert_eq!(p4.len(), 1);
        assert_eq!(p4[0].file_name().unwrap(), "clipboard-image-4.png");

        // Verify inspect_clipboard_paths classifies every pasted image cleanly and marks from_clipboard = true
        let all_paths = vec![p1[0].clone(), p2[0].clone(), p3[0].clone(), p4[0].clone()];
        let inspected = inspect_clipboard_paths(all_paths).unwrap();
        assert_eq!(inspected.len(), 4);
        assert_eq!(inspected[0].format, InputFormat::Png);
        assert_eq!(inspected[0].label, "PNG");
        assert_eq!(inspected[1].format, InputFormat::Jpeg);
        assert_eq!(inspected[1].label, "JPG");
        assert_eq!(inspected[2].format, InputFormat::Png);
        assert_eq!(inspected[3].format, InputFormat::Png);
        assert!(inspected.iter().all(|e| e.supported && e.category == "image" && e.from_clipboard));

        // Verify all 4 pasted images merge and compress into valid 4-page PDFs end-to-end
        let out_dir = TempDir::new().unwrap();
        let merged_out = out_dir.path().join("pasted_merged.pdf");
        let compressed_out = out_dir.path().join("pasted_compressed.pdf");
        let inputs = vec![p1[0].clone(), p2[0].clone(), p3[0].clone(), p4[0].clone()];

        let merge_res = merge_files(&inputs, &merged_out, &EngineConfig::default(), &|_| {}).unwrap();
        assert_eq!(merge_res.page_count, 4);
        let merged_doc = Document::load(&merged_out).unwrap();
        assert_eq!(merged_doc.get_pages().len(), 4);

        let compress_res = compress_files(
            &inputs,
            &compressed_out,
            CompressionQuality::Ebook,
            &EngineConfig::default(),
            &|_| {},
        )
        .unwrap();
        assert_eq!(compress_res.page_count, 4);
        let compressed_doc = Document::load(&compressed_out).unwrap();
        assert_eq!(compressed_doc.get_pages().len(), 4);

        temp_dir_path = store.temp_dir_path().unwrap();
        assert!(temp_dir_path.is_dir());
    }

    // Temp directory should be automatically cleaned up when ClipboardStore drops
    assert!(!temp_dir_path.exists());
}

#[test]
fn clipboard_store_passes_through_existing_finder_files_and_handles_empty() {
    let dir = TempDir::new().unwrap();
    let photo = dir.path().join("vacation.jpg");
    fs::write(&photo, encode_test_image(ImageFormat::Jpeg, 64, 64)).unwrap();
    let missing = dir.path().join("deleted.png");

    let store = ClipboardStore::new();

    // Empty clipboard returns empty vec without creating temp dir
    assert!(store.materialize(ClipboardContent::Empty).unwrap().is_empty());
    assert!(store.temp_dir_path().is_none());

    // Finder-copied files filter out missing files & directories and return real file path
    let files = store
        .materialize(ClipboardContent::Files(vec![
            photo.clone(),
            missing,
            dir.path().to_path_buf(),
        ]))
        .unwrap();
    assert_eq!(files, vec![photo]);
    assert!(store.temp_dir_path().is_none());

    // Finder-copied files pasted via clipboard are marked from_clipboard = true (defaulting to ~/Downloads)
    let inspected_clipboard = inspect_clipboard_paths(files.clone()).unwrap();
    assert_eq!(inspected_clipboard.len(), 1);
    assert!(inspected_clipboard[0].from_clipboard);

    // Regular file selection / drag-drop uses inspect_files, which sets from_clipboard = false
    let inspected_regular = inspect_files(vec![files[0].to_string_lossy().into_owned()]).unwrap();
    assert_eq!(inspected_regular.len(), 1);
    assert!(!inspected_regular[0].from_clipboard);
}
