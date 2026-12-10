//! Native Notifications Center application for MOSAIC OS.

use crate::core::notifications::{NotificationCenter, NotificationLevel, MAX_NOTIFICATIONS};
use crate::ui::framebuffer::{Framebuffer, Rect};
use crate::ui::theme::Palette;

pub struct NotificationsApp;

impl NotificationsApp {
    pub fn new() -> Self {
        Self
    }

    pub fn handle_click(&mut self, x: i32, y: i32, area: Rect, notifs: &mut NotificationCenter) {
        let test_btn = Rect {
            x: area.x + area.width - 246,
            y: area.y + 10,
            width: 112,
            height: 28,
        };
        let clear_btn = Rect {
            x: area.x + area.width - 126,
            y: area.y + 10,
            width: 114,
            height: 28,
        };
        if test_btn.contains(x, y) {
            notifs.push(
                "notification-service",
                "Service Event",
                "Manual test notification dispatched",
                NotificationLevel::Info,
            );
            return;
        }
        if clear_btn.contains(x, y) {
            notifs.dismiss_all();
            return;
        }

        let active_ids: Vec<u64> = notifs.active().iter().take(10).map(|n| n.id).collect();
        for (i, id) in active_ids.into_iter().enumerate() {
            let btn = dismiss_btn_rect(area, i);
            if btn.contains(x, y) {
                notifs.dismiss(id);
                return;
            }
        }
    }

    pub fn render(&self, fb: &mut Framebuffer, area: Rect, pal: &Palette, notifs: &NotificationCenter) {
        fb.fill_rect(area, pal.bg);

        let active = notifs.active();
        fb.draw_text(
            area.x + 12,
            area.y + 14,
            &format!(
                "Notifications ({} active, {}/{} stored)",
                active.len(),
                notifs.total_stored(),
                MAX_NOTIFICATIONS
            ),
            pal.text,
            15,
            true,
        );

        let test_btn = Rect {
            x: area.x + area.width - 246,
            y: area.y + 10,
            width: 112,
            height: 28,
        };
        let clear_btn = Rect {
            x: area.x + area.width - 126,
            y: area.y + 10,
            width: 114,
            height: 28,
        };
        fb.draw_button(test_btn, "Test Alert", pal, false);
        fb.draw_button(clear_btn, "Dismiss All", pal, false);

        if active.is_empty() {
            fb.draw_text(
                area.x + 20,
                area.y + 70,
                "No active notifications. System events from Files, Settings, and SysMon appear here.",
                pal.muted_text,
                13,
                false,
            );
            return;
        }

        for (i, notif) in active.iter().take(10).enumerate() {
            let card = Rect {
                x: area.x + 12,
                y: area.y + 48 + (i as i32) * 50,
                width: area.width - 24,
                height: 44,
            };
            fb.fill_rect(card, pal.panel_bg);
            fb.stroke_rect(card, pal.border, 1);

            let badge_color = match notif.level {
                NotificationLevel::Info => pal.accent,
                NotificationLevel::Success => pal.success,
                NotificationLevel::Warning => pal.danger,
            };
            fb.fill_rect(
                Rect {
                    x: card.x,
                    y: card.y,
                    width: 6,
                    height: card.height,
                },
                badge_color,
            );

            fb.draw_text_in(
                card.x + 14,
                card.y + 6,
                &format!("[{}] {}", notif.source_service, notif.title),
                pal.text,
                13,
                true,
                card,
            );
            fb.draw_text_in(
                card.x + 14,
                card.y + 24,
                &notif.body,
                pal.muted_text,
                12,
                false,
                card,
            );

            fb.draw_button(dismiss_btn_rect(area, i), "Dismiss", pal, false);
        }
    }
}

fn dismiss_btn_rect(area: Rect, idx: usize) -> Rect {
    Rect {
        x: area.x + area.width - 102,
        y: area.y + 56 + (idx as i32) * 50,
        width: 78,
        height: 28,
    }
}
