use flate2::write::ZlibEncoder;
use flate2::Compression;
use pdf_writer::{Content, Filter, Name, Pdf, Rect, Ref, Str};
use std::fs;
use std::io::Write;
use std::path::Path;

pub const A4_PORTRAIT_W: f32 = 595.28;
pub const A4_PORTRAIT_H: f32 = 841.89;
pub const A4_LANDSCAPE_W: f32 = 841.89;
pub const A4_LANDSCAPE_H: f32 = 595.28;

// PDF 1.4-1.7 user-space limit is 14400pt (200 inches).
const MAX_PDF_PAGE_DIM: f32 = 14_400.0;

#[derive(Debug, Clone, Copy)]
pub enum ImageColorSpace {
    Rgb,
    Gray,
    Cmyk,
}

#[derive(Debug, Clone, Copy)]
pub enum ImageStreamFilter {
    Dct,
    Flate,
}

pub struct ImagePage {
    pub width: u32,
    pub height: u32,
    pub color_space: ImageColorSpace,
    pub bits_per_component: u8,
    pub filter: ImageStreamFilter,
    pub data: Vec<u8>,
}

pub fn deflate_bytes(data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data)?;
    encoder.finish()
}

pub fn write_image_pages_pdf(output_path: &Path, pages: &[ImagePage]) -> std::io::Result<()> {
    let mut pdf = Pdf::new();
    let catalog_id = Ref::new(1);
    let pages_id = Ref::new(2);
    let mut next_id = 3i32;

    let mut page_ids = Vec::with_capacity(pages.len());

    for page in pages {
        let page_id = Ref::new(next_id);
        next_id += 1;
        let content_id = Ref::new(next_id);
        next_id += 1;
        let image_id = Ref::new(next_id);
        next_id += 1;

        page_ids.push(page_id);

        let mut page_w = page.width.max(1) as f32;
        let mut page_h = page.height.max(1) as f32;
        let max_dim = page_w.max(page_h);
        if max_dim > MAX_PDF_PAGE_DIM {
            let scale = MAX_PDF_PAGE_DIM / max_dim;
            page_w *= scale;
            page_h *= scale;
        }

        {
            let mut p = pdf.page(page_id);
            p.parent(pages_id);
            p.media_box(Rect::new(0.0, 0.0, page_w, page_h));
            p.contents(content_id);
            p.resources().x_objects().pair(Name(b"Im0"), image_id);
        }

        {
            let mut content = Content::new();
            content.save_state();
            content.transform([page_w, 0.0, 0.0, page_h, 0.0, 0.0]);
            content.x_object(Name(b"Im0"));
            content.restore_state();
            let content_bytes = content.finish();
            pdf.stream(content_id, &content_bytes);
        }

        {
            let mut img = pdf.image_xobject(image_id, &page.data);
            img.width(page.width as i32);
            img.height(page.height as i32);
            img.bits_per_component(page.bits_per_component as i32);
            match page.color_space {
                ImageColorSpace::Rgb => {
                    img.color_space().device_rgb();
                }
                ImageColorSpace::Gray => {
                    img.color_space().device_gray();
                }
                ImageColorSpace::Cmyk => {
                    img.color_space().device_cmyk();
                }
            }
            match page.filter {
                ImageStreamFilter::Dct => {
                    img.filter(Filter::DctDecode);
                }
                ImageStreamFilter::Flate => {
                    img.filter(Filter::FlateDecode);
                }
            }
        }
    }

    pdf.catalog(catalog_id).pages(pages_id);
    pdf.pages(pages_id).kids(page_ids.iter().copied()).count(page_ids.len() as i32);

    let bytes = pdf.finish();
    fs::write(output_path, bytes)
}

#[derive(Debug, Clone, Copy)]
enum FontSlot {
    Sans,
    SansBold,
    SansItalic,
    Mono,
}

impl FontSlot {
    fn pdf_name(self) -> Name<'static> {
        match self {
            FontSlot::Sans => Name(b"F1"),
            FontSlot::SansBold => Name(b"F2"),
            FontSlot::SansItalic => Name(b"F3"),
            FontSlot::Mono => Name(b"F4"),
        }
    }

    fn avg_char_width_factor(self) -> f32 {
        match self {
            FontSlot::Sans => 0.52,
            FontSlot::SansBold => 0.55,
            FontSlot::SansItalic => 0.52,
            FontSlot::Mono => 0.60,
        }
    }
}

