//! Native Settings application for MOSAIC OS.

use crate::core::notifications::{NotificationCenter, NotificationLevel};
use crate::core::services::SystemRegistry;
use crate::core::settings::{Settings, SettingsStore};
use crate::core::vfs::Vfs;
use crate::ui::framebuffer::{Framebuffer, Rect};
use crate::ui::theme::Palette;

pub struct SettingsApp {
    pub status: String,
}

impl SettingsApp {
    pub fn new() -> Self {
        Self {
            status: "Settings loaded".to_string(),
        }
    }

    pub fn save_settings(
        &mut self,
        settings: &Settings,
        store: &SettingsStore,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
    ) {
        if !reg.is_capability_enabled("settings.persist") {
            self.status = "Blocked: capability 'settings.persist' is disabled".to_string();
            return;
        }
        match store.save(settings) {
            Ok(()) => {
                self.status = "Saved settings to state/settings.db".to_string();
                notifs.push(
                    "settings-service",
                    "Settings Saved",
                    &format!("Theme: {}, Font: {}%", settings.theme.as_str(), settings.font_scale),
                    NotificationLevel::Success,
                );
            }
            Err(e) => self.status = e,
        }
    }

    pub fn handle_click(
        &mut self,
        x: i32,
        y: i32,
        area: Rect,
        settings: &mut Settings,
        store: &SettingsStore,
        reg: &mut SystemRegistry,
        notifs: &mut NotificationCenter,
    ) {
        let l = settings_layout(area);
        let mut changed = false;

        if l.theme_btn.contains(x, y) {
            settings.theme = settings.theme.next();
            changed = true;
        } else if l.font_dec.contains(x, y) {
            settings.font_scale = (settings.font_scale - 10).max(80);
            changed = true;
        } else if l.font_inc.contains(x, y) {
            settings.font_scale = (settings.font_scale + 10).min(150);
            changed = true;
        } else if l.status_bar_btn.contains(x, y) {
            settings.show_status_bar = !settings.show_status_bar;
            changed = true;
        } else if l.scroll_dec.contains(x, y) {
            settings.scroll_speed = (settings.scroll_speed - 6).max(12);
            changed = true;
        } else if l.scroll_inc.contains(x, y) {
            settings.scroll_speed = (settings.scroll_speed + 6).min(120);
            changed = true;
        } else if l.clock_btn.contains(x, y) {
            settings.show_desktop_clock = !settings.show_desktop_clock;
            changed = true;
        } else if l.save_btn.contains(x, y) {
            self.save_settings(settings, store, reg, notifs);
            return;
        } else {
            // Capability toggle buttons
            for (i, cap) in reg.capabilities.iter_mut().enumerate() {
                let btn = cap_btn_rect(area, i);
                if btn.contains(x, y) {
                    cap.enabled = !cap.enabled;
                    let msg = format!(
                        "{} -> {}",
                        cap.name,
                        if cap.enabled { "ENABLED" } else { "DISABLED" }
                    );
                    self.status = msg.clone();
                    notifs.push(
                        "settings-service",
                        "Capability Permission Changed",
                        &msg,
                        NotificationLevel::Warning,
                    );
                    return;
                }
            }
        }

        if changed && settings.auto_save {
            self.save_settings(settings, store, reg, notifs);
        }
    }

