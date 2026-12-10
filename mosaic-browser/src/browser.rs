//! Browser UI, Tabs, Navigation, Bookmarks, History, and Scrolling for MOSAIC OS.

use crate::html::parser::parse_html;
use crate::layout::{char_advance, layout_document, LayoutResult, Rect};
use crate::persistence::{Bookmark, HistoryEntry, StateStore};
use crate::render::font::draw_text_clipped;
use crate::render::framebuffer::Framebuffer;
use crate::render::painter::paint_layout;
use crate::vfs::Vfs;

pub const HOME_URI: &str = "mosaic://home";
pub const TAB_BAR_H: i32 = 30;
pub const TOOLBAR_H: i32 = 38;
pub const STATUS_BAR_H: i32 = 24;
pub const CHROME_TOP_H: i32 = TAB_BAR_H + TOOLBAR_H;
pub const SCROLLBAR_W: i32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayMode {
    None,
    Bookmarks,
    History,
}

#[derive(Debug, Clone)]
pub struct Tab {
    pub title: String,
    pub url: String,
    pub nav_stack: Vec<String>,
    pub nav_index: usize,
    pub scroll_y: i32,
    pub layout: LayoutResult,
}

pub struct Browser {
    pub vfs: Vfs,
    pub store: StateStore,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<HistoryEntry>,
    pub address_input: String,
    pub address_focused: bool,
    pub overlay: OverlayMode,
    pub status_text: String,
    pub viewport_width: i32,
    pub viewport_height: i32,
}

impl Browser {
    pub fn new(vfs: Vfs, store: StateStore, width: i32, height: i32) -> Self {
        let bookmarks = store.load_bookmarks();
        let history = store.load_history();
        let vp_w = (width - SCROLLBAR_W).max(200);
        let vp_h = (height - CHROME_TOP_H - STATUS_BAR_H).max(120);

        let mut browser = Self {
            vfs,
            store,
            tabs: Vec::new(),
            active_tab: 0,
            bookmarks,
            history,
            address_input: HOME_URI.to_string(),
            address_focused: false,
            overlay: OverlayMode::None,
            status_text: "Ready".to_string(),
            viewport_width: vp_w,
            viewport_height: vp_h,
        };

        let initial_tab = browser.create_tab_for_uri(HOME_URI, true);
        browser.tabs.push(initial_tab);
        browser.sync_address_bar();
        browser
    }

    pub fn resize(&mut self, width: i32, height: i32) {
        let new_w = (width - SCROLLBAR_W).max(200);
        let new_h = (height - CHROME_TOP_H - STATUS_BAR_H).max(120);
        if new_w != self.viewport_width || new_h != self.viewport_height {
            self.viewport_width = new_w;
            self.viewport_height = new_h;
            self.reload_current_layout();
        }
    }

    fn load_and_layout(&self, uri: &str) -> (String, LayoutResult, Option<String>) {
        match self.vfs.read_html(uri) {
            Ok(html) => {
                let doc = parse_html(&html);
                let title = doc.extract_title().unwrap_or_else(|| uri.to_string());
                let layout = layout_document(&doc, self.viewport_width, |asset_uri| {
                    self.vfs.read_bytes(asset_uri).ok()
                });
                let note = if doc.truncated {
                    Some("Notice: Document exceeded parser bounds and was truncated".to_string())
                } else {
                    None
                };
                (title, layout, note)
            }
            Err(err) => {
                let err_html = format!(
                    "<html><head><title>Navigation Blocked</title></head>\
                     <body style=\"background:#fef2f2;color:#991b1b;margin:16px;\">\
                     <h1>Navigation Error</h1>\
                     <p><b>Target:</b> {}</p>\
                     <p>{}</p>\
                     <p><a href=\"mosaic://home\">Return to Home</a></p>\
                     </body></html>",
                    escape_html(uri),
                    escape_html(&err)
                );
                let doc = parse_html(&err_html);
                let layout = layout_document(&doc, self.viewport_width, |_| None);
                ("Navigation Error".to_string(), layout, Some(err))
            }
        }
    }

    fn create_tab_for_uri(&mut self, uri: &str, record_history: bool) -> Tab {
        let (title, layout, err) = self.load_and_layout(uri);
        if err.is_none() && record_history {
            self.record_history(uri, &title);
        }
        self.status_text = err.unwrap_or_else(|| format!("Loaded {}", uri));
        Tab {
            title,
            url: uri.to_string(),
            nav_stack: vec![uri.to_string()],
            nav_index: 0,
            scroll_y: 0,
            layout,
        }
    }

