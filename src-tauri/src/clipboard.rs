use image::{ImageFormat, RgbaImage};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use tempfile::TempDir;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardContent {
    Files(Vec<PathBuf>),
    RawImage {
        bytes: Vec<u8>,
        ext: &'static str,
    },
    TiffImage(Vec<u8>),
    RgbaImage {
        width: u32,
        height: u32,
        bytes: Vec<u8>,
    },
    Empty,
}

/// Manages session-scoped temporary files created from pasted clipboard images.
/// Files remain valid across multiple operations and are cleaned up automatically when the app exits.
pub struct ClipboardStore {
    temp_dir: Mutex<Option<TempDir>>,
    counter: AtomicUsize,
}

impl Default for ClipboardStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardStore {
    pub fn new() -> Self {
        Self {
            temp_dir: Mutex::new(None),
            counter: AtomicUsize::new(0),
        }
    }

    fn ensure_dir(&self) -> Result<PathBuf, String> {
        let mut guard = self
            .temp_dir
            .lock()
            .map_err(|_| "Failed to acquire clipboard temp directory lock".to_string())?;
        if guard.is_none() {
            let dir = tempfile::Builder::new()
                .prefix("packpdf-clipboard-")
                .tempdir()
                .map_err(|e| format!("Failed to create clipboard temp directory: {e}"))?;
            *guard = Some(dir);
        }
        Ok(guard.as_ref().unwrap().path().to_path_buf())
    }

    fn next_filename(&self, ext: &str) -> String {
        let n = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
        format!("clipboard-image-{n}.{ext}")
    }

    /// Persists pasted clipboard content into usable filesystem paths.
    pub fn materialize(&self, content: ClipboardContent) -> Result<Vec<PathBuf>, String> {
        match content {
            ClipboardContent::Empty => Ok(Vec::new()),
            ClipboardContent::Files(paths) => Ok(paths
                .into_iter()
                .filter(|p| p.is_file())
                .collect()),
            ClipboardContent::RawImage { bytes, ext } => {
                if bytes.is_empty() {
                    return Ok(Vec::new());
                }
                let dir = self.ensure_dir()?;
                let path = dir.join(self.next_filename(ext));
                fs::write(&path, &bytes)
                    .map_err(|e| format!("Failed to save clipboard image: {e}"))?;
                Ok(vec![path])
            }
            ClipboardContent::TiffImage(bytes) => {
                if bytes.is_empty() {
                    return Ok(Vec::new());
                }
                let dir = self.ensure_dir()?;
                // Re-encode uncompressed macOS TIFF pasteboard data into compact lossless PNG
                match image::load_from_memory_with_format(&bytes, ImageFormat::Tiff) {
                    Ok(img) => {
                        let path = dir.join(self.next_filename("png"));
                        img.save_with_format(&path, ImageFormat::Png)
                            .map_err(|e| format!("Failed to encode clipboard image as PNG: {e}"))?;
                        Ok(vec![path])
                    }
                    Err(_) => {
                        let path = dir.join(self.next_filename("tiff"));
                        fs::write(&path, &bytes)
                            .map_err(|e| format!("Failed to save clipboard TIFF image: {e}"))?;
                        Ok(vec![path])
                    }
                }
            }
            ClipboardContent::RgbaImage {
                width,
                height,
                bytes,
            } => {
                if width == 0 || height == 0 || bytes.is_empty() {
                    return Ok(Vec::new());
                }
                let rgba = RgbaImage::from_raw(width, height, bytes).ok_or_else(|| {
                    "Clipboard image dimensions did not match pixel buffer length".to_string()
                })?;
                let dir = self.ensure_dir()?;
                let path = dir.join(self.next_filename("png"));
                let mut out = Cursor::new(Vec::new());
                rgba.write_to(&mut out, ImageFormat::Png)
                    .map_err(|e| format!("Failed to encode clipboard image as PNG: {e}"))?;
                fs::write(&path, out.into_inner())
                    .map_err(|e| format!("Failed to write clipboard image: {e}"))?;
                Ok(vec![path])
            }
        }
    }

    pub fn temp_dir_path(&self) -> Option<PathBuf> {
        self.temp_dir
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|d| d.path().to_path_buf()))
    }
}

#[cfg(target_os = "macos")]
fn read_macos_pasteboard_image() -> Option<ClipboardContent> {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG, NSPasteboardTypeTIFF};
    use objc2_foundation::ns_string;

    autoreleasepool(|_| {
        let pasteboard = NSPasteboard::generalPasteboard();

        // Check original encoded formats in priority order to avoid needless re-encoding
        if let Some(data) = unsafe { pasteboard.dataForType(NSPasteboardTypePNG) } {
            let bytes = data.to_vec();
            if !bytes.is_empty() {
                return Some(ClipboardContent::RawImage { bytes, ext: "png" });
            }
        }

        for (uti, ext) in [
            (ns_string!("public.jpeg"), "jpg"),
            (ns_string!("public.heic"), "heic"),
            (ns_string!("org.webmproject.webp"), "webp"),
            (ns_string!("public.webp"), "webp"),
            (ns_string!("com.compuserve.gif"), "gif"),
        ] {
            if let Some(data) = pasteboard.dataForType(uti) {
                let bytes = data.to_vec();
                if !bytes.is_empty() {
                    return Some(ClipboardContent::RawImage { bytes, ext });
                }
            }
        }

        if let Some(data) = unsafe { pasteboard.dataForType(NSPasteboardTypeTIFF) } {
            let bytes = data.to_vec();
            if !bytes.is_empty() {
                return Some(ClipboardContent::TiffImage(bytes));
            }
        }

        None
    })
}

/// Reads pasteable files or images from the OS clipboard.
/// Priority:
/// 1. Copied file paths (e.g., files copied from Finder) so we import the real files instead of thumbnail icons.
/// 2. Original encoded image representations on macOS NSPasteboard (PNG -> JPEG -> HEIC -> WebP -> GIF -> TIFF).
/// 3. Cross-platform RGBA image fallback via `arboard`.
pub fn read_system_clipboard() -> Result<ClipboardContent, String> {
    if let Ok(mut clipboard) = arboard::Clipboard::new() {
        if let Ok(paths) = clipboard.get().file_list() {
            let existing: Vec<PathBuf> = paths.into_iter().filter(|p| Path::new(p).is_file()).collect();
            if !existing.is_empty() {
                return Ok(ClipboardContent::Files(existing));
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(content) = read_macos_pasteboard_image() {
            return Ok(content);
        }
    }

    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| format!("Failed to access system clipboard: {e}"))?;

    match clipboard.get().image() {
        Ok(img) => Ok(ClipboardContent::RgbaImage {
            width: img.width as u32,
            height: img.height as u32,
            bytes: img.bytes.into_owned(),
        }),
        Err(arboard::Error::ContentNotAvailable) => Ok(ClipboardContent::Empty),
        Err(e) => Err(format!("Failed to read image from clipboard: {e}")),
    }
}