/// Converts UTF-8 text into WinAnsi (CP1252) bytes with clean punctuation transliteration
/// so PDF Type1 standard fonts render reliably without mojibake.
fn encode_winansi(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\t' => out.extend_from_slice(b"    "),
            '\r' | '\n' => {}
            ' '..='~' => out.push(ch as u8),
            // Common CP1252 characters
            '\u{00A0}' => out.push(0x20),
            '\u{00A1}'..='\u{00FF}' => out.push(ch as u8),
            '\u{20AC}' => out.push(0x80), // €
            '\u{2018}' => out.push(0x91), // ‘
            '\u{2019}' => out.push(0x92), // ’
            '\u{201C}' => out.push(0x93), // “
            '\u{201D}' => out.push(0x94), // ”
            '\u{2022}' => out.push(0x95), // •
            '\u{2013}' => out.push(0x96), // –
            '\u{2014}' => out.push(0x97), // —
            '\u{2122}' => out.push(0x99), // ™
            '\u{2026}' => out.push(0x85), // …
            // Helpful ASCII equivalents
            '→' => out.extend_from_slice(b"->"),
            '←' => out.extend_from_slice(b"<-"),
            '↔' => out.extend_from_slice(b"<->"),
            '≥' => out.extend_from_slice(b">="),
            '≤' => out.extend_from_slice(b"<="),
            '≠' => out.extend_from_slice(b"!="),
            '≈' => out.extend_from_slice(b"~="),
            '✓' | '✔' => out.extend_from_slice(b"[x]"),
            '✕' | '✖' | '✗' => out.extend_from_slice(b"[ ]"),
            _ if ch.is_control() => {}
            _ => out.push(b'?'),
        }
    }
    out
}

fn wrap_text(text: &str, max_width: f32, font_size: f32, font: FontSlot) -> Vec<String> {
    let char_w = (font_size * font.avg_char_width_factor()).max(1.0);
    let max_chars = ((max_width / char_w).floor() as usize).max(8);

    let mut result = Vec::new();
    for raw_line in text.split('\n') {
        let expanded = raw_line.replace('\t', "    ");
        if expanded.is_empty() {
            result.push(String::new());
            continue;
        }

        if matches!(font, FontSlot::Mono) {
            // Character-based wrapping preserves exact indentation for code
            let chars: Vec<char> = expanded.chars().collect();
            let mut start = 0;
            while start < chars.len() {
                let end = (start + max_chars).min(chars.len());
                result.push(chars[start..end].iter().collect());
                start = end;
            }
            continue;
        }

        let mut current = String::new();
        for word in expanded.split_whitespace() {
            let word_len = word.chars().count();
            if current.is_empty() {
                if word_len <= max_chars {
                    current.push_str(word);
                } else {
                    let chars: Vec<char> = word.chars().collect();
                    let mut i = 0;
                    while i < chars.len() {
                        let end = (i + max_chars).min(chars.len());
                        let slice: String = chars[i..end].iter().collect();
                        if end < chars.len() {
                            result.push(slice);
                        } else {
                            current = slice;
                        }
                        i = end;
                    }
                }
            } else if current.chars().count() + 1 + word_len <= max_chars {
                current.push(' ');
                current.push_str(word);
            } else {
                result.push(std::mem::take(&mut current));
                if word_len <= max_chars {
                    current.push_str(word);
                } else {
                    let chars: Vec<char> = word.chars().collect();
                    let mut i = 0;
                    while i < chars.len() {
                        let end = (i + max_chars).min(chars.len());
                        let slice: String = chars[i..end].iter().collect();
                        if end < chars.len() {
                            result.push(slice);
                        } else {
                            current = slice;
                        }
                        i = end;
                    }
                }
            }
        }
        if !current.is_empty() {
            result.push(current);
        }
    }

    if result.is_empty() {
        result.push(String::new());
    }
    result
}

