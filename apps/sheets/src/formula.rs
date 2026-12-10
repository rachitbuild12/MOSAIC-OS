use alloc::string::String;
use alloc::vec::Vec;

pub const MAX_ROWS: usize = 20;
pub const MAX_COLS: usize = 8; // A..H
pub const MAX_FORMULA_LEN: usize = 128;
pub const MAX_EVAL_DEPTH: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetError {
    DivZero,
    BadRef,
    Syntax,
    Cycle,
    Limit,
}

impl SheetError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DivZero => "#DIV/0!",
            Self::BadRef => "#REF!",
            Self::Syntax => "#SYNTAX!",
            Self::Cycle => "#CYCLE!",
            Self::Limit => "#LIMIT!",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Colon,
    Comma,
    LParen,
    RParen,
}

pub fn parse_a1_ref(s: &str) -> Option<(usize, usize)> {
    let bytes = s.as_bytes();
    if bytes.len() < 2 {
        return None;
    }
    let col_ch = bytes[0].to_ascii_uppercase();
    if !(b'A'..=b'Z').contains(&col_ch) {
        return None;
    }
    let col = (col_ch - b'A') as usize;
    let row_str = core::str::from_utf8(&bytes[1..]).ok()?;
    let row_1based: usize = row_str.parse().ok()?;
    if row_1based == 0 || row_1based > MAX_ROWS || col >= MAX_COLS {
        return None;
    }
    Some((row_1based - 1, col))
}

fn tokenize(src: &str) -> Result<Vec<Token>, SheetError> {
    if src.len() > MAX_FORMULA_LEN {
        return Err(SheetError::Limit);
    }
    let mut tokens = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match b {
            b'+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            b'-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            b'*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            b'/' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            b':' => {
                tokens.push(Token::Colon);
                i += 1;
            }
            b',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            b'(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            b'0'..=b'9' | b'.' => {
                let start = i;
                let mut seen_dot = false;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    if bytes[i] == b'.' {
                        if seen_dot {
                            return Err(SheetError::Syntax);
                        }
                        seen_dot = true;
                    }
                    i += 1;
                }
                let num_str = core::str::from_utf8(&bytes[start..i]).map_err(|_| SheetError::Syntax)?;
                let val: f64 = num_str.parse().map_err(|_| SheetError::Syntax)?;
                tokens.push(Token::Number(val));
            }
            b'A'..=b'Z' | b'a'..=b'z' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let ident = core::str::from_utf8(&bytes[start..i])
                    .map_err(|_| SheetError::Syntax)?
                    .to_ascii_uppercase();
                tokens.push(Token::Ident(ident));
            }
            _ => return Err(SheetError::Syntax),
        }
    }
    Ok(tokens)
}

pub trait CellLookup {
    fn eval_cell(&mut self, row: usize, col: usize, depth: usize) -> Result<f64, SheetError>;
}

struct Parser<'a, L: CellLookup> {
    tokens: &'a [Token],
    pos: usize,
    lookup: &'a mut L,
    depth: usize,
}

impl<'a, L: CellLookup> Parser<'a, L> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&Token> {
        let t = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(t)
    }

    fn parse_expr(&mut self) -> Result<f64, SheetError> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    lhs += self.parse_term()?;
                }
                Token::Minus => {
                    self.next();
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_term(&mut self) -> Result<f64, SheetError> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.next();
                    lhs *= self.parse_unary()?;
                }
                Token::Slash => {
                    self.next();
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
                        return Err(SheetError::DivZero);
                    }
                    lhs /= rhs;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<f64, SheetError> {
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                Ok(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<f64, SheetError> {
        let tok = self.next().cloned().ok_or(SheetError::Syntax)?;
        match tok {
            Token::Number(n) => Ok(n),
            Token::LParen => {
                let v = self.parse_expr()?;
                if self.next() != Some(&Token::RParen) {
                    return Err(SheetError::Syntax);
                }
                Ok(v)
            }
            Token::Ident(name) => {
                if self.peek() == Some(&Token::LParen) {
                    self.next();
                    self.parse_func_call(&name)
                } else {
                    let (r, c) = parse_a1_ref(&name).ok_or(SheetError::BadRef)?;
                    self.lookup.eval_cell(r, c, self.depth + 1)
                }
            }
            _ => Err(SheetError::Syntax),
        }
    }

    fn parse_func_call(&mut self, name: &str) -> Result<f64, SheetError> {
        let mut values = Vec::new();
        if self.peek() != Some(&Token::RParen) {
            loop {
                // Check for range `A1:A5`
                if let (Some(Token::Ident(start_ref)), Some(Token::Colon)) =
                    (self.tokens.get(self.pos), self.tokens.get(self.pos + 1))
                {
                    let start_name = start_ref.clone();
                    self.pos += 2;
                    let Some(Token::Ident(end_name)) = self.next().cloned() else {
                        return Err(SheetError::Syntax);
                    };
                    let (r0, c0) = parse_a1_ref(&start_name).ok_or(SheetError::BadRef)?;
                    let (r1, c1) = parse_a1_ref(&end_name).ok_or(SheetError::BadRef)?;
                    for r in r0.min(r1)..=r0.max(r1) {
                        for c in c0.min(c1)..=c0.max(c1) {
                            values.push(self.lookup.eval_cell(r, c, self.depth + 1)?);
                        }
                    }
                } else {
                    values.push(self.parse_expr()?);
                }

                match self.peek() {
                    Some(Token::Comma) => {
                        self.next();
                    }
                    Some(Token::RParen) => break,
                    _ => return Err(SheetError::Syntax),
                }
            }
        }
        if self.next() != Some(&Token::RParen) {
            return Err(SheetError::Syntax);
        }

        match name {
            "SUM" => Ok(values.iter().sum()),
            "COUNT" => Ok(values.len() as f64),
            "AVERAGE" => {
                if values.is_empty() {
                    Err(SheetError::DivZero)
                } else {
                    Ok(values.iter().sum::<f64>() / (values.len() as f64))
                }
            }
            "MIN" => {
                if values.is_empty() {
                    Ok(0.0)
                } else {
                    let mut m = values[0];
                    for &v in &values[1..] {
                        if v < m {
                            m = v;
                        }
                    }
                    Ok(m)
                }
            }
            "MAX" => {
                if values.is_empty() {
                    Ok(0.0)
                } else {
                    let mut m = values[0];
                    for &v in &values[1..] {
                        if v > m {
                            m = v;
                        }
                    }
                    Ok(m)
                }
            }
            _ => Err(SheetError::Syntax),
        }
    }
}

pub fn evaluate_formula<L: CellLookup>(
    formula_body: &str,
    lookup: &mut L,
    depth: usize,
) -> Result<f64, SheetError> {
    if depth > MAX_EVAL_DEPTH {
        return Err(SheetError::Limit);
    }
    let tokens = tokenize(formula_body)?;
    if tokens.is_empty() {
        return Err(SheetError::Syntax);
    }
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        lookup,
        depth,
    };
    let val = parser.parse_expr()?;
    if parser.pos != tokens.len() {
        return Err(SheetError::Syntax);
    }
    Ok(val)
}
