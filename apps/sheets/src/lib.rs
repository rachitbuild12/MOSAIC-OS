#![no_std]

extern crate alloc;

pub mod formula;
pub mod model;

use alloc::format;
use mosaic_abi::{Canvas, InputEvent, KeyState, MosaicApp, OsError, Rect, Widget};
use mosaic_drivers::input::{decode_extended_arrow, ExtendedKey};
use mosaic_ui::text::TextInput;
use mosaic_ui::widgets::{StatusBar, Toolbar};
use mosaic_ui::{draw, layout, theme};

use formula::{MAX_COLS, MAX_ROWS};
use model::SheetDocument;

pub struct SheetsApp {
    pub doc: SheetDocument,
    toolbar: Toolbar,
    formula_bar: TextInput,
    status: StatusBar,
    running: bool,
}

impl SheetsApp {
    pub fn new() -> Self {
        let mut formula_bar = TextInput::new("Enter value or =formula...");
        formula_bar.focused = true;
        Self {
            doc: SheetDocument::new(),
            toolbar: Toolbar::new(&["New", "Open", "Save", "Recalc"]),
            formula_bar,
            status: StatusBar::new("A1", "MSS1"),
            running: false,
        }
    }

    fn sync_formula_bar(&mut self) {
        let r = self.doc.selected_row;
        let c = self.doc.selected_col;
        let raw = self.doc.cells[r][c].raw.clone();
        self.formula_bar.set_text(&raw);
        let col_ch = (b'A' + c as u8) as char;
        self.status.left = format!("{}{} | {}", col_ch, r + 1, self.doc.file_path);
        self.status.right = if self.doc.modified {
            format!("Modified")
        } else {
            format!("Saved")
        };
    }

    fn commit_formula_bar(&mut self) {
        let r = self.doc.selected_row;
        let c = self.doc.selected_col;
        let raw = alloc::string::String::from(self.formula_bar.text());
        let _ = self.doc.set_cell_raw(r, c, &raw);
        self.sync_formula_bar();
    }
}

impl MosaicApp for SheetsApp {
    fn id(&self) -> &'static str {
        "org.mosaic.sheets"
    }

    fn title(&self) -> &'static str {
        "Sheets"
    }

    fn required_capabilities(&self) -> &'static [&'static str] {
        &["desktop.wm"]
    }

    fn on_start(&mut self) -> Result<(), OsError> {
        self.running = true;
        self.sync_formula_bar();
        Ok(())
    }

    fn on_event(&mut self, event: InputEvent) -> Result<(), OsError> {
        match event {
            InputEvent::Mouse(m) if m.left => {
                if m.dy >= 0 && m.dy < 28 {
                    if let Some(idx) = self.toolbar.handle_click(m.dx as i32) {
                        match idx {
                            0 => self.doc = SheetDocument::new(),
                            1 => {
                                let path = self.doc.file_path.clone();
                                let _ = self.doc.open_from_vfs(&path);
                            }
                            2 => {
                                let path = self.doc.file_path.clone();
                                let _ = self.doc.save_to_vfs(&path);
                            }
                            3 => self.doc.recalculate(),
                            _ => {}
                        }
                        self.sync_formula_bar();
                    }
                } else if m.dy >= 74 {
                    let gx = (m.dx as i32 - 32).max(0) as usize;
                    let gy = (m.dy as i32 - 74).max(0) as usize;
                    let col = (gx / 56).min(MAX_COLS - 1);
                    let row = (gy / 18).min(MAX_ROWS - 1);
                    self.doc.selected_row = row;
                    self.doc.selected_col = col;
                    self.sync_formula_bar();
                }
            }
            InputEvent::Key(k) if k.state == KeyState::Pressed => {
                if let Some(arrow) = decode_extended_arrow(k.scancode) {
                    match arrow {
                        ExtendedKey::Up => {
                            self.doc.selected_row = self.doc.selected_row.saturating_sub(1);
                            self.sync_formula_bar();
                        }
                        ExtendedKey::Down => {
                            if self.doc.selected_row + 1 < MAX_ROWS {
                                self.doc.selected_row += 1;
                            }
                            self.sync_formula_bar();
                        }
                        ExtendedKey::Left => {
                            self.doc.selected_col = self.doc.selected_col.saturating_sub(1);
                            self.sync_formula_bar();
                        }
                        ExtendedKey::Right => {
                            if self.doc.selected_col + 1 < MAX_COLS {
                                self.doc.selected_col += 1;
                            }
                            self.sync_formula_bar();
                        }
                        _ => {}
                    }
                } else if k.character == Some('\n') {
                    self.commit_formula_bar();
                } else {
                    let _ = self.formula_bar.handle_event(event);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn on_render(&mut self, canvas: &mut dyn Canvas, bounds: Rect) {
        let (tb_r, rest) = layout::split_top(bounds, 28);
        let (fb_r, rest2) = layout::split_top(rest, 26);
        let (grid_r, sb_r) = layout::split_bottom(rest2, 22);

        self.toolbar.render(canvas, tb_r);
        self.formula_bar.render(canvas, fb_r);

        canvas.fill_rect(grid_r, theme::SURFACE_DARK);

        let col_w = 56i32;
        let row_h = 18i32;
        let header_w = 30i32;

        // Column headers A..H
        for c in 0..MAX_COLS {
            let x = grid_r.x + header_w + (c as i32) * col_w;
            if x >= grid_r.x + grid_r.width as i32 {
                break;
            }
            let hr = Rect {
                x,
                y: grid_r.y,
                width: col_w as u32,
                height: row_h as u32,
            };
            canvas.fill_rect(hr, theme::SURFACE_PANEL);
            draw::draw_border(canvas, hr, theme::BORDER_SUBTLE);
            let ch = (b'A' + c as u8) as char;
            draw::draw_char(canvas, x + 24, grid_r.y + 5, ch, theme::TEXT_MUTED);
        }

        // Rows
        for r in 0..MAX_ROWS {
            let y = grid_r.y + row_h + (r as i32) * row_h;
            if y + row_h > grid_r.y + grid_r.height as i32 {
                break;
            }
            let rhr = Rect {
                x: grid_r.x,
                y,
                width: header_w as u32,
                height: row_h as u32,
            };
            canvas.fill_rect(rhr, theme::SURFACE_PANEL);
            draw::draw_border(canvas, rhr, theme::BORDER_SUBTLE);
            draw::draw_text(canvas, grid_r.x + 6, y + 5, &format!("{}", r + 1), theme::TEXT_MUTED);

            for c in 0..MAX_COLS {
                let x = grid_r.x + header_w + (c as i32) * col_w;
                if x >= grid_r.x + grid_r.width as i32 {
                    break;
                }
                let cell_r = Rect {
                    x,
                    y,
                    width: col_w as u32,
                    height: row_h as u32,
                };
                let is_sel = r == self.doc.selected_row && c == self.doc.selected_col;
                canvas.fill_rect(
                    cell_r,
                    if is_sel {
                        theme::SURFACE_ELEVATED
                    } else {
                        theme::SURFACE_DARK
                    },
                );
                draw::draw_border(
                    canvas,
                    cell_r,
                    if is_sel {
                        theme::ACCENT_TEAL
                    } else {
                        theme::BORDER_SUBTLE
                    },
                );
                let disp = self.doc.cells[r][c].value.display();
                let clipped: alloc::string::String = disp.chars().take(6).collect();
                draw::draw_text(canvas, x + 4, y + 5, &clipped, theme::TEXT_PRIMARY);
            }
        }

        self.status.render(canvas, sb_r);
    }

    fn on_stop(&mut self) {
        self.running = false;
    }
}
