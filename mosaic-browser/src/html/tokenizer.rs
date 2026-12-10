//! Bounded HTML tokenizer for MOSAIC Browser Engine.

pub const MAX_HTML_BYTES: usize = 256 * 1024;
pub const MAX_TOKENS: usize = 65_536;
pub const MAX_ATTRS_PER_TAG: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Doctype(String),
    StartTag {
        name: String,
        attrs: Vec<(String, String)>,
        self_closing: bool,
    },
    EndTag {
        name: String,
    },
    Comment(String),
    Text(String),
    Eof,
}

pub struct Tokenizer<'a> {
    bytes: &'a [u8],
    pos: usize,
    pub truncated: bool,
}

impl<'a> Tokenizer<'a> {
    pub fn new(input: &'a str) -> Self {
        let max_len = input.len().min(MAX_HTML_BYTES);
        // Ensure we slice on a valid UTF-8 boundary.
        let mut end = max_len;
        while end > 0 && !input.is_char_boundary(end) {
            end -= 1;
        }
        Self {
            bytes: &input.as_bytes()[..end],
            pos: 0,
            truncated: input.len() > end,
        }
    }

    pub fn tokenize_all(mut self) -> (Vec<Token>, bool) {
        let mut tokens = Vec::new();
        while tokens.len() < MAX_TOKENS {
            let tok = self.next_token();
            let is_eof = tok == Token::Eof;
            tokens.push(tok);
            if is_eof {
                break;
            }
        }
        if tokens.last() != Some(&Token::Eof) {
            self.truncated = true;
            tokens.push(Token::Eof);
        }
        (tokens, self.truncated)
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn starts_with_ignore_ascii_case(&self, pat: &[u8]) -> bool {
        if self.pos + pat.len() > self.bytes.len() {
            return false;
        }
        self.bytes[self.pos..self.pos + pat.len()].eq_ignore_ascii_case(pat)
    }

    fn next_token(&mut self) -> Token {
        if self.pos >= self.bytes.len() {
            return Token::Eof;
        }

        if self.peek() == Some(b'<') {
            if self.starts_with_ignore_ascii_case(b"<!--") {
                return self.read_comment();
            }
            if self.starts_with_ignore_ascii_case(b"<!doctype") {
                return self.read_doctype();
            }
            if self.pos + 1 < self.bytes.len() {
                let next = self.bytes[self.pos + 1];
                if next == b'/' {
                    return self.read_end_tag();
                }
                if next.is_ascii_alphabetic() {
                    return self.read_start_tag();
                }
                if next == b'!' {
                    return self.read_bogus_comment();
                }
            }
            // Stray '<' treated as literal text.
            self.pos += 1;
            return Token::Text("<".to_string());
        }

        self.read_text()
    }

    fn read_text(&mut self) -> Token {
        let start = self.pos;
        if self.peek() == Some(b'<') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len() && self.bytes[self.pos] != b'<' {
            self.pos += 1;
        }
        let raw = String::from_utf8_lossy(&self.bytes[start..self.pos]);
        Token::Text(decode_entities(&raw))
    }

    fn read_comment(&mut self) -> Token {
        self.pos += 4; // skip <!--
        let start = self.pos;
        while self.pos < self.bytes.len() {
            if self.starts_with_ignore_ascii_case(b"-->") {
                let text = String::from_utf8_lossy(&self.bytes[start..self.pos]).to_string();
                self.pos += 3;
                return Token::Comment(text);
            }
            self.pos += 1;
        }
        // Unclosed comment at EOF
        let text = String::from_utf8_lossy(&self.bytes[start..self.pos]).to_string();
        Token::Comment(text)
    }

    fn read_bogus_comment(&mut self) -> Token {
        self.pos += 2;
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos] != b'>' {
            self.pos += 1;
        }
        let text = String::from_utf8_lossy(&self.bytes[start..self.pos]).to_string();
        if self.peek() == Some(b'>') {
            self.pos += 1;
        }
        Token::Comment(text)
    }