    fn reload_current_layout(&mut self) {
        if let Some(tab) = self.tabs.get(self.active_tab) {
            let url = tab.url.clone();
            let (title, layout, _) = self.load_and_layout(&url);
            if let Some(t) = self.tabs.get_mut(self.active_tab) {
                t.title = title;
                t.layout = layout;
                let max_scroll = (t.layout.content_height - self.viewport_height).max(0);
                t.scroll_y = t.scroll_y.clamp(0, max_scroll);
            }
        }
    }

    pub fn navigate(&mut self, raw_uri: &str) {
        let uri = raw_uri.trim().to_string();
        if uri.is_empty() {
            return;
        }
        self.overlay = OverlayMode::None;
        self.address_focused = false;

        let (title, layout, err) = self.load_and_layout(&uri);
        if err.is_none() {
            self.record_history(&uri, &title);
        }
        self.status_text = err.unwrap_or_else(|| format!("Loaded {}", uri));

        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.nav_stack.truncate(tab.nav_index + 1);
            if tab.nav_stack.last() != Some(&uri) {
                tab.nav_stack.push(uri.clone());
                tab.nav_index = tab.nav_stack.len() - 1;
            }
            tab.url = uri;
            tab.title = title;
            tab.scroll_y = 0;
            tab.layout = layout;
        }
        self.sync_address_bar();
    }

    pub fn back(&mut self) {
        let target = {
            let tab = &mut self.tabs[self.active_tab];
            if tab.nav_index == 0 {
                return;
            }
            tab.nav_index -= 1;
            tab.nav_stack[tab.nav_index].clone()
        };
        self.load_history_slot(&target);
    }

    pub fn forward(&mut self) {
        let target = {
            let tab = &mut self.tabs[self.active_tab];
            if tab.nav_index + 1 >= tab.nav_stack.len() {
                return;
            }
            tab.nav_index += 1;
            tab.nav_stack[tab.nav_index].clone()
        };
        self.load_history_slot(&target);
    }

    fn load_history_slot(&mut self, uri: &str) {
        self.overlay = OverlayMode::None;
        let (title, layout, err) = self.load_and_layout(uri);
        self.status_text = err.unwrap_or_else(|| format!("Loaded {}", uri));
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.url = uri.to_string();
            tab.title = title;
            tab.scroll_y = 0;
            tab.layout = layout;
        }
        self.sync_address_bar();
    }

    pub fn reload(&mut self) {
        let uri = self.tabs[self.active_tab].url.clone();
        self.load_history_slot(&uri);
    }

    pub fn home(&mut self) {
        self.navigate(HOME_URI);
    }

    pub fn new_tab(&mut self) {
        if self.tabs.len() >= 8 {
            self.status_text = "Tab limit (8) reached".to_string();
            return;
        }
        let tab = self.create_tab_for_uri(HOME_URI, true);
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        self.overlay = OverlayMode::None;
        self.sync_address_bar();
    }

    pub fn close_tab(&mut self, idx: usize) {
        if self.tabs.len() <= 1 || idx >= self.tabs.len() {
            return;
        }
        self.tabs.remove(idx);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        }
        self.sync_address_bar();
    }

    pub fn switch_tab(&mut self, idx: usize) {
        if idx < self.tabs.len() {
            self.active_tab = idx;
            self.overlay = OverlayMode::None;
            self.sync_address_bar();
        }
    }

    pub fn toggle_bookmark(&mut self) {
        let tab = &self.tabs[self.active_tab];
        let url = tab.url.clone();
        let title = tab.title.clone();

        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == url) {
            self.bookmarks.remove(pos);
            self.status_text = format!("Removed bookmark: {}", url);
        } else {
            self.bookmarks.push(Bookmark {
                url: url.clone(),
                title,
            });
            self.status_text = format!("Bookmarked: {}", url);
        }
        if let Err(e) = self.store.save_bookmarks(&self.bookmarks) {
            self.status_text = e;
        }
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    fn record_history(&mut self, url: &str, title: &str) {
        self.history.push(HistoryEntry {
            url: url.to_string(),
            title: title.to_string(),
        });
        let _ = self.store.save_history(&self.history);
    }

    pub fn scroll_by(&mut self, delta: i32) {
        let tab = &mut self.tabs[self.active_tab];
        let max_scroll = (tab.layout.content_height - self.viewport_height).max(0);
        tab.scroll_y = (tab.scroll_y + delta).clamp(0, max_scroll);
    }

    fn sync_address_bar(&mut self) {
        if let Some(tab) = self.tabs.get(self.active_tab) {
            self.address_input = tab.url.clone();
        }
    }

    pub fn current_tab(&self) -> &Tab {
        &self.tabs[self.active_tab]
    }

    pub fn handle_char(&mut self, ch: char) {
        if !self.address_focused || ch.is_control() {
            return;
        }
        if self.address_input.len() < 256 {
            self.address_input.push(ch);
        }
    }

    pub fn handle_backspace(&mut self) {
        if self.address_focused {
            self.address_input.pop();
        }
    }

    pub fn handle_enter(&mut self) {
        if self.address_focused {
            let target = self.address_input.clone();
            self.navigate(&target);
        }
    }

    pub fn handle_click(&mut self, x: i32, y: i32, width: i32) {
        // 1. Tab bar
        if y < TAB_BAR_H {
            self.address_focused = false;
            let tab_w = 150;
            for i in 0..self.tabs.len() {
                let tx = 6 + (i as i32) * (tab_w + 4);
                let close_rect = Rect {
                    x: tx + tab_w - 20,
                    y: 4,
                    width: 18,
                    height: 22,
                };
                let tab_rect = Rect {
                    x: tx,
                    y: 4,
                    width: tab_w,
                    height: 24,
                };
                if self.tabs.len() > 1 && close_rect.contains(x, y) {
                    self.close_tab(i);
                    return;
                }
                if tab_rect.contains(x, y) {
                    self.switch_tab(i);
                    return;
                }
            }
            let new_tab_x = 6 + (self.tabs.len() as i32) * (tab_w + 4);
            let new_tab_rect = Rect {
                x: new_tab_x,
                y: 4,
                width: 28,
                height: 24,
            };
            if new_tab_rect.contains(x, y) {
                self.new_tab();
            }
            return;
        }

        // 2. Toolbar
        if y < CHROME_TOP_H {
            let btns = toolbar_rects(width);
            if btns.back.contains(x, y) {
                self.address_focused = false;
                self.back();
            } else if btns.forward.contains(x, y) {
                self.address_focused = false;
                self.forward();
            } else if btns.reload.contains(x, y) {
                self.address_focused = false;
                self.reload();
            } else if btns.home.contains(x, y) {
                self.address_focused = false;
                self.home();
            } else if btns.address.contains(x, y) {
                self.address_focused = true;
            } else if btns.star.contains(x, y) {
                self.address_focused = false;
                self.toggle_bookmark();
            } else if btns.bookmarks.contains(x, y) {
                self.address_focused = false;
                self.overlay = if self.overlay == OverlayMode::Bookmarks {
                    OverlayMode::None
                } else {
                    OverlayMode::Bookmarks
                };
            } else if btns.history.contains(x, y) {
                self.address_focused = false;
                self.overlay = if self.overlay == OverlayMode::History {
                    OverlayMode::None
                } else {
                    OverlayMode::History
                };
            }
            return;
        }

        self.address_focused = false;

        // 3. Overlay menu clicks
        if self.overlay != OverlayMode::None {
            let panel = overlay_rect(width, self.viewport_height);
            if panel.contains(x, y) {
                let row_idx = ((y - panel.y - 34) / 26).max(0) as usize;
                let clicked_url = match self.overlay {
                    OverlayMode::Bookmarks => self.bookmarks.get(row_idx).map(|b| b.url.clone()),
                    OverlayMode::History => {
                        self.history.iter().rev().nth(row_idx).map(|h| h.url.clone())
                    }
                    OverlayMode::None => None,
                };
                if let Some(url) = clicked_url {
                    self.navigate(&url);
                }
                return;
            } else {
                self.overlay = OverlayMode::None;
            }
        }

        // 4. Content viewport link hit-testing
        let vp = Rect {
            x: 0,
            y: CHROME_TOP_H,
            width: self.viewport_width,
            height: self.viewport_height,
        };
        if vp.contains(x, y) {
            let doc_x = x - vp.x;
            let doc_y = y - vp.y + self.tabs[self.active_tab].scroll_y;
            let hit = self.tabs[self.active_tab]
                .layout
                .links
                .iter()
                .find(|l| l.rect.contains(doc_x, doc_y))
                .map(|l| l.href.clone());
            if let Some(href) = hit {
                self.navigate(&href);
            }
        }
    }

    pub fn render(&self, fb: &mut Framebuffer) {
        let w = fb.width as i32;
        let h = fb.height as i32;
        fb.clear(0xFFF8FAFC);

        let full = Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };

        // Tab bar
        fb.fill_rect(
            Rect {
                x: 0,
                y: 0,
                width: w,
                height: TAB_BAR_H,
            },
            0xFF1E293B,
        );
        let tab_w = 150;
        for (i, tab) in self.tabs.iter().enumerate() {
            let tx = 6 + (i as i32) * (tab_w + 4);
            let active = i == self.active_tab;
            let rect = Rect {
                x: tx,
                y: 4,
                width: tab_w,
                height: 24,
            };
            fb.fill_rect(rect, if active { 0xFF334155 } else { 0xFF0F172A });
            let label: String = tab.title.chars().take(15).collect();
            draw_text_clipped(
                fb,
                tx + 8,
                8,
                &label,
                if active { 0xFFFFFFFF } else { 0xFF94A3B8 },
                13,
                active,
                false,
                false,
                rect,
            );
            if self.tabs.len() > 1 {
                draw_text_clipped(
                    fb,
                    tx + tab_w - 16,
                    8,
                    "x",
                    0xFFCBD5E1,
                    13,
                    false,
                    false,
                    false,
                    rect,
                );
            }
        }
        let plus_rect = Rect {
            x: 6 + (self.tabs.len() as i32) * (tab_w + 4),
            y: 4,
            width: 28,
            height: 24,
        };
        fb.fill_rect(plus_rect, 0xFF334155);
        draw_text_clipped(
            fb,
            plus_rect.x + 10,
            8,
            "+",
            0xFFFFFFFF,
            14,
            true,
            false,
            false,
            plus_rect,
        );

        // Toolbar
        fb.fill_rect(
            Rect {
                x: 0,
                y: TAB_BAR_H,
                width: w,
                height: TOOLBAR_H,
            },
            0xFFE2E8F0,
        );
        let btns = toolbar_rects(w);
        let tab = self.current_tab();
        draw_button(fb, btns.back, "<", tab.nav_index > 0);
        draw_button(fb, btns.forward, ">", tab.nav_index + 1 < tab.nav_stack.len());
        draw_button(fb, btns.reload, "R", true);
        draw_button(fb, btns.home, "Home", true);

        // Address bar
        fb.fill_rect(btns.address, 0xFFFFFFFF);
        fb.stroke_rect_clipped(
            btns.address,
            if self.address_focused {
                0xFF2563EB
            } else {
                0xFF94A3B8
            },
            if self.address_focused { 2 } else { 1 },
            full,
        );
        let addr_display = if self.address_focused {
            format!("{}|", self.address_input)
        } else {
            self.address_input.clone()
        };
        draw_text_clipped(
            fb,
            btns.address.x + 8,
            btns.address.y + 7,
            &addr_display,
            0xFF0F172A,
            14,
            false,
            false,
            false,
            btns.address,
        );

        let starred = self.is_bookmarked(&tab.url);
        draw_button_colored(
            fb,
            btns.star,
            if starred { "*" } else { "+" },
            if starred { 0xFFFEF08A } else { 0xFFF8FAFC },
        );
        draw_button(fb, btns.bookmarks, "Bkm", self.overlay == OverlayMode::Bookmarks);
        draw_button(fb, btns.history, "Hist", self.overlay == OverlayMode::History);

        // Content viewport
        let vp = Rect {
            x: 0,
            y: CHROME_TOP_H,
            width: self.viewport_width,
            height: self.viewport_height,
        };
        paint_layout(fb, &tab.layout, vp, tab.scroll_y);

        // Scrollbar
        let sb_track = Rect {
            x: self.viewport_width,
            y: CHROME_TOP_H,
            width: SCROLLBAR_W,
            height: self.viewport_height,
        };
        fb.fill_rect(sb_track, 0xFFE2E8F0);
        if tab.layout.content_height > self.viewport_height {
            let ratio = self.viewport_height as f32 / tab.layout.content_height as f32;
            let thumb_h = ((self.viewport_height as f32 * ratio).round() as i32).max(24);
            let max_scroll = (tab.layout.content_height - self.viewport_height).max(1);
            let thumb_y = CHROME_TOP_H
                + ((tab.scroll_y as f32 / max_scroll as f32)
                    * (self.viewport_height - thumb_h) as f32)
                    .round() as i32;
            fb.fill_rect(
                Rect {
                    x: self.viewport_width + 2,
                    y: thumb_y,
                    width: SCROLLBAR_W - 4,
                    height: thumb_h,
                },
                0xFF64748B,
            );
        }

        // Overlay panel (Bookmarks / History)
        if self.overlay != OverlayMode::None {
            let panel = overlay_rect(w, self.viewport_height);
            fb.fill_rect(panel, 0xFFFFFFFF);
            fb.stroke_rect_clipped(panel, 0xFF334155, 2, full);
            let heading = match self.overlay {
                OverlayMode::Bookmarks => "Bookmarks (click to open)",
                OverlayMode::History => "History (click to open)",
                OverlayMode::None => "",
            };
            draw_text_clipped(
                fb,
                panel.x + 12,
                panel.y + 10,
                heading,
                0xFF0F172A,
                15,
                true,
                false,
                false,
                panel,
            );
            let mut ry = panel.y + 34;
            let items: Vec<(String, String)> = match self.overlay {
                OverlayMode::Bookmarks => self
                    .bookmarks
                    .iter()
                    .take(12)
                    .map(|b| (b.title.clone(), b.url.clone()))
                    .collect(),
                OverlayMode::History => self
                    .history
                    .iter()
                    .rev()
                    .take(12)
                    .map(|h| (h.title.clone(), h.url.clone()))
                    .collect(),
                OverlayMode::None => Vec::new(),
            };
            for (title, url) in items {
                let line = format!("{} - {}", title, url);
                draw_text_clipped(
                    fb,
                    panel.x + 12,
                    ry,
                    &line,
                    0xFF1D4ED8,
                    13,
                    false,
                    false,
                    true,
                    panel,
                );
                ry += 26;
            }
        }

        // Status bar
        let status_rect = Rect {
            x: 0,
            y: h - STATUS_BAR_H,
            width: w,
            height: STATUS_BAR_H,
        };
        fb.fill_rect(status_rect, 0xFF0F172A);
        draw_text_clipped(
            fb,
            10,
            h - STATUS_BAR_H + 5,
            &self.status_text,
            0xFFE2E8F0,
            12,
            false,
            false,
            false,
            status_rect,
        );
    }
}

