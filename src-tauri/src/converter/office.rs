use crate::converter::pdf_builder::DocumentBuilder;
use crate::converter::ConversionError;
use calamine::{open_workbook_auto, Data, Reader};
use quick_xml::events::Event as XmlEvent;
use quick_xml::Reader as XmlReader;
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use zip::ZipArchive;

/// Optional high-fidelity conversion via LibreOffice if installed on the system.
fn try_libreoffice_convert(
    input_path: &Path,
    output_path: &Path,
    tmp_dir: &Path,
) -> Option<()> {
    let candidates = [
        "soffice",
        "libreoffice",
        "/Applications/LibreOffice.app/Contents/MacOS/soffice",
    ];
    let soffice = candidates.iter().find(|cmd| {
        let p = Path::new(cmd);
        if p.is_absolute() {
            p.is_file()
        } else {
            Command::new(cmd).arg("--version").output().is_ok()
        }
    })?;

    let lo_out = tmp_dir.join("lo_out");
    fs::create_dir_all(&lo_out).ok()?;
    let status = Command::new(soffice)
        .args(["--headless", "--convert-to", "pdf", "--outdir"])
        .arg(&lo_out)
        .arg(input_path)
        .output()
        .ok()?;

    if !status.status.success() {
        return None;
    }

    let stem = input_path.file_stem()?.to_string_lossy();
    let produced = lo_out.join(format!("{stem}.pdf"));
    if produced.is_file() {
        fs::copy(&produced, output_path).ok()?;
        Some(())
    } else {
        None
    }
}