    fn read_doctype(&mut self) -> Token {
        self.pos += 9; // skip <!doctype
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos] != b'>' {
            self.pos += 1;
        }
        let text = String::from_utf8_lossy(&self.bytes[start..self.pos])
            .trim()
            .to_string();
        if self.peek() == Some(b'>') {
            self.pos += 1;
        }
        Token::Doctype(text)
    }

    fn read_end_tag(&mut self) -> Token {
        self.pos += 2; // skip </
        let name = self.read_tag_name();
        while self.pos < self.bytes.len() && self.bytes[self.pos] != b'>' {
            self.pos += 1;
        }
        if self.peek() == Some(b'>') {
            self.pos += 1;
        }
        if name.is_empty() {
            Token::Comment(String::new())
        } else {
            Token::EndTag { name }
        }
    }

    fn read_start_tag(&mut self) -> Token {
        self.pos += 1; // skip <
        let name = self.read_tag_name();
        let mut attrs = Vec::new();
        let mut self_closing = false;

        loop {
            self.skip_ws();
            match self.peek() {
                None => break,
                Some(b'>') => {
                    self.pos += 1;
                    break;
                }
                Some(b'/') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(b'>') {
                        self.pos += 1;
                        self_closing = true;
                        break;
                    }
                }
                Some(_) => {
                    let attr_name = self.read_attr_name();
                    if attr_name.is_empty() {
                        // Advance past unexpected byte to avoid infinite loop.
                        self.pos += 1;
                        continue;
                    }
                    self.skip_ws();
                    let attr_val = if self.peek() == Some(b'=') {
                        self.pos += 1;
                        self.skip_ws();
                        self.read_attr_value()
                    } else {
                        String::new()
                    };
                    if attrs.len() < MAX_ATTRS_PER_TAG {
                        attrs.push((attr_name, decode_entities(&attr_val)));
                    }
                }
            }
        }

        Token::StartTag {
            name,
            attrs,
            self_closing,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn read_tag_name(&mut self) -> String {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        String::from_utf8_lossy(&self.bytes[start..self.pos]).to_ascii_lowercase()
    }

    fn read_attr_name(&mut self) -> String {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() || b == b'=' || b == b'>' || b == b'/' {
                break;
            }
            self.pos += 1;
        }
        String::from_utf8_lossy(&self.bytes[start..self.pos]).to_ascii_lowercase()
    }

    fn read_attr_value(&mut self) -> String {
        match self.peek() {
            Some(quote @ (b'"' | b'\'')) => {
                self.pos += 1;
                let start = self.pos;
                while let Some(b) = self.peek() {
                    if b == quote {
                        let s = String::from_utf8_lossy(&self.bytes[start..self.pos]).to_string();
                        self.pos += 1;
                        return s;
                    }
                    self.pos += 1;
                }
                // Unclosed quote at EOF
                String::from_utf8_lossy(&self.bytes[start..self.pos]).to_string()
            }
            _ => {
                let start = self.pos;
                while let Some(b) = self.peek() {
                    if b.is_ascii_whitespace() || b == b'>' {
                        break;
                    }
                    self.pos += 1;
                }
                String::from_utf8_lossy(&self.bytes[start..self.pos]).to_string()
            }
        }
    }
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(semi) = after.find(';').filter(|&idx| idx <= 10) {
            let entity = &after[1..semi];
            let decoded = match entity {
                "amp" => Some("&"),
                "lt" => Some("<"),
                "gt" => Some(">"),
                "quot" => Some("\""),
                "apos" | "#39" => Some("'"),
                "nbsp" => Some(" "),
                "larr" => Some("<-"),
                "rarr" => Some("->"),
                "copy" => Some("(c)"),
                _ => None,
            };
            if let Some(rep) = decoded {
                out.push_str(rep);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[amp + 1..];
    }
    out.push_str(rest);
    out
}