/// Paginated A4 PDF document builder supporting headings, paragraphs, code blocks,
/// bullet lists, horizontal rules, page breaks, and tables.
pub struct DocumentBuilder {
    page_w: f32,
    page_h: f32,
    margin: f32,
    cursor_y: f32,
    pages: Vec<Content>,
    current: Content,
}

impl DocumentBuilder {
    pub fn new(landscape: bool) -> Self {
        let (page_w, page_h) = if landscape {
            (A4_LANDSCAPE_W, A4_LANDSCAPE_H)
        } else {
            (A4_PORTRAIT_W, A4_PORTRAIT_H)
        };
        let margin = 48.0;
        Self {
            page_w,
            page_h,
            margin,
            cursor_y: page_h - margin,
            pages: Vec::new(),
            current: Content::new(),
        }
    }

    fn content_width(&self) -> f32 {
        self.page_w - 2.0 * self.margin
    }

    fn ensure_space(&mut self, needed: f32) {
        if self.cursor_y - needed < self.margin {
            self.page_break();
        }
    }

    pub fn page_break(&mut self) {
        let finished = std::mem::replace(&mut self.current, Content::new());
        self.pages.push(finished);
        self.cursor_y = self.page_h - self.margin;
    }

    pub fn spacer(&mut self, height: f32) {
        self.cursor_y = (self.cursor_y - height).max(self.margin);
    }

    fn draw_text_line(&mut self, x: f32, y: f32, font: FontSlot, size: f32, rgb: (f32, f32, f32), text: &str) {
        let encoded = encode_winansi(text);
        if encoded.is_empty() {
            return;
        }
        self.current.save_state();
        self.current.set_fill_rgb(rgb.0, rgb.1, rgb.2);
        self.current.begin_text();
        self.current.set_font(font.pdf_name(), size);
        self.current.next_line(x, y);
        self.current.show(Str(&encoded));
        self.current.end_text();
        self.current.restore_state();
    }

    pub fn heading(&mut self, level: u8, text: &str) {
        let (size, top_gap, bottom_gap) = match level {
            1 => (20.0, 10.0, 8.0),
            2 => (15.5, 8.0, 6.0),
            _ => (13.0, 6.0, 4.0),
        };
        let line_h = size * 1.32;
        let lines = wrap_text(text, self.content_width(), size, FontSlot::SansBold);
        self.ensure_space(top_gap + line_h * lines.len() as f32 + bottom_gap);
        if self.cursor_y < self.page_h - self.margin - 1.0 {
            self.cursor_y -= top_gap;
        }
        for line in lines {
            self.cursor_y -= line_h;
            let y = self.cursor_y + size * 0.25;
            self.draw_text_line(self.margin, y, FontSlot::SansBold, size, (0.10, 0.13, 0.20), &line);
        }
        self.cursor_y -= bottom_gap;
    }

    pub fn paragraph(&mut self, text: &str) {
        self.styled_paragraph(text, false, false, 10.5, 0.0);
    }

    pub fn italic_paragraph(&mut self, text: &str) {
        self.styled_paragraph(text, false, true, 10.5, 0.0);
    }

    pub fn bold_paragraph(&mut self, text: &str) {
        self.styled_paragraph(text, true, false, 10.5, 0.0);
    }

    fn styled_paragraph(&mut self, text: &str, bold: bool, italic: bool, size: f32, indent: f32) {
        let font = if bold {
            FontSlot::SansBold
        } else if italic {
            FontSlot::SansItalic
        } else {
            FontSlot::Sans
        };
        let line_h = size * 1.45;
        let lines = wrap_text(text, (self.content_width() - indent).max(60.0), size, font);
        for line in lines {
            self.ensure_space(line_h);
            self.cursor_y -= line_h;
            let y = self.cursor_y + size * 0.28;
            self.draw_text_line(
                self.margin + indent,
                y,
                font,
                size,
                (0.16, 0.18, 0.22),
                &line,
            );
        }
        self.cursor_y -= 4.0;
    }

