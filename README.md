# PackPDF

A native desktop application built with **Tauri 2**, **Rust**, and **TypeScript + Vite** for compressing, merging, and converting virtually any input file format to PDF.

PackPDF uses a **hybrid PDF engine**:
- **Pure Rust** for universal input-format conversion (images, SVG, Office docs, Markdown, CSV, code, plain text) and fast lossless PDF merging (`lopdf`).
- **Bundled Ghostscript** for high-ratio PDF compression (`72 / 150 / 300 DPI`) and malformed-PDF repair fallback, with an automatic pure-Rust fallback compressor when Ghostscript is not installed.

## Features

- **Compress PDF** — Three compression presets (`Maximum` 72 DPI, `Balanced` 150 DPI, `Minimum` 300 DPI) accepting one or more files of any supported format.
- **Merge PDF** — Losslessly merge multiple PDFs and mixed input formats with drag-to-reorder and real native OS drag-and-drop.
- **Clipboard Paste (`⌘V` / `Ctrl+V`)** — Paste screenshots, copied photos, or files copied from Finder directly into either Compress or Merge tabs.
- **Universal Input Format Support** — Magic-byte + content sniffing converts PDF, raster images, vector SVG, Apple/camera images, Office documents, HTML/RTF, PostScript, Markdown, CSV/TSV, source code, and arbitrary UTF-8 text files.
- **Configurable Appearance** — Settings modal with **System (default)**, **Light**, and **Dark** themes, live OS appearance tracking, native window chrome sync, and persistent `settings.json` storage.

## Quick Start

```bash
# Install Node.js dependencies
npm install

# Download and bundle Ghostscript for macOS (optional; Rust fallback works without it)
npm run setup

# Run in development mode
npm run dev

# Build production macOS .app / .dmg bundle
npm run build
```

## Testing

```bash
# Run Rust backend end-to-end integration tests (all formats, merge, compress, GS + Rust fallback, settings)
npm run test:rust

# Run Playwright end-to-end UI tests (themes, tabs, drag-reorder, multi-format drag-drop, errors)
npm run test:e2e

# Run the complete end-to-end suite
npm test
```

---

## Architecture

```mermaid
graph TB
    subgraph Tauri 2 App
        subgraph Frontend [Vite + Vanilla TypeScript]
            UI[index.html + src/styles.css]
            MAIN[src/main.ts + src/theme.ts]
            API[src/api.ts<br/>Tauri IPC &amp; Native Drag-Drop]
        end

        subgraph RustBackend [src-tauri/src/]
            CMD[commands.rs + lib.rs<br/>Tauri IPC Commands &amp; Window Theme]
            SET[settings.rs<br/>Theme Persistence]
            CONV[converter/<br/>Magic-Byte Detection &amp; Universal Converters]
            ENG[pdf/engine.rs<br/>Hybrid Merge &amp; Compress Orchestrator]
            MRG[pdf/merger.rs<br/>Pure-Rust lopdf Lossless Merge]
            CMP[pdf/compressor.rs<br/>Pure-Rust Fallback Compressor]
            GSW[pdf/ghostscript.rs + bin_paths.rs<br/>Bundled Ghostscript Wrapper]
        end
    end

    MAIN --> API
    API -->|Tauri invoke &amp; events| CMD
    CMD --> SET
    CMD --> ENG
    ENG --> CONV
    ENG --> MRG
    ENG --> GSW
    ENG --> CMP
```

---

## Supported Input Formats

| Category | Formats | Conversion Engine |
|---|---|---|
| **PDF** | `.pdf` (or PDF magic bytes) | Native passthrough |
| **Raster Images** | `.jpg`, `.jpeg`, `.png` (RGB/RGBA/palette), `.webp`, `.gif`, `.bmp`, `.tiff`/`.tif`, `.ico`, `.tga`, `.pnm`/`.pbm`/`.pgm`/`.ppm`, `.qoi`, `.exr`, `.hdr`, `.avif` | Pure Rust (`image` + `pdf-writer`, zero-reencode JPEG DCT passthrough, white alpha compositing) |
| **Apple / Camera Images** | `.heic`, `.heif`, `.jp2`, `.psd`, `.dng`/RAW | macOS `sips` → Rust PDF |
| **Vector Images** | `.svg` | Pure Rust vector PDF (`usvg` + `svg2pdf`) |
| **Office Documents** | `.docx`, `.xlsx`, `.xls`, `.xlsb`, `.ods`, `.pptx` | Pure Rust (`zip` + `quick-xml`, `calamine`) + optional LibreOffice (`soffice`) |
| **Rich Docs & Web** | `.html`, `.htm`, `.xhtml`, `.rtf`, `.doc`, `.odt`, `.webarchive` | macOS `textutil` / `cupsfilter` + optional LibreOffice + Rust fallback |
| **PostScript** | `.ps`, `.eps` | Ghostscript (`pdfwrite`) |
| **Text, Data & Code** | `.md`, `.csv`, `.tsv`, `.txt`, `.json`, `.yaml`, `.toml`, `.xml`, `.log`, source code, and any extensionless UTF-8 text file | Pure Rust (`pulldown-cmark`, `csv`, paginated A4 `pdf-writer`) |

---

## Compression Quality Levels

| Level | DPI | Ghostscript Preset | Pure-Rust Fallback |
|---|---|---|---|
| **Maximum** | 72 DPI | `-dPDFSETTINGS=/screen` | Max 800px, JPEG Q45 + Flate streams |
| **Balanced** *(default)* | 150 DPI | `-dPDFSETTINGS=/ebook` | Max 1500px, JPEG Q72 + Flate streams |
| **Minimum** | 300 DPI | `-dPDFSETTINGS=/printer` | Max 2400px, JPEG Q86 + Flate streams |

---

## Project Structure

```
packpdf/
├── index.html                  # App shell & Settings modal
├── src/
│   ├── main.ts                 # UI logic, state, drag-reorder, drag-drop
│   ├── api.ts                  # Typed Tauri 2 IPC & plugin bridge
│   ├── theme.ts                # System / Light / Dark theme manager
│   └── styles.css              # Dark & Light CSS custom property themes
├── src-tauri/
│   ├── Cargo.toml              # Rust dependencies
│   ├── tauri.conf.json         # Tauri 2 window, icons & resource config
│   ├── capabilities/           # Tauri 2 ACL permissions
│   ├── icons/                  # App icons generated from icon.png
│   ├── resources/bin/          # Bundled Ghostscript binary (via npm run setup)
│   ├── src/
│   │   ├── lib.rs / main.rs    # Tauri 2 entry & startup theme sync
│   │   ├── commands.rs         # Tauri IPC commands
│   │   ├── settings.rs         # Persistent ThemeMode settings
│   │   ├── bin_paths.rs        # Ghostscript & GS_LIB path discovery
│   │   ├── converter/          # Magic-byte detection & universal converters
│   │   └── pdf/                # Hybrid merger, GS wrapper, Rust compressor
│   └── tests/                  # Rust end-to-end integration tests
├── tests/e2e/                  # Playwright end-to-end UI tests
├── scripts/
│   └── download-deps.js        # macOS Ghostscript Homebrew bottle bundler
└── icon.png                    # Master 1024×1024 app icon
```