    pub fn render(
        &self,
        fb: &mut Framebuffer,
        area: Rect,
        pal: &Palette,
        settings: &Settings,
        vfs: &Vfs,
        reg: &SystemRegistry,
    ) {
        let l = settings_layout(area);
        fb.fill_rect(area, pal.bg);

        // Left Panel: Display, Input, Theme, Desktop, Storage
        fb.fill_rect(l.left_panel, pal.panel_bg);
        fb.stroke_rect(l.left_panel, pal.border, 1);

        let lx = l.left_panel.x + 12;
        let mut ly = l.left_panel.y + 12;
        fb.draw_text(lx, ly, "Display, Input & Desktop", pal.text, 15, true);
        ly += 30;

        fb.draw_text(lx, ly + 5, &format!("Theme: {}", settings.theme.as_str()), pal.text, 13, false);
        fb.draw_button(l.theme_btn, "Switch Theme", pal, false);
        ly += 36;

        fb.draw_text(lx, ly + 5, &format!("Font Scale: {}%", settings.font_scale), pal.text, 13, false);
        fb.draw_button(l.font_dec, "-", pal, false);
        fb.draw_button(l.font_inc, "+", pal, false);
        ly += 36;

        fb.draw_text(
            lx,
            ly + 5,
            &format!("Status Bar: {}", if settings.show_status_bar { "Visible" } else { "Hidden" }),
            pal.text,
            13,
            false,
        );
        fb.draw_button(l.status_bar_btn, "Toggle", pal, settings.show_status_bar);
        ly += 36;

        fb.draw_text(lx, ly + 5, &format!("Scroll Speed: {} px", settings.scroll_speed), pal.text, 13, false);
        fb.draw_button(l.scroll_dec, "-", pal, false);
        fb.draw_button(l.scroll_inc, "+", pal, false);
        ly += 36;

        fb.draw_text(
            lx,
            ly + 5,
            &format!("Desktop Clock: {}", if settings.show_desktop_clock { "On" } else { "Off" }),
            pal.text,
            13,
            false,
        );
        fb.draw_button(l.clock_btn, "Toggle", pal, settings.show_desktop_clock);
        ly += 42;

        // Storage Info
        let st = vfs.storage_stats();
        fb.draw_text(lx, ly, "Storage Information", pal.text, 14, true);
        ly += 22;
        fb.draw_text(
            lx,
            ly,
            &format!("VFS Used: {} B ({} files, {} dirs)", st.vfs_used_bytes, st.file_count, st.dir_count),
            pal.muted_text,
            12,
            false,
        );
        ly += 18;
        fb.draw_text(
            lx,
            ly,
            &format!(
                "Host Disk: {} GB free / {} GB total",
                st.disk_free_bytes / (1024 * 1024 * 1024),
                st.disk_total_bytes / (1024 * 1024 * 1024)
            ),
            pal.muted_text,
            12,
            false,
        );

        fb.draw_button(l.save_btn, "Save & Persist", pal, true);

        // Right Panel: Capability Permissions
        fb.fill_rect(l.right_panel, pal.panel_bg);
        fb.stroke_rect(l.right_panel, pal.border, 1);
        let rx = l.right_panel.x + 12;
        fb.draw_text(rx, l.right_panel.y + 12, "Capability Permissions", pal.text, 15, true);

        for (i, cap) in reg.capabilities.iter().enumerate() {
            let cy = l.right_panel.y + 44 + (i as i32) * 44;
            fb.draw_text(rx, cy, &cap.name, pal.text, 13, true);
            fb.draw_text(rx, cy + 16, &cap.description, pal.muted_text, 11, false);
            let btn = cap_btn_rect(area, i);
            fb.draw_button(
                btn,
                if cap.enabled { "Enabled" } else { "Disabled" },
                pal,
                cap.enabled,
            );
        }

        fb.draw_text(area.x + 12, area.y + area.height - 22, &self.status, pal.muted_text, 12, false);
    }
}

struct SettingsLayout {
    left_panel: Rect,
    right_panel: Rect,
    theme_btn: Rect,
    font_dec: Rect,
    font_inc: Rect,
    status_bar_btn: Rect,
    scroll_dec: Rect,
    scroll_inc: Rect,
    clock_btn: Rect,
    save_btn: Rect,
}

fn settings_layout(area: Rect) -> SettingsLayout {
    let x = area.x + 10;
    let y = area.y + 10;
    let w = area.width - 20;
    let half = (w - 10) / 2;
    let left_panel = Rect { x, y, width: half, height: area.height - 44 };
    let right_panel = Rect { x: x + half + 10, y, width: w - half - 10, height: area.height - 44 };
    let bx = left_panel.x + left_panel.width - 130;

    SettingsLayout {
        left_panel,
        right_panel,
        theme_btn: Rect { x: bx, y: y + 42, width: 116, height: 26 },
        font_dec: Rect { x: bx, y: y + 78, width: 54, height: 26 },
        font_inc: Rect { x: bx + 62, y: y + 78, width: 54, height: 26 },
        status_bar_btn: Rect { x: bx, y: y + 114, width: 116, height: 26 },
        scroll_dec: Rect { x: bx, y: y + 150, width: 54, height: 26 },
        scroll_inc: Rect { x: bx + 62, y: y + 150, width: 54, height: 26 },
        clock_btn: Rect { x: bx, y: y + 186, width: 116, height: 26 },
        save_btn: Rect {
            x: left_panel.x + 12,
            y: left_panel.y + left_panel.height - 38,
            width: 150,
            height: 28,
        },
    }
}

fn cap_btn_rect(area: Rect, idx: usize) -> Rect {
    let l = settings_layout(area);
    Rect {
        x: l.right_panel.x + l.right_panel.width - 96,
        y: l.right_panel.y + 44 + (idx as i32) * 44,
        width: 84,
        height: 26,
    }
}
