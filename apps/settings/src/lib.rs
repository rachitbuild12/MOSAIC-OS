#![no_std]

extern crate alloc;

use alloc::format;
use mosaic_abi::{Canvas, InputEvent, MosaicApp, OsError, Rect, Widget};
use mosaic_runtime;
use mosaic_ui::widgets::{StatusBar, TabBar};
use mosaic_ui::{draw, layout, theme};

pub struct SettingsApp {
    tabs: TabBar,
    status: StatusBar,
    running: bool,
}

impl SettingsApp {
    pub fn new() -> Self {
        Self {
            tabs: TabBar::new(alloc::vec!["System", "Services"]),
            status: StatusBar::new("Monolithic Ring-0", "Settings"),
            running: false,
        }
    }
}

impl MosaicApp for SettingsApp {
    fn id(&self) -> &'static str {
        "org.mosaic.settings"
    }

    fn title(&self) -> &'static str {
        "Settings"
    }

    fn required_capabilities(&self) -> &'static [&'static str] {
        &["desktop.wm"]
    }

    fn on_start(&mut self) -> Result<(), OsError> {
        self.running = true;
        Ok(())
    }

    fn on_event(&mut self, event: InputEvent) -> Result<(), OsError> {
        let _ = self.tabs.handle_event(event);
        Ok(())
    }

    fn on_render(&mut self, canvas: &mut dyn Canvas, bounds: Rect) {
        let (top, rest) = layout::split_top(bounds, 28);
        let (body, bottom) = layout::split_bottom(rest, 22);

        self.tabs.render(canvas, top);
        canvas.fill_rect(body, theme::SURFACE_DARK);

        let x = body.x + 12;
        let mut y = body.y + 10;

        if self.tabs.active == 0 {
            let st = mosaic_runtime::system_state();
            draw::draw_text(canvas, x, y, "MOSAIC OS System Configuration", theme::ACCENT_TEAL);
            y += 18;
            draw::draw_text(canvas, x, y, "Theme       : Graphite / Teal", theme::TEXT_PRIMARY);
            y += 14;
            draw::draw_text(
                canvas,
                x,
                y,
                &format!("Storage     : {}", if st.disk_attached { "ATA FAT Mounted" } else { "No Disk" }),
                theme::TEXT_PRIMARY,
            );
            y += 14;
            draw::draw_text(
                canvas,
                x,
                y,
                &format!("Uptime      : {} s ({} ticks)", st.timer_ticks / 100, st.timer_ticks),
                theme::TEXT_PRIMARY,
            );
        } else {
            draw::draw_text(canvas, x, y, "Registered Kernel Services:", theme::ACCENT_TEAL);
            y += 16;
            for snap in mosaic_runtime::service_snapshots() {
                draw::draw_text(
                    canvas,
                    x,
                    y,
                    &format!(
                        "{} v{}.{} [{:?}] q={}",
                        snap.meta.id,
                        snap.meta.contract_version.0,
                        snap.meta.contract_version.1,
                        snap.meta.status,
                        snap.queued
                    ),
                    theme::TEXT_PRIMARY,
                );
                y += 14;
            }
        }

        self.status.render(canvas, bottom);
    }

    fn on_stop(&mut self) {
        self.running = false;
    }
}