    pub fn bullet_item(&mut self, indent_level: usize, marker: &str, text: &str) {
        let indent = 14.0 + (indent_level as f32 * 14.0);
        let size = 10.5;
        let line_h = size * 1.45;
        let lines = wrap_text(text, (self.content_width() - indent).max(60.0), size, FontSlot::Sans);
        for (idx, line) in lines.iter().enumerate() {
            self.ensure_space(line_h);
            self.cursor_y -= line_h;
            let y = self.cursor_y + size * 0.28;
            if idx == 0 {
                self.draw_text_line(
                    self.margin + indent - 12.0,
                    y,
                    FontSlot::SansBold,
                    size,
                    (0.25, 0.45, 0.78),
                    marker,
                );
            }
            self.draw_text_line(self.margin + indent, y, FontSlot::Sans, size, (0.16, 0.18, 0.22), line);
        }
        self.cursor_y -= 2.0;
    }

    pub fn code_block(&mut self, text: &str) {
        let size = 9.0;
        let line_h = size * 1.38;
        let pad_x = 8.0;
        let pad_y = 6.0;
        let inner_w = (self.content_width() - pad_x * 2.0).max(80.0);
        let lines = wrap_text(text, inner_w, size, FontSlot::Mono);

        // Emit in chunks so long code files paginate cleanly across pages
        let mut idx = 0;
        while idx < lines.len() {
            let avail = (self.cursor_y - self.margin - pad_y * 2.0).max(0.0);
            let max_fit = (avail / line_h).floor() as usize;
            if max_fit == 0 {
                self.page_break();
                continue;
            }
            let take = max_fit.min(lines.len() - idx);
            let box_h = take as f32 * line_h + pad_y * 2.0;
            let box_y = self.cursor_y - box_h;

            self.current.save_state();
            self.current.set_fill_rgb(0.95, 0.96, 0.98);
            self.current.set_stroke_rgb(0.84, 0.87, 0.91);
            self.current.set_line_width(0.6);
            self.current.rect(self.margin, box_y, self.content_width(), box_h);
            self.current.fill_nonzero_and_stroke();
            self.current.restore_state();

            let mut text_y = self.cursor_y - pad_y;
            for line in &lines[idx..idx + take] {
                text_y -= line_h;
                self.draw_text_line(
                    self.margin + pad_x,
                    text_y + size * 0.25,
                    FontSlot::Mono,
                    size,
                    (0.14, 0.16, 0.22),
                    line,
                );
            }

            self.cursor_y = box_y - 6.0;
            idx += take;
            if idx < lines.len() {
                self.page_break();
            }
        }
    }

    pub fn mono_lines(&mut self, text: &str) {
        let size = 9.0;
        let line_h = size * 1.35;
        let lines = wrap_text(text, self.content_width(), size, FontSlot::Mono);
        for line in lines {
            self.ensure_space(line_h);
            self.cursor_y -= line_h;
            let y = self.cursor_y + size * 0.25;
            self.draw_text_line(self.margin, y, FontSlot::Mono, size, (0.14, 0.16, 0.20), &line);
        }
    }

    pub fn horizontal_rule(&mut self) {
        self.ensure_space(14.0);
        let y = self.cursor_y - 6.0;
        self.current.save_state();
        self.current.set_stroke_rgb(0.80, 0.83, 0.88);
        self.current.set_line_width(0.8);
        self.current.move_to(self.margin, y);
        self.current.line_to(self.page_w - self.margin, y);
        self.current.stroke();
        self.current.restore_state();
        self.cursor_y -= 14.0;
    }

