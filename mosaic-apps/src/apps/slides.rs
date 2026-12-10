//! Stretch Application: Native Slides presentation viewer for MOSAIC OS.

use crate::core::vfs::Vfs;
use crate::ui::framebuffer::{Framebuffer, Rect};
use crate::ui::theme::Palette;

pub struct SlidesApp {
    pub deck_path: String,
    pub slides: Vec<Vec<String>>,
    pub current_slide: usize,
}

impl SlidesApp {
    pub fn new(vfs: &Vfs) -> Self {
        let mut app = Self {
            deck_path: "/docs/overview.slide".to_string(),
            slides: Vec::new(),
            current_slide: 0,
        };
        app.load_deck(vfs, "/docs/overview.slide");
        app
    }

    pub fn load_deck(&mut self, vfs: &Vfs, path: &str) {
        self.deck_path = path.to_string();
        self.current_slide = 0;
        match vfs.read_file(path) {
            Ok(content) => {
                let mut parsed = Vec::new();
                for block in content.split("\n---") {
                    let lines: Vec<String> = block
                        .lines()
                        .map(str::trim_end)
                        .filter(|l| !l.trim().is_empty())
                        .map(str::to_string)
                        .collect();
                    if !lines.is_empty() {
                        parsed.push(lines);
                    }
                }
                if parsed.is_empty() {
                    parsed.push(vec!["Empty Slide Deck".to_string()]);
                }
                self.slides = parsed;
            }
            Err(e) => {
                self.slides = vec![vec![format!("Failed to load {}: {}", path, e)]];
            }
        }
    }

    pub fn next(&mut self) {
        if self.current_slide + 1 < self.slides.len() {
            self.current_slide += 1;
        }
    }

    pub fn prev(&mut self) {
        if self.current_slide > 0 {
            self.current_slide -= 1;
        }
    }

    pub fn handle_click(&mut self, x: i32, y: i32, area: Rect) {
        let prev_btn = Rect {
            x: area.x + area.width - 170,
            y: area.y + 10,
            width: 74,
            height: 28,
        };
        let next_btn = Rect {
            x: area.x + area.width - 88,
            y: area.y + 10,
            width: 74,
            height: 28,
        };
        if prev_btn.contains(x, y) {
            self.prev();
        } else if next_btn.contains(x, y) {
            self.next();
        }
    }

    pub fn render(&self, fb: &mut Framebuffer, area: Rect, pal: &Palette) {
        fb.fill_rect(area, pal.bg);

        fb.draw_text(
            area.x + 14,
            area.y + 14,
            &format!(
                "Slides: {} ({}/{})",
                self.deck_path,
                self.current_slide + 1,
                self.slides.len().max(1)
            ),
            pal.text,
            14,
            true,
        );

        let prev_btn = Rect {
            x: area.x + area.width - 170,
            y: area.y + 10,
            width: 74,
            height: 28,
        };
        let next_btn = Rect {
            x: area.x + area.width - 88,
            y: area.y + 10,
            width: 74,
            height: 28,
        };
        fb.draw_button(prev_btn, "Prev", pal, false);
        fb.draw_button(next_btn, "Next", pal, false);

        let canvas = Rect {
            x: area.x + 24,
            y: area.y + 52,
            width: area.width - 48,
            height: area.height - 76,
        };
        fb.fill_rect(canvas, pal.panel_bg);
        fb.stroke_rect(canvas, pal.accent, 2);

        if let Some(lines) = self.slides.get(self.current_slide) {
            let mut y = canvas.y + 28;
            for (i, line) in lines.iter().enumerate() {
                let is_title = i == 0;
                fb.draw_text_in(
                    canvas.x + 28,
                    y,
                    line,
                    if is_title { pal.accent } else { pal.text },
                    if is_title { 22 } else { 15 },
                    is_title,
                    canvas,
                );
                y += if is_title { 38 } else { 26 };
            }
        }
    }
}
