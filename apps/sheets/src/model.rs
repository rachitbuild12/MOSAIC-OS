use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mosaic_abi::OsError;

use crate::formula::{self, CellLookup, SheetError, MAX_COLS, MAX_EVAL_DEPTH, MAX_ROWS};

#[derive(Clone, Debug, PartialEq)]
pub enum CellValue {
    Empty,
    Number(f64),
    Text(String),
    Error(SheetError),
}

impl CellValue {
    pub fn display(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Number(n) => {
                let rounded = (*n as i64) as f64;
                if (*n - rounded).abs() < 1e-9 {
                    format!("{}", *n as i64)
                } else {
                    format!("{:.2}", n)
                }
            }
            Self::Text(s) => s.clone(),
            Self::Error(e) => String::from(e.as_str()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Cell {
    pub raw: String,
    pub value: CellValue,
}

impl Cell {
    pub const fn empty() -> Self {
        Self {
            raw: String::new(),
            value: CellValue::Empty,
        }
    }
}

pub struct SheetDocument {
    pub cells: Vec<Vec<Cell>>,
    pub file_path: String,
    pub modified: bool,
    pub selected_row: usize,
    pub selected_col: usize,
}

impl SheetDocument {
    pub fn new() -> Self {
        let mut cells = Vec::with_capacity(MAX_ROWS);
        for _ in 0..MAX_ROWS {
            let mut row = Vec::with_capacity(MAX_COLS);
            for _ in 0..MAX_COLS {
                row.push(Cell::empty());
            }
            cells.push(row);
        }
        Self {
            cells,
            file_path: String::from("/sheets/untitled.mss"),
            modified: false,
            selected_row: 0,
            selected_col: 0,
        }
    }

    pub fn set_cell_raw(&mut self, row: usize, col: usize, raw: &str) -> Result<(), OsError> {
        if row >= MAX_ROWS || col >= MAX_COLS {
            return Err(OsError::InvalidArgument);
        }
        self.cells[row][col].raw = String::from(raw);
        self.modified = true;
        self.recalculate();
        Ok(())
    }

    pub fn get_cell(&self, row: usize, col: usize) -> Option<&Cell> {
        self.cells.get(row).and_then(|r| r.get(col))
    }

    pub fn recalculate(&mut self) {
        for r in 0..MAX_ROWS {
            for c in 0..MAX_COLS {
                let mut visiting = [[false; MAX_COLS]; MAX_ROWS];
                let val = self.eval_cell_internal(r, c, 0, &mut visiting);
                self.cells[r][c].value = val;
            }
        }
    }

    fn eval_cell_internal(
        &self,
        row: usize,
        col: usize,
        depth: usize,
        visiting: &mut [[bool; MAX_COLS]; MAX_ROWS],
    ) -> CellValue {
        if depth > MAX_EVAL_DEPTH {
            return CellValue::Error(SheetError::Limit);
        }
        let raw = self.cells[row][col].raw.trim();
        if raw.is_empty() {
            return CellValue::Empty;
        }
        if let Some(expr) = raw.strip_prefix('=') {
            if visiting[row][col] {
                return CellValue::Error(SheetError::Cycle);
            }
            visiting[row][col] = true;
            let mut ctx = SheetLookup {
                doc: self,
                visiting,
            };
            let res = formula::evaluate_formula(expr, &mut ctx, depth);
            visiting[row][col] = false;
            match res {
                Ok(n) => CellValue::Number(n),
                Err(e) => CellValue::Error(e),
            }
        } else if let Ok(n) = raw.parse::<f64>() {
            CellValue::Number(n)
        } else {
            CellValue::Text(String::from(raw))
        }
    }

    pub fn to_csv(&self) -> String {
        let mut out = String::new();
        for r in 0..MAX_ROWS {
            let mut line = String::new();
            let mut has_data = false;
            for c in 0..MAX_COLS {
                if c > 0 {
                    line.push(',');
                }
                let disp = self.cells[r][c].value.display();
                if !disp.is_empty() {
                    has_data = true;
                    line.push_str(&disp);
                }
            }
            if has_data {
                out.push_str(&line);
                out.push('\n');
            }
        }
        out
    }

    pub fn from_csv(csv: &str) -> Self {
        let mut doc = Self::new();
        for (r, line) in csv.lines().take(MAX_ROWS).enumerate() {
            for (c, val) in line.split(',').take(MAX_COLS).enumerate() {
                doc.cells[r][c].raw = String::from(val.trim());
            }
        }
        doc.recalculate();
        doc
    }

    /// Serializes to native versioned `.mss` format (MSS1).
    pub fn to_mss(&self) -> String {
        let mut out = format!("MSS1\nROWS={}\nCOLS={}\n", MAX_ROWS, MAX_COLS);
        for r in 0..MAX_ROWS {
            for c in 0..MAX_COLS {
                let raw = &self.cells[r][c].raw;
                if !raw.is_empty() {
                    out.push_str(&format!("C|{}|{}|{}\n", r, c, raw));
                }
            }
        }
        out
    }

    /// Safe parser for native `.mss` v1 format.
    pub fn from_mss(raw: &str) -> Result<Self, OsError> {
        if raw.len() > 32 * 1024 {
            return Err(OsError::InvalidArgument);
        }
        let mut lines = raw.lines();
        if lines.next().map(str::trim) != Some("MSS1") {
            return Err(OsError::InvalidArgument);
        }
        let mut doc = Self::new();
        for line in lines {
            if line.is_empty() || line.starts_with("ROWS=") || line.starts_with("COLS=") {
                continue;
            }
            let Some(rest) = line.strip_prefix("C|") else {
                return Err(OsError::InvalidArgument);
            };
            let mut parts = rest.splitn(3, '|');
            let r: usize = parts
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or(OsError::InvalidArgument)?;
            let c: usize = parts
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or(OsError::InvalidArgument)?;
            let val = parts.next().ok_or(OsError::InvalidArgument)?;
            if r >= MAX_ROWS || c >= MAX_COLS {
                return Err(OsError::InvalidArgument);
            }
            doc.cells[r][c].raw = String::from(val);
        }
        doc.recalculate();
        doc.modified = false;
        Ok(doc)
    }

    pub fn save_to_vfs(&mut self, path: &str) -> Result<(), OsError> {
        let data = self.to_mss();
        mosaic_storage::with_vfs(|vfs| {
            let _ = vfs.ensure_dir("/sheets");
            vfs.write_file(path, data.as_bytes())?;
            vfs.flush()
        })??;
        self.file_path = String::from(path);
        self.modified = false;
        Ok(())
    }

    pub fn open_from_vfs(&mut self, path: &str) -> Result<(), OsError> {
        let bytes = mosaic_storage::with_vfs(|vfs| vfs.read_all(path, 32 * 1024))??;
        let text = core::str::from_utf8(&bytes).map_err(|_| OsError::InvalidArgument)?;
        let mut loaded = Self::from_mss(text)?;
        loaded.file_path = String::from(path);
        *self = loaded;
        Ok(())
    }
}

struct SheetLookup<'a> {
    doc: &'a SheetDocument,
    visiting: &'a mut [[bool; MAX_COLS]; MAX_ROWS],
}

impl CellLookup for SheetLookup<'_> {
    fn eval_cell(&mut self, row: usize, col: usize, depth: usize) -> Result<f64, SheetError> {
        match self.doc.eval_cell_internal(row, col, depth, self.visiting) {
            CellValue::Empty => Ok(0.0),
            CellValue::Number(n) => Ok(n),
            CellValue::Text(_) => Err(SheetError::Syntax),
            CellValue::Error(e) => Err(e),
        }
    }
}
