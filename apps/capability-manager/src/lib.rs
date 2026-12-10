#![no_std]

extern crate alloc;

use mosaic_abi::{Canvas, InputEvent, KeyState, MosaicApp, OsError, Rect};
use mosaic_drivers::input::{decode_extended_arrow, ExtendedKey};
use mosaic_ui::{draw, theme};

struct CapEntry {
    id: &'static str,
    enabled: bool,
}

pub struct CapabilityManagerApp {
    caps: [CapEntry; 5],
    selected: usize,
    running: bool,
}

impl CapabilityManagerApp {
    pub const fn new() -> Self {
        Self {
            caps: [
                CapEntry { id: "serial.log", enabled: true },
                CapEntry { id: "gfx.framebuffer", enabled: true },
                CapEntry { id: "input.ps2", enabled: true },
                CapEntry { id: "desktop.wm", enabled: true },
                CapEntry { id: "timer.pit", enabled: true },
            ],
            selected: 0,
            running: false,
        }
    }
}

impl MosaicApp for CapabilityManagerApp {
    fn id(&self) -> &'static str {
        "org.mosaic.capability-manager"
    }

    fn title(&self) -> &'static str {
        "Capabilities"
    }

    fn required_capabilities(&self) -> &'static [&'static str] {
        &["desktop.wm"]
    }

    fn on_start(&mut self) -> Result<(), OsError> {
        self.running = true;
        Ok(())
    }

    fn on_event(&mut self, event: InputEvent) -> Result<(), OsError> {
        if let InputEvent::Key(k) = event {
            if k.state == KeyState::Pressed {
                if let Some(arrow) = decode_extended_arrow(k.scancode) {
                    match arrow {
                        ExtendedKey::Up => self.selected = self.selected.saturating_sub(1),
                        ExtendedKey::Down => {
                            if self.selected + 1 < self.caps.len() {
                                self.selected += 1;
                            }
                        }
                        _ => {}
                    }
                } else if k.character == Some(' ') || k.character == Some('\n') {
                    self.caps[self.selected].enabled = !self.caps[self.selected].enabled;
                }
            }
        }
        Ok(())
    }

    fn on_render(&mut self, canvas: &mut dyn Canvas, bounds: Rect) {
        canvas.fill_rect(bounds, theme::SURFACE_DARK);
        draw::draw_text(
            canvas,
            bounds.x + 12,
            bounds.y + 10,
            "Logical Capabilities (Space = Toggle)",
            theme::ACCENT_TEAL,
        );

        let mut y = bounds.y + 30;
        for (i, cap) in self.caps.iter().enumerate() {
            let row = Rect {
                x: bounds.x + 8,
                y,
                width: bounds.width.saturating_sub(16),
                height: 18,
            };
            if i == self.selected {
                canvas.fill_rect(row, theme::SURFACE_ELEVATED);
                draw::draw_border(canvas, row, theme::ACCENT_TEAL);
            }
            let (status, color) = if cap.enabled {
                ("[ON] ", theme::STATUS_OK)
            } else {
                ("[OFF]", theme::STATUS_WARN)
            };
            draw::draw_text(canvas, row.x + 6, y + 5, status, color);
            draw::draw_text(canvas, row.x + 54, y + 5, cap.id, theme::TEXT_PRIMARY);
            y += 22;
        }

        let cap_summaries = mosaic_capabilities::CAPABILITY_REGISTRY.lock().summaries();
        if !cap_summaries.is_empty() {
            let mut cy = y + 6;
            for cs in cap_summaries.iter().take(2) {
                draw::draw_text(
                    canvas,
                    bounds.x + 12,
                    cy,
                    &alloc::format!("{} [{:?}] runs={} denied={}", cs.id, cs.lifecycle, cs.run_count, cs.denied_count),
                    theme::TEXT_MUTED,
                );
                cy += 14;
            }
        }

        let svc_count = mosaic_runtime::service_snapshots().len();
        if svc_count > 0 {
            draw::draw_text(
                canvas,
                bounds.x + 12,
                bounds.y + bounds.height as i32 - 20,
                "Runtime services online (mosaic.*)",
                theme::TEXT_MUTED,
            );
        }
    }

    fn on_stop(&mut self) {
        self.running = false;
    }
}
