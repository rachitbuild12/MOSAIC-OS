use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mosaic_abi::OsError;

pub const MAX_DOC_BYTES: usize = 32 * 1024;
pub const MAX_PARAGRAPHS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadingStyle {
    Body,
    H1,
    H2,
    H3,
}

impl HeadingStyle {
    pub fn as_tag(self) -> &'static str {
        match self {
            Self::Body => "BODY",
            Self::H1 => "H1",
            Self::H2 => "H2",
            Self::H3 => "H3",
        }
    }

    pub fn from_tag(tag: &str) -> Result<Self, OsError> {
        match tag.trim() {
            "BODY" => Ok(Self::Body),
            "H1" => Ok(Self::H1),
            "H2" => Ok(Self::H2),
            "H3" => Ok(Self::H3),
            _ => Err(OsError::InvalidArgument),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSpan {
    pub start: usize,
    pub end: usize,
    pub style: TextStyle,
}

#[derive(Clone, Debug)]
pub struct Paragraph {
    pub style: HeadingStyle,
    pub text: String,
    pub spans: Vec<TextSpan>,
}

impl Paragraph {
    pub fn new(style: HeadingStyle, text: &str) -> Self {
        Self {
            style,
            text: String::from(text),
            spans: Vec::new(),
        }
    }

    pub fn style_at(&self, byte_idx: usize) -> TextStyle {
        let mut out = TextStyle::default();
        for sp in &self.spans {
            if byte_idx >= sp.start && byte_idx < sp.end {
                out.bold |= sp.style.bold;
                out.italic |= sp.style.italic;
                out.underline |= sp.style.underline;
            }
        }
        out
    }
}

#[derive(Clone, Debug)]
pub struct DocMetadata {
    pub title: String,
    pub author: String,
    pub version: u32,
}

pub struct WriterDocument {
    pub meta: DocMetadata,
    pub paragraphs: Vec<Paragraph>,
    pub file_path: String,
    pub modified: bool,
    pub cursor_para: usize,
    pub cursor_byte: usize,
    pub sel_anchor: Option<(usize, usize)>,
    pub active_style: TextStyle,
    pub scroll_para: usize,
}

impl WriterDocument {
    pub fn new() -> Self {
        Self {
            meta: DocMetadata {
                title: String::from("Untitled"),
                author: String::from("MOSAIC User"),
                version: 1,
            },
            paragraphs: alloc::vec![Paragraph::new(HeadingStyle::Body, "")],
            file_path: String::from("/docs/untitled.mwd"),
            modified: false,
            cursor_para: 0,
            cursor_byte: 0,
            sel_anchor: None,
            active_style: TextStyle::default(),
            scroll_para: 0,
        }
    }

    pub fn current_paragraph(&self) -> &Paragraph {
        &self.paragraphs[self.cursor_para]
    }

    pub fn total_chars(&self) -> usize {
        self.paragraphs.iter().map(|p| p.text.chars().count()).sum()
    }

    pub fn insert_char(&mut self, ch: char) {
        if self.total_chars() >= MAX_DOC_BYTES {
            return;
        }
        let p = &mut self.paragraphs[self.cursor_para];
        let byte_idx = self.cursor_byte.min(p.text.len());
        p.text.insert(byte_idx, ch);
        let len = ch.len_utf8();
        for sp in &mut p.spans {
            if sp.start >= byte_idx {
                sp.start += len;
                sp.end += len;
            } else if sp.end > byte_idx {
                sp.end += len;
            }
        }
        if self.active_style.bold || self.active_style.italic || self.active_style.underline {
            p.spans.push(TextSpan {
                start: byte_idx,
                end: byte_idx + len,
                style: self.active_style,
            });
        }
        self.cursor_byte = byte_idx + len;
        self.sel_anchor = None;
        self.modified = true;
    }

    pub fn split_paragraph(&mut self) {
        if self.paragraphs.len() >= MAX_PARAGRAPHS {
            return;
        }
        let cur = &mut self.paragraphs[self.cursor_para];
        let split_at = self.cursor_byte.min(cur.text.len());
        let tail = String::from(&cur.text[split_at..]);
        cur.text.truncate(split_at);
        cur.spans.retain(|sp| sp.start < split_at);
        for sp in &mut cur.spans {
            if sp.end > split_at {
                sp.end = split_at;
            }
        }
        self.paragraphs
            .insert(self.cursor_para + 1, Paragraph::new(HeadingStyle::Body, &tail));
        self.cursor_para += 1;
        self.cursor_byte = 0;
        self.sel_anchor = None;
        self.modified = true;
    }

    pub fn backspace(&mut self) {
        if self.cursor_byte > 0 {
            let p = &mut self.paragraphs[self.cursor_para];
            let mut prev = self.cursor_byte - 1;
            while prev > 0 && !p.text.is_char_boundary(prev) {
                prev -= 1;
            }
            let removed = self.cursor_byte - prev;
            p.text.replace_range(prev..self.cursor_byte, "");
            for sp in &mut p.spans {
                if sp.start >= self.cursor_byte {
                    sp.start -= removed;
                    sp.end -= removed;
                } else if sp.end > prev {
                    sp.end = sp.end.saturating_sub(removed).max(sp.start);
                }
            }
            p.spans.retain(|sp| sp.end > sp.start);
            self.cursor_byte = prev;
            self.modified = true;
        } else if self.cursor_para > 0 {
            let removed_p = self.paragraphs.remove(self.cursor_para);
            self.cursor_para -= 1;
            let target = &mut self.paragraphs[self.cursor_para];
            let join_at = target.text.len();
            target.text.push_str(&removed_p.text);
            self.cursor_byte = join_at;
            self.modified = true;
        }
        self.sel_anchor = None;
    }

    pub fn move_left(&mut self, select: bool) {
        if select && self.sel_anchor.is_none() {
            self.sel_anchor = Some((self.cursor_para, self.cursor_byte));
        } else if !select {
            self.sel_anchor = None;
        }
        if self.cursor_byte > 0 {
            let p = &self.paragraphs[self.cursor_para];
            let mut prev = self.cursor_byte - 1;
            while prev > 0 && !p.text.is_char_boundary(prev) {
                prev -= 1;
            }
            self.cursor_byte = prev;
        } else if self.cursor_para > 0 {
            self.cursor_para -= 1;
            self.cursor_byte = self.paragraphs[self.cursor_para].text.len();
        }
    }

    pub fn move_right(&mut self, select: bool) {
        if select && self.sel_anchor.is_none() {
            self.sel_anchor = Some((self.cursor_para, self.cursor_byte));
        } else if !select {
            self.sel_anchor = None;
        }
        let len = self.paragraphs[self.cursor_para].text.len();
        if self.cursor_byte < len {
            let p = &self.paragraphs[self.cursor_para];
            let mut next = self.cursor_byte + 1;
            while next < len && !p.text.is_char_boundary(next) {
                next += 1;
            }
            self.cursor_byte = next;
        } else if self.cursor_para + 1 < self.paragraphs.len() {
            self.cursor_para += 1;
            self.cursor_byte = 0;
        }
    }

    pub fn move_up(&mut self) {
        self.sel_anchor = None;
        if self.cursor_para > 0 {
            self.cursor_para -= 1;
            self.cursor_byte = self.cursor_byte.min(self.paragraphs[self.cursor_para].text.len());
        }
    }

    pub fn move_down(&mut self) {
        self.sel_anchor = None;
        if self.cursor_para + 1 < self.paragraphs.len() {
            self.cursor_para += 1;
            self.cursor_byte = self.cursor_byte.min(self.paragraphs[self.cursor_para].text.len());
        }
    }

    pub fn set_heading(&mut self, style: HeadingStyle) {
        self.paragraphs[self.cursor_para].style = style;
        self.modified = true;
    }

    pub fn apply_style_to_current_paragraph(&mut self, style: TextStyle) {
        let p = &mut self.paragraphs[self.cursor_para];
        if !p.text.is_empty() {
            p.spans.push(TextSpan {
                start: 0,
                end: p.text.len(),
                style,
            });
            self.modified = true;
        }
    }

    pub fn find_and_replace(&mut self, find: &str, replace: &str) -> usize {
        if find.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        for p in &mut self.paragraphs {
            if p.text.contains(find) {
                let matches = p.text.matches(find).count();
                count += matches;
                p.text = p.text.replace(find, replace);
                p.spans.clear();
            }
        }
        if count > 0 {
            self.cursor_byte = self.cursor_byte.min(self.paragraphs[self.cursor_para].text.len());
            self.modified = true;
        }
        count
    }

    pub fn to_plain_text(&self) -> String {
        let mut out = String::new();
        for (i, p) in self.paragraphs.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&p.text);
        }
        out
    }

    pub fn from_plain_text(title: &str, text: &str) -> Self {
        let mut doc = Self::new();
        doc.meta.title = String::from(title);
        doc.paragraphs.clear();
        for line in text.lines().take(MAX_PARAGRAPHS) {
            doc.paragraphs.push(Paragraph::new(HeadingStyle::Body, line));
        }
        if doc.paragraphs.is_empty() {
            doc.paragraphs.push(Paragraph::new(HeadingStyle::Body, ""));
        }
        doc
    }

    /// Serializes to native versioned `.mwd` format (MWD1).
    pub fn to_mwd(&self) -> String {
        let mut out = String::from("MWD1\n");
        out.push_str(&format!("TITLE={}\n", escape_field(&self.meta.title)));
        out.push_str(&format!("AUTHOR={}\n", escape_field(&self.meta.author)));
        for p in &self.paragraphs {
            out.push_str(&format!("P|{}|{}\n", p.style.as_tag(), escape_field(&p.text)));
            for sp in &p.spans {
                let flags = format!(
                    "{}{}{}",
                    if sp.style.bold { 'B' } else { '-' },
                    if sp.style.italic { 'I' } else { '-' },
                    if sp.style.underline { 'U' } else { '-' },
                );
                out.push_str(&format!("S|{}|{}|{}\n", sp.start, sp.end, flags));
            }
        }
        out
    }

    /// Safe parser for native `.mwd` v1 format.
    pub fn from_mwd(raw: &str) -> Result<Self, OsError> {
        if raw.len() > MAX_DOC_BYTES * 2 {
            return Err(OsError::InvalidArgument);
        }
        let mut lines = raw.lines();
        let header = lines.next().ok_or(OsError::InvalidArgument)?;
        if header.trim() != "MWD1" {
            return Err(OsError::InvalidArgument);
        }

        let mut doc = Self::new();
        doc.paragraphs.clear();

        for line in lines {
            if line.is_empty() {
                continue;
            }
            if let Some(t) = line.strip_prefix("TITLE=") {
                doc.meta.title = unescape_field(t);
            } else if let Some(a) = line.strip_prefix("AUTHOR=") {
                doc.meta.author = unescape_field(a);
            } else if let Some(rest) = line.strip_prefix("P|") {
                if doc.paragraphs.len() >= MAX_PARAGRAPHS {
                    return Err(OsError::OutOfMemory);
                }
                let (tag, escaped_text) = rest.split_once('|').ok_or(OsError::InvalidArgument)?;
                let style = HeadingStyle::from_tag(tag)?;
                doc.paragraphs
                    .push(Paragraph::new(style, &unescape_field(escaped_text)));
            } else if let Some(rest) = line.strip_prefix("S|") {
                let last_p = doc.paragraphs.last_mut().ok_or(OsError::InvalidArgument)?;
                let mut parts = rest.split('|');
                let s_str = parts.next().ok_or(OsError::InvalidArgument)?;
                let e_str = parts.next().ok_or(OsError::InvalidArgument)?;
                let f_str = parts.next().ok_or(OsError::InvalidArgument)?;
                let start: usize = s_str.parse().map_err(|_| OsError::InvalidArgument)?;
                let end: usize = e_str.parse().map_err(|_| OsError::InvalidArgument)?;
                if start >= end || end > last_p.text.len() {
                    return Err(OsError::InvalidArgument);
                }
                last_p.spans.push(TextSpan {
                    start,
                    end,
                    style: TextStyle {
                        bold: f_str.contains('B'),
                        italic: f_str.contains('I'),
                        underline: f_str.contains('U'),
                    },
                });
            } else {
                return Err(OsError::InvalidArgument);
            }
        }

        if doc.paragraphs.is_empty() {
            doc.paragraphs.push(Paragraph::new(HeadingStyle::Body, ""));
        }
        doc.modified = false;
        Ok(doc)
    }

    pub fn save_to_vfs(&mut self, path: &str) -> Result<(), OsError> {
        let data = self.to_mwd();
        mosaic_storage::with_vfs(|vfs| {
            let _ = vfs.ensure_dir("/docs");
            vfs.write_file(path, data.as_bytes())?;
            vfs.flush()
        })??;
        self.file_path = String::from(path);
        self.modified = false;
        Ok(())
    }

    pub fn open_from_vfs(&mut self, path: &str) -> Result<(), OsError> {
        let bytes = mosaic_storage::with_vfs(|vfs| vfs.read_all(path, MAX_DOC_BYTES * 2))??;
        let text = core::str::from_utf8(&bytes).map_err(|_| OsError::InvalidArgument)?;
        let mut loaded = Self::from_mwd(text)?;
        loaded.file_path = String::from(path);
        *self = loaded;
        Ok(())
    }

    pub fn autosave(&self) -> Result<(), OsError> {
        if !self.modified {
            return Ok(());
        }
        let data = self.to_mwd();
        mosaic_storage::with_vfs(|vfs| {
            let _ = vfs.ensure_dir("/docs");
            vfs.write_file("/docs/autosave.mwd", data.as_bytes())?;
            vfs.flush()
        })?
    }
}

fn escape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '|' => out.push_str("\\p"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('p') => out.push('|'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}