    pub fn table(&mut self, headers: &[String], rows: &[Vec<String>]) {
        let num_cols = headers
            .len()
            .max(rows.iter().map(Vec::len).max().unwrap_or(0));
        if num_cols == 0 {
            return;
        }

        let font_size = if num_cols > 8 { 7.5 } else { 8.5 };
        let line_h = font_size * 1.35;
        let pad_x = 4.0;
        let pad_y = 4.0;
        let col_w = self.content_width() / num_cols as f32;
        let inner_col_w = (col_w - pad_x * 2.0).max(20.0);

        let draw_row = |builder: &mut Self, cells: &[String], is_header: bool| {
            let font = if is_header { FontSlot::SansBold } else { FontSlot::Sans };
            let wrapped: Vec<Vec<String>> = (0..num_cols)
                .map(|c| {
                    let val = cells.get(c).map(String::as_str).unwrap_or("");
                    wrap_text(val, inner_col_w, font_size, font)
                })
                .collect();
            let max_lines = wrapped.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let row_h = max_lines as f32 * line_h + pad_y * 2.0;

            if builder.cursor_y - row_h < builder.margin {
                builder.page_break();
            }

            let row_bottom = builder.cursor_y - row_h;

            if is_header {
                builder.current.save_state();
                builder.current.set_fill_rgb(0.92, 0.94, 0.98);
                builder.current.rect(builder.margin, row_bottom, builder.content_width(), row_h);
                builder.current.fill_nonzero();
                builder.current.restore_state();
            }

            builder.current.save_state();
            builder.current.set_stroke_rgb(0.80, 0.83, 0.88);
            builder.current.set_line_width(0.5);
            for c in 0..num_cols {
                let x = builder.margin + c as f32 * col_w;
                builder.current.rect(x, row_bottom, col_w, row_h);
            }
            builder.current.stroke();
            builder.current.restore_state();

            for (c, cell_lines) in wrapped.iter().enumerate() {
                let x = builder.margin + c as f32 * col_w + pad_x;
                let mut text_y = builder.cursor_y - pad_y;
                for line in cell_lines {
                    text_y -= line_h;
                    builder.draw_text_line(
                        x,
                        text_y + font_size * 0.25,
                        font,
                        font_size,
                        if is_header { (0.10, 0.13, 0.20) } else { (0.18, 0.20, 0.25) },
                        line,
                    );
                }
            }

            builder.cursor_y = row_bottom;
        };

        if !headers.is_empty() {
            draw_row(self, headers, true);
        }
        for row in rows {
            draw_row(self, row, false);
        }
        self.cursor_y -= 8.0;
    }

    pub fn write_to_file(mut self, output_path: &Path) -> std::io::Result<()> {
        self.pages.push(self.current);

        let mut pdf = Pdf::new();
        let catalog_id = Ref::new(1);
        let pages_id = Ref::new(2);
        let f1_id = Ref::new(3);
        let f2_id = Ref::new(4);
        let f3_id = Ref::new(5);
        let f4_id = Ref::new(6);

        pdf.type1_font(f1_id).base_font(Name(b"Helvetica")).encoding_predefined(Name(b"WinAnsiEncoding"));
        pdf.type1_font(f2_id).base_font(Name(b"Helvetica-Bold")).encoding_predefined(Name(b"WinAnsiEncoding"));
        pdf.type1_font(f3_id).base_font(Name(b"Helvetica-Oblique")).encoding_predefined(Name(b"WinAnsiEncoding"));
        pdf.type1_font(f4_id).base_font(Name(b"Courier")).encoding_predefined(Name(b"WinAnsiEncoding"));

        let mut next_id = 7i32;
        let mut page_ids = Vec::with_capacity(self.pages.len());

        for content in self.pages {
            let page_id = Ref::new(next_id);
            next_id += 1;
            let content_id = Ref::new(next_id);
            next_id += 1;

            page_ids.push(page_id);

            {
                let mut page = pdf.page(page_id);
                page.parent(pages_id);
                page.media_box(Rect::new(0.0, 0.0, self.page_w, self.page_h));
                page.contents(content_id);
                let mut resources = page.resources();
                let mut fonts = resources.fonts();
                fonts.pair(Name(b"F1"), f1_id);
                fonts.pair(Name(b"F2"), f2_id);
                fonts.pair(Name(b"F3"), f3_id);
                fonts.pair(Name(b"F4"), f4_id);
            }

            let raw_stream = content.finish();
            let compressed = deflate_bytes(&raw_stream)?;
            pdf.stream(content_id, &compressed).filter(Filter::FlateDecode);
        }

        pdf.catalog(catalog_id).pages(pages_id);
        pdf.pages(pages_id)
            .kids(page_ids.iter().copied())
            .count(page_ids.len() as i32);

        fs::write(output_path, pdf.finish())
    }
}