struct ToolbarRects {
    back: Rect,
    forward: Rect,
    reload: Rect,
    home: Rect,
    address: Rect,
    star: Rect,
    bookmarks: Rect,
    history: Rect,
}

fn toolbar_rects(width: i32) -> ToolbarRects {
    let y = TAB_BAR_H + 5;
    let h = 28;
    let right_x = width - 8;
    let history = Rect {
        x: right_x - 48,
        y,
        width: 48,
        height: h,
    };
    let bookmarks = Rect {
        x: history.x - 52,
        y,
        width: 48,
        height: h,
    };
    let star = Rect {
        x: bookmarks.x - 32,
        y,
        width: 28,
        height: h,
    };
    let addr_x = 178;
    let addr_w = (star.x - 6 - addr_x).max(80);
    ToolbarRects {
        back: Rect { x: 6, y, width: 28, height: h },
        forward: Rect { x: 38, y, width: 28, height: h },
        reload: Rect { x: 70, y, width: 28, height: h },
        home: Rect { x: 102, y, width: 68, height: h },
        address: Rect { x: addr_x, y, width: addr_w, height: h },
        star,
        bookmarks,
        history,
    }
}

fn overlay_rect(width: i32, vp_height: i32) -> Rect {
    let w = (width - 80).clamp(240, 480);
    let h = (vp_height - 40).clamp(160, 360);
    Rect {
        x: width - w - 20,
        y: CHROME_TOP_H + 8,
        width: w,
        height: h,
    }
}

fn draw_button(fb: &mut Framebuffer, rect: Rect, label: &str, active: bool) {
    draw_button_colored(
        fb,
        rect,
        label,
        if active { 0xFFF8FAFC } else { 0xFFCBD5E1 },
    );
}

fn draw_button_colored(fb: &mut Framebuffer, rect: Rect, label: &str, bg: u32) {
    fb.fill_rect(rect, bg);
    fb.stroke_rect_clipped(rect, 0xFF94A3B8, 1, rect);
    let tw = (label.chars().count() as i32) * char_advance(13);
    let tx = rect.x + ((rect.width - tw) / 2).max(2);
    draw_text_clipped(
        fb,
        tx,
        rect.y + 7,
        label,
        0xFF0F172A,
        13,
        true,
        false,
        false,
        rect,
    );
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