/// Converts DOCX using pure-Rust OOXML parsing (`word/document.xml`) with LibreOffice acceleration if installed.
pub fn convert_docx_to_pdf(
    input_path: &Path,
    output_path: &Path,
    tmp_dir: &Path,
) -> Result<(), ConversionError> {
    if try_libreoffice_convert(input_path, output_path, tmp_dir).is_some() {
        return Ok(());
    }

    let file = File::open(input_path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))
        .map_err(|e| ConversionError::ConversionFailed(format!("Invalid DOCX archive: {e}")))?;

    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .map_err(|e| ConversionError::ConversionFailed(format!("Missing word/document.xml: {e}")))?
        .read_to_string(&mut xml)?;

    let mut doc = DocumentBuilder::new(false);
    let mut reader = XmlReader::from_str(&xml);
    reader.config_mut().trim_text(false);

    let mut in_paragraph = false;
    let mut in_text = false;
    let mut in_table = false;
    let mut in_cell = false;
    let mut heading_level: Option<u8> = None;
    let mut is_list_item = false;
    let mut para_buf = String::new();
    let mut cell_buf = String::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut emitted_any = false;

    loop {
        match reader.read_event() {
            Ok(XmlEvent::Start(e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                match local {
                    "tbl" => {
                        in_table = true;
                        table_rows.clear();
                    }
                    "tr" if in_table => {
                        current_row.clear();
                    }
                    "tc" if in_table => {
                        in_cell = true;
                        cell_buf.clear();
                    }
                    "p" => {
                        in_paragraph = true;
                        heading_level = None;
                        is_list_item = false;
                        para_buf.clear();
                    }
                    "t" if in_paragraph => {
                        in_text = true;
                    }
                    "pStyle" if in_paragraph => {
                        heading_level = extract_docx_heading_level(&e);
                    }
                    "numPr" if in_paragraph => {
                        is_list_item = true;
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Empty(e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                match local {
                    "pStyle" if in_paragraph => {
                        heading_level = extract_docx_heading_level(&e);
                    }
                    "br" if in_paragraph => {
                        if in_cell {
                            cell_buf.push('\n');
                        } else {
                            para_buf.push('\n');
                        }
                    }
                    "tab" if in_paragraph => {
                        if in_cell {
                            cell_buf.push(' ');
                        } else {
                            para_buf.push_str("    ");
                        }
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Text(e)) if in_text => {
                let txt = quick_xml::escape::unescape(e.as_ref())
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| e.as_ref().to_string());
                if in_cell {
                    cell_buf.push_str(&txt);
                } else {
                    para_buf.push_str(&txt);
                }
            }
            Ok(XmlEvent::End(e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                match local {
                    "t" => in_text = false,
                    "p" => {
                        in_paragraph = false;
                        if in_cell {
                            if !cell_buf.is_empty() && !cell_buf.ends_with('\n') {
                                cell_buf.push(' ');
                            }
                        } else {
                            let text = para_buf.trim();
                            if !text.is_empty() {
                                emitted_any = true;
                                if let Some(lvl) = heading_level {
                                    doc.heading(lvl, text);
                                } else if is_list_item {
                                    doc.bullet_item(0, "•", text);
                                } else {
                                    doc.paragraph(text);
                                }
                            }
                        }
                    }
                    "tc" if in_table => {
                        in_cell = false;
                        current_row.push(cell_buf.trim().to_string());
                        cell_buf.clear();
                    }
                    "tr" if in_table => {
                        table_rows.push(std::mem::take(&mut current_row));
                    }
                    "tbl" => {
                        in_table = false;
                        if !table_rows.is_empty() {
                            emitted_any = true;
                            let headers = table_rows[0].clone();
                            let body = &table_rows[1..];
                            doc.table(&headers, body);
                        }
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Eof) => break,
            Err(e) => {
                return Err(ConversionError::ConversionFailed(format!(
                    "Failed parsing DOCX XML: {e}"
                )));
            }
            _ => {}
        }
    }

    if !emitted_any {
        doc.paragraph("(Empty Word document)");
    }

    doc.write_to_file(output_path)?;
    Ok(())
}

fn local_name(full: &str) -> &str {
    match full.find(':') {
        Some(idx) => &full[idx + 1..],
        None => full,
    }
}

fn extract_docx_heading_level(e: &quick_xml::events::BytesStart<'_>) -> Option<u8> {
    for attr in e.attributes().flatten() {
        let key = local_name(attr.key.as_ref());
        if key == "val" {
            let val = attr.value.to_ascii_lowercase();
            if val == "title" || val == "heading1" || val == "heading 1" {
                return Some(1);
            }
            if val == "subtitle" || val == "heading2" || val == "heading 2" {
                return Some(2);
            }
            if val.starts_with("heading") {
                return Some(3);
            }
        }
    }
    None
}

/// Converts Excel/ODS spreadsheets (`.xlsx`, `.xls`, `.xlsb`, `.ods`) into a multi-sheet table PDF.
pub fn convert_spreadsheet_to_pdf(
    input_path: &Path,
    output_path: &Path,
    tmp_dir: &Path,
) -> Result<(), ConversionError> {
    if try_libreoffice_convert(input_path, output_path, tmp_dir).is_some() {
        return Ok(());
    }

    let mut workbook = open_workbook_auto(input_path).map_err(|e| {
        ConversionError::ConversionFailed(format!(
            "Failed to open spreadsheet '{}': {e}",
            input_path.display()
        ))
    })?;

    let sheet_names: Vec<String> = workbook.sheet_names().to_vec();
    let mut parsed_sheets: Vec<(String, Vec<Vec<String>>)> = Vec::new();
    let mut max_cols = 0usize;

    for name in sheet_names {
        if let Ok(range) = workbook.worksheet_range(&name) {
            let mut rows = Vec::new();
            for row in range.rows() {
                let cells: Vec<String> = row
                    .iter()
                    .map(|cell| match cell {
                        Data::Empty => String::new(),
                        Data::String(s) => s.clone(),
                        Data::Int(i) => i.to_string(),
                        Data::Float(f) => {
                            if (f.fract()).abs() < f64::EPSILON {
                                format!("{}", *f as i64)
                            } else {
                                format!("{f:.4}")
                                    .trim_end_matches('0')
                                    .trim_end_matches('.')
                                    .to_string()
                            }
                        }
                        Data::Bool(b) => b.to_string(),
                        other => other.to_string(),
                    })
                    .collect();
                if cells.iter().any(|c| !c.trim().is_empty()) {
                    max_cols = max_cols.max(cells.len());
                    rows.push(cells);
                }
            }
            parsed_sheets.push((name, rows));
        }
    }

    let mut doc = DocumentBuilder::new(max_cols > 6);
    if parsed_sheets.is_empty() {
        doc.paragraph("(Empty spreadsheet)");
    } else {
        for (idx, (sheet_name, rows)) in parsed_sheets.iter().enumerate() {
            if idx > 0 {
                doc.page_break();
            }
            doc.heading(2, sheet_name);
            if rows.is_empty() {
                doc.paragraph("(Empty sheet)");
            } else {
                let headers = rows[0].clone();
                let body = &rows[1..];
                doc.table(&headers, body);
            }
        }
    }

    doc.write_to_file(output_path)?;
    Ok(())
}

/// Converts PowerPoint `.pptx` presentations into one formatted page per slide.
pub fn convert_pptx_to_pdf(
    input_path: &Path,
    output_path: &Path,
    tmp_dir: &Path,
) -> Result<(), ConversionError> {
    if try_libreoffice_convert(input_path, output_path, tmp_dir).is_some() {
        return Ok(());
    }

    let file = File::open(input_path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))
        .map_err(|e| ConversionError::ConversionFailed(format!("Invalid PPTX archive: {e}")))?;

    let mut slide_entries: Vec<(u32, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let Ok(name_cow) = entry.name() else {
                continue;
            };
            let name = name_cow.into_owned();
            if let Some(rest) = name.strip_prefix("ppt/slides/slide") {
                if let Some(num_str) = rest.strip_suffix(".xml") {
                    if let Ok(num) = num_str.parse::<u32>() {
                        slide_entries.push((num, name));
                    }
                }
            }
        }
    }
    slide_entries.sort_by_key(|(n, _)| *n);

    // Landscape presentation layout
    let mut doc = DocumentBuilder::new(true);

    if slide_entries.is_empty() {
        doc.paragraph("(Empty presentation)");
    } else {
        for (idx, (slide_num, entry_name)) in slide_entries.iter().enumerate() {
            if idx > 0 {
                doc.page_break();
            }
            let mut xml = String::new();
            archive
                .by_name(entry_name)
                .map_err(|e| ConversionError::ConversionFailed(e.to_string()))?
                .read_to_string(&mut xml)?;

            let paragraphs = extract_pptx_slide_paragraphs(&xml);
            if let Some((first, rest)) = paragraphs.split_first() {
                doc.heading(1, first);
                doc.horizontal_rule();
                for p in rest {
                    doc.bullet_item(0, "•", p);
                }
            } else {
                doc.heading(2, &format!("Slide {slide_num}"));
            }
        }
    }

    doc.write_to_file(output_path)?;
    Ok(())
}

fn extract_pptx_slide_paragraphs(xml: &str) -> Vec<String> {
    let mut reader = XmlReader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut paragraphs = Vec::new();
    let mut in_p = false;
    let mut in_t = false;
    let mut buf = String::new();

    loop {
        match reader.read_event() {
            Ok(XmlEvent::Start(e)) => match local_name(e.name().as_ref()) {
                "p" => {
                    in_p = true;
                    buf.clear();
                }
                "t" if in_p => in_t = true,
                _ => {}
            },
            Ok(XmlEvent::Text(e)) if in_t => {
                let t = quick_xml::escape::unescape(e.as_ref())
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| e.as_ref().to_string());
                buf.push_str(&t);
            }
            Ok(XmlEvent::End(e)) => match local_name(e.name().as_ref()) {
                "t" => in_t = false,
                "p" => {
                    in_p = false;
                    let text = buf.trim().to_string();
                    if !text.is_empty() {
                        paragraphs.push(text);
                    }
                }
                _ => {}
            },
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
    }
    paragraphs
}

/// Converts HTML to PDF via macOS `cupsfilter` when available, with a pure-Rust HTML text/structure fallback.
pub fn convert_html_to_pdf(
    input_path: &Path,
    output_path: &Path,
    tmp_dir: &Path,
) -> Result<(), ConversionError> {
    if try_libreoffice_convert(input_path, output_path, tmp_dir).is_some() {
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        if try_cupsfilter_to_pdf(input_path, output_path).is_some() {
            return Ok(());
        }
    }

    let html = fs::read_to_string(input_path)?;
    render_html_fallback(&html, output_path)
}

/// Converts RTF, DOC, ODT, WebArchive via LibreOffice, macOS `textutil` + `cupsfilter`, or pure-Rust fallback.
pub fn convert_rich_doc_to_pdf(
    input_path: &Path,
    output_path: &Path,
    tmp_dir: &Path,
) -> Result<(), ConversionError> {
    if try_libreoffice_convert(input_path, output_path, tmp_dir).is_some() {
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        // Convert via macOS textutil to HTML or TXT, then render
        let tmp_html: PathBuf = tmp_dir.join("textutil_out.html");
        let status = Command::new("/usr/bin/textutil")
            .args(["-convert", "html", "-output"])
            .arg(&tmp_html)
            .arg(input_path)
            .output();

        if let Ok(out) = status {
            if out.status.success() && tmp_html.is_file() {
                if try_cupsfilter_to_pdf(&tmp_html, output_path).is_some() {
                    return Ok(());
                }
                if let Ok(html) = fs::read_to_string(&tmp_html) {
                    return render_html_fallback(&html, output_path);
                }
            }
        }

        // Direct cupsfilter attempt
        if try_cupsfilter_to_pdf(input_path, output_path).is_some() {
            return Ok(());
        }
    }

    // Pure-Rust RTF fallback if file starts with {\rtf
    if let Ok(raw) = fs::read_to_string(input_path) {
        if raw.starts_with("{\\rtf") {
            let plain = strip_rtf_basic(&raw);
            let mut doc = DocumentBuilder::new(false);
            for line in plain.lines() {
                let t = line.trim();
                if !t.is_empty() {
                    doc.paragraph(t);
                }
            }
            doc.write_to_file(output_path)?;
            return Ok(());
        }
    }

    Err(ConversionError::ConversionFailed(format!(
        "Failed to convert document '{}'. Install LibreOffice for legacy Office formats.",
        input_path.display()
    )))
}

#[cfg(target_os = "macos")]
pub fn try_cupsfilter_to_pdf(input_path: &Path, output_path: &Path) -> Option<()> {
    let out = Command::new("/usr/sbin/cupsfilter")
        .args(["-m", "application/pdf"])
        .arg(input_path)
        .output()
        .ok()?;

    if out.status.success() && out.stdout.starts_with(b"%PDF-") {
        fs::write(output_path, &out.stdout).ok()?;
        Some(())
    } else {
        None
    }
}

fn render_html_fallback(html: &str, output_path: &Path) -> Result<(), ConversionError> {
    let mut doc = DocumentBuilder::new(false);
    let mut in_tag = false;
    let mut tag_name = String::new();
    let mut in_script_or_style = false;
    let mut text_buf = String::new();
    let mut current_block = "p".to_string();
    let mut emitted_any = false;

    let flush = |doc: &mut DocumentBuilder, block: &str, buf: &mut String, emitted: &mut bool| {
        let decoded = decode_html_entities(buf.trim());
        buf.clear();
        if decoded.is_empty() {
            return;
        }
        *emitted = true;
        match block {
            "h1" => doc.heading(1, &decoded),
            "h2" => doc.heading(2, &decoded),
            "h3" | "h4" => doc.heading(3, &decoded),
            "li" => doc.bullet_item(0, "•", &decoded),
            "pre" => doc.code_block(&decoded),
            _ => doc.paragraph(&decoded),
        }
    };

    for ch in html.chars() {
        if ch == '<' {
            if !in_script_or_style && !text_buf.trim().is_empty() {
                // Keep inline text accumulating until block tag closes/opens
            }
            in_tag = true;
            tag_name.clear();
        } else if ch == '>' && in_tag {
            in_tag = false;
            let raw_tag = tag_name.trim().to_ascii_lowercase();
            let is_closing = raw_tag.starts_with('/');
            let name = raw_tag
                .trim_start_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("");

            match name {
                "script" | "style" | "head" => {
                    in_script_or_style = !is_closing;
                }
                "h1" | "h2" | "h3" | "h4" | "p" | "div" | "li" | "pre" | "tr" => {
                    flush(&mut doc, &current_block, &mut text_buf, &mut emitted_any);
                    if !is_closing {
                        current_block = name.to_string();
                    } else {
                        current_block = "p".to_string();
                    }
                }
                "br" => text_buf.push('\n'),
                "hr" => {
                    flush(&mut doc, &current_block, &mut text_buf, &mut emitted_any);
                    doc.horizontal_rule();
                }
                _ => {}
            }
        } else if in_tag {
            tag_name.push(ch);
        } else if !in_script_or_style {
            text_buf.push(ch);
        }
    }

    flush(&mut doc, &current_block, &mut text_buf, &mut emitted_any);
    if !emitted_any {
        doc.paragraph("(Empty HTML document)");
    }

    doc.write_to_file(output_path)?;
    Ok(())
}

fn decode_html_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

fn strip_rtf_basic(rtf: &str) -> String {
    let mut out = String::new();
    let mut chars = rtf.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' | '}' => {}
            '\\' => {
                if let Some(&next) = chars.peek() {
                    if matches!(next, '\\' | '{' | '}') {
                        out.push(next);
                        chars.next();
                    } else if next == '\n' || next == '\r' {
                        out.push('\n');
                        chars.next();
                    } else {
                        let mut word = String::new();
                        while let Some(&ch) = chars.peek() {
                            if ch.is_ascii_alphabetic() {
                                word.push(ch);
                                chars.next();
                            } else {
                                break;
                            }
                        }
                        // Skip optional numeric parameter
                        if matches!(chars.peek(), Some('-')) {
                            chars.next();
                        }
                        while matches!(chars.peek(), Some(d) if d.is_ascii_digit()) {
                            chars.next();
                        }
                        if matches!(chars.peek(), Some(' ')) {
                            chars.next();
                        }
                        if word == "par" || word == "line" {
                            out.push('\n');
                        } else if word == "tab" {
                            out.push('\t');
                        }
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}
