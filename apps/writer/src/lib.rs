#![no_std]

extern crate alloc;

pub mod model;

use alloc::format;
use alloc::string::String;
use mosaic_abi::{Canvas, InputEvent, KeyState, MosaicApp, OsError, Rect, Widget};
use mosaic_drivers::input::{decode_extended_arrow, ExtendedKey};
use mosaic_ui::widgets::{Dialog, StatusBar, Toolbar};
use mosaic_ui::{draw, layout, theme};

use model::{HeadingStyle, WriterDocument};

pub struct WriterApp {
    pub doc: WriterDocument,
    toolbar: Toolbar,
    status: StatusBar,
    unsaved_dialog: Dialog,
    running: bool,
}

impl WriterApp {
    pub fn new() -> Self {
        Self {
            doc: WriterDocument::new(),
            toolbar: Toolbar::new(&["New", "Open", "Save", "Bold", "Ital", "Undl", "H1"]),
            status: StatusBar::new("/docs/untitled.mwd", "Saved"),
            unsaved_dialog: Dialog::new("Unsaved Changes", "Save before closing?"),
            running: false,
        }
    }

    fn refresh_status(&mut self) {
        let mod_str = if self.doc.modified { "Modified" } else { "Saved" };
        self.status.left = format!(
            "{} [{}] P{}:C{}",
            self.doc.file_path,
            mod_str,
            self.doc.cursor_para + 1,
            self.doc.cursor_byte
        );
        self.status.right = format!(
            "{} | {} chars",
            self.doc.current_paragraph().style.as_tag(),
            self.doc.total_chars()
        );
    }

    fn handle_toolbar_action(&mut self, idx: usize) {
        match idx {
            0 => {
                if self.doc.modified {
                    self.unsaved_dialog.open = true;
                } else {
                    self.doc = WriterDocument::new();
                }
            }
            1 => {
                let path = self.doc.file_path.clone();
                let _ = self.doc.open_from_vfs(&path);
            }
            2 => {
                let path = self.doc.file_path.clone();
                let _ = self.doc.save_to_vfs(&path);
            }
            3 => {
                self.doc.active_style.bold = !self.doc.active_style.bold;
                self.doc.apply_style_to_current_paragraph(self.doc.active_style);
            }
            4 => {
                self.doc.active_style.italic = !self.doc.active_style.italic;
                self.doc.apply_style_to_current_paragraph(self.doc.active_style);
            }
            5 => {
                self.doc.active_style.underline = !self.doc.active_style.underline;
                self.doc.apply_style_to_current_paragraph(self.doc.active_style);
            }
            6 => {
                let next = match self.doc.current_paragraph().style {
                    HeadingStyle::Body => HeadingStyle::H1,
                    HeadingStyle::H1 => HeadingStyle::H2,
                    HeadingStyle::H2 => HeadingStyle::H3,
                    HeadingStyle::H3 => HeadingStyle::Body,
                };
                self.doc.set_heading(next);
            }
            _ => {}
        }
        self.refresh_status();
    }
}

impl MosaicApp for WriterApp {
    fn id(&self) -> &'static str {
        "org.mosaic.writer"
    }

    fn title(&self) -> &'static str {
        "Writer"
    }

    fn required_capabilities(&self) -> &'static [&'static str] {
        &["desktop.wm"]
    }

    fn on_start(&mut self) -> Result<(), OsError> {
        self.running = true;
        self.refresh_status();
        Ok(())
    }

    fn on_event(&mut self, event: InputEvent) -> Result<(), OsError> {
        if self.unsaved_dialog.open {
            if self.unsaved_dialog.handle_event(event) {
                if self.unsaved_dialog.result == Some(mosaic_ui::widgets::DialogResult::Accepted) {
                    let path = self.doc.file_path.clone();
                    let _ = self.doc.save_to_vfs(&path);
                }
                self.doc = WriterDocument::new();
                self.refresh_status();
            }
            return Ok(());
        }

        match event {
            InputEvent::Mouse(m) if m.left => {
                if m.dy >= 0 && m.dy < 28 {
                    if let Some(idx) = self.toolbar.handle_click(m.dx as i32) {
                        self.handle_toolbar_action(idx);
                    }
                }
            }
            InputEvent::Key(k) if k.state == KeyState::Pressed => {
                if let Some(arrow) = decode_extended_arrow(k.scancode) {
                    match arrow {
                        ExtendedKey::Left => self.doc.move_left(false),
                        ExtendedKey::Right => self.doc.move_right(false),
                        ExtendedKey::Up => self.doc.move_up(),
                        ExtendedKey::Down => self.doc.move_down(),
                        _ => {}
                    }
                } else if let Some(ch) = k.character {
                    match ch {
                        '\n' => self.doc.split_paragraph(),
                        '\x08' => self.doc.backspace(),
                        c if c.is_ascii_graphic() || c == ' ' || !c.is_ascii() => {
                            self.doc.insert_char(c);
                        }
                        _ => {}
                    }
                }
                self.refresh_status();
            }
            _ => {}
        }
        Ok(())
    }

    fn on_render(&mut self, canvas: &mut dyn Canvas, bounds: Rect) {
        let (top, rest) = layout::split_top(bounds, 28);
        let (body, bottom) = layout::split_bottom(rest, 22);

        self.toolbar.render(canvas, top);
        canvas.fill_rect(body, theme::SURFACE_DARK);

        let mut y = body.y + 10;
        for (p_idx, para) in self.doc.paragraphs.iter().enumerate() {
            if y + 16 > body.y + body.height as i32 {
                break;
            }
            let prefix = match para.style {
                HeadingStyle::H1 => "# ",
                HeadingStyle::H2 => "## ",
                HeadingStyle::H3 => "### ",
                HeadingStyle::Body => "",
            };
            let line = if prefix.is_empty() {
                para.text.clone()
            } else {
                format!("{}{}", prefix, para.text)
            };
            let color = if para.style == HeadingStyle::Body {
                theme::TEXT_PRIMARY
            } else {
                theme::ACCENT_TEAL
            };

            let mut x = body.x + 12;
            for (b_idx, ch) in line.char_indices() {
                let st = if b_idx >= prefix.len() {
                    para.style_at(b_idx - prefix.len())
                } else {
                    Default::default()
                };
                let ch_color = if st.bold { theme::ACCENT_TEAL } else { color };
                draw::draw_char(canvas, x, y, ch, ch_color);
                if st.underline {
                    canvas.fill_rect(
                        Rect {
                            x,
                            y: y + 9,
                            width: 8,
                            height: 1,
                        },
                        ch_color,
                    );
                }
                x += 8;
            }

            if p_idx == self.doc.cursor_para {
                let c_chars = prefix.len() + para.text[..self.doc.cursor_byte.min(para.text.len())].chars().count();
                let cx = body.x + 12 + (c_chars as i32) * 8;
                canvas.fill_rect(
                    Rect {
                        x: cx,
                        y: y - 1,
                        width: 2,
                        height: 11,
                    },
                    theme::ACCENT_TEAL,
                );
            }
            y += 16;
        }

        if self.unsaved_dialog.open {
            let dlg_r = Rect {
                x: body.x + 40,
                y: body.y + 30,
                width: 260,
                height: 100,
            };
            self.unsaved_dialog.render(canvas, dlg_r);
        }

        self.status.render(canvas, bottom);
    }

    fn on_stop(&mut self) {
        if self.doc.modified {
            let _ = self.doc.autosave();
        }
        self.running = false;
    }
}
