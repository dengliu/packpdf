use crate::converter::pdf_builder::DocumentBuilder;
use crate::converter::ConversionError;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::fs;
use std::path::Path;

fn read_text_with_bom(path: &Path) -> Result<String, ConversionError> {
    let bytes = fs::read(path)?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(&bytes[3..]).into_owned());
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_code_extension(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    matches!(
        ext.as_str(),
        "rs" | "js"
            | "jsx"
            | "ts"
            | "tsx"
            | "py"
            | "go"
            | "java"
            | "kt"
            | "swift"
            | "c"
            | "cc"
            | "cpp"
            | "h"
            | "hpp"
            | "cs"
            | "rb"
            | "php"
            | "sh"
            | "bash"
            | "zsh"
            | "sql"
            | "css"
            | "scss"
            | "less"
            | "json"
            | "jsonl"
            | "yaml"
            | "yml"
            | "toml"
            | "xml"
            | "ini"
            | "cfg"
            | "conf"
            | "env"
            | "dockerfile"
            | "makefile"
    )
}

pub fn convert_plain_text_to_pdf(input_path: &Path, output_path: &Path) -> Result<(), ConversionError> {
    let text = read_text_with_bom(input_path)?;
    let mut doc = DocumentBuilder::new(false);

    if is_code_extension(input_path) {
        if let Some(name) = input_path.file_name().and_then(|n| n.to_str()) {
            doc.heading(3, name);
            doc.horizontal_rule();
        }
        doc.mono_lines(&text);
    } else if text.trim().is_empty() {
        doc.paragraph("(Empty file)");
    } else {
        for para in text.split("\n\n") {
            let trimmed = para.trim_end();
            if trimmed.is_empty() {
                doc.spacer(6.0);
            } else {
                doc.paragraph(trimmed);
            }
        }
    }

    doc.write_to_file(output_path)?;
    Ok(())
}

pub fn convert_csv_to_pdf(input_path: &Path, output_path: &Path) -> Result<(), ConversionError> {
    let text = read_text_with_bom(input_path)?;
    let ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let delimiter = if ext == "tsv" { b'\t' } else { b',' };

    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());

    let mut all_rows: Vec<Vec<String>> = Vec::new();
    for rec in reader.records() {
        let record = rec.map_err(|e| ConversionError::ConversionFailed(format!("CSV parse error: {e}")))?;
        all_rows.push(record.iter().map(|s| s.to_string()).collect());
    }

    let max_cols = all_rows.iter().map(Vec::len).max().unwrap_or(0);
    let landscape = max_cols > 6;
    let mut doc = DocumentBuilder::new(landscape);

    if let Some(name) = input_path.file_name().and_then(|n| n.to_str()) {
        doc.heading(2, name);
    }

    if all_rows.is_empty() {
        doc.paragraph("(Empty CSV)");
    } else {
        let headers = all_rows[0].clone();
        let body = &all_rows[1..];
        doc.table(&headers, body);
    }

    doc.write_to_file(output_path)?;
    Ok(())
}

pub fn convert_markdown_to_pdf(input_path: &Path, output_path: &Path) -> Result<(), ConversionError> {
    let md = read_text_with_bom(input_path)?;
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);

    let parser = Parser::new_ext(&md, options);
    let mut doc = DocumentBuilder::new(false);

    let mut heading_level: Option<u8> = None;
    let mut in_code_block = false;
    let mut in_blockquote = false;
    let mut list_stack: Vec<Option<u64>> = Vec::new();
    let mut in_item = false;
    let mut in_table = false;
    let mut in_table_head = false;
    let mut table_headers: Vec<String> = Vec::new();
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut buf = String::new();

    for event in parser {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                buf.clear();
                heading_level = Some(match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    _ => 3,
                });
            }
            Event::End(TagEnd::Heading(_)) => {
                let text = buf.trim().to_string();
                buf.clear();
                if let Some(lvl) = heading_level.take() {
                    if !text.is_empty() {
                        doc.heading(lvl, &text);
                    }
                }
            }
            Event::Start(Tag::Paragraph) => {
                if !in_item {
                    buf.clear();
                }
            }
            Event::End(TagEnd::Paragraph) => {
                if !in_item {
                    let text = buf.trim().to_string();
                    buf.clear();
                    if !text.is_empty() {
                        if in_blockquote {
                            doc.italic_paragraph(&format!("> {text}"));
                        } else {
                            doc.paragraph(&text);
                        }
                    }
                }
            }
            Event::Start(Tag::CodeBlock(_)) => {
                in_code_block = true;
                buf.clear();
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code_block = false;
                let code = std::mem::take(&mut buf);
                doc.code_block(code.trim_end_matches('\n'));
            }
            Event::Start(Tag::BlockQuote(_)) => {
                in_blockquote = true;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                in_blockquote = false;
            }
            Event::Start(Tag::List(start)) => {
                list_stack.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                list_stack.pop();
                doc.spacer(3.0);
            }
            Event::Start(Tag::Item) => {
                in_item = true;
                buf.clear();
            }
            Event::End(TagEnd::Item) => {
                in_item = false;
                let text = buf.trim().to_string();
                buf.clear();
                let depth = list_stack.len().saturating_sub(1);
                let marker = match list_stack.last_mut() {
                    Some(Some(num)) => {
                        let m = format!("{num}.");
                        *num += 1;
                        m
                    }
                    _ => "•".to_string(),
                };
                if !text.is_empty() {
                    doc.bullet_item(depth, &marker, &text);
                }
            }
            Event::Start(Tag::Table(_)) => {
                in_table = true;
                table_headers.clear();
                table_rows.clear();
            }
            Event::End(TagEnd::Table) => {
                in_table = false;
                doc.table(&table_headers, &table_rows);
            }
            Event::Start(Tag::TableHead) => {
                in_table_head = true;
                current_row.clear();
            }
            Event::End(TagEnd::TableHead) => {
                in_table_head = false;
                table_headers = std::mem::take(&mut current_row);
            }
            Event::Start(Tag::TableRow) => {
                current_row.clear();
            }
            Event::End(TagEnd::TableRow) => {
                if !in_table_head {
                    table_rows.push(std::mem::take(&mut current_row));
                }
            }
            Event::Start(Tag::TableCell) => {
                buf.clear();
            }
            Event::End(TagEnd::TableCell) => {
                current_row.push(buf.trim().to_string());
                buf.clear();
            }
            Event::Rule => {
                doc.horizontal_rule();
            }
            Event::Text(t) => {
                buf.push_str(&t);
            }
            Event::Code(c) => {
                buf.push('`');
                buf.push_str(&c);
                buf.push('`');
            }
            Event::SoftBreak => {
                if in_code_block {
                    buf.push('\n');
                } else {
                    buf.push(' ');
                }
            }
            Event::HardBreak => {
                buf.push('\n');
            }
            Event::TaskListMarker(checked) => {
                buf.push_str(if checked { "[x] " } else { "[ ] " });
            }
            _ => {}
        }
    }

    if !in_table && !buf.trim().is_empty() {
        doc.paragraph(buf.trim());
    }

    doc.write_to_file(output_path)?;
    Ok(())
}
