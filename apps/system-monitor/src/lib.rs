#![no_std]

extern crate alloc;

use alloc::format;
use mosaic_abi::{Canvas, InputEvent, MemoryStats, MosaicApp, OsError, Rect};
use mosaic_ui::{draw, theme};

pub struct SystemMonitorApp {
    pub stats: MemoryStats,
    pub timer_ticks: u64,
    running: bool,
}

impl SystemMonitorApp {
    pub const fn new() -> Self {
        Self {
            stats: MemoryStats {
                total_usable_bytes: 0,
                allocated_bytes: 0,
                free_bytes: 0,
                heap_used_bytes: 0,
                heap_total_bytes: 0,
            },
            timer_ticks: 0,
            running: false,
        }
    }

    pub fn update_metrics(&mut self, stats: MemoryStats, timer_ticks: u64) {
        self.stats = stats;
        self.timer_ticks = timer_ticks;
    }
}

impl MosaicApp for SystemMonitorApp {
    fn id(&self) -> &'static str {
        "org.mosaic.system-monitor"
    }

    fn title(&self) -> &'static str {
        "System Monitor"
    }

    fn required_capabilities(&self) -> &'static [&'static str] {
        &["timer.pit", "desktop.wm"]
    }

    fn on_start(&mut self) -> Result<(), OsError> {
        self.running = true;
        Ok(())
    }

    fn on_event(&mut self, _event: InputEvent) -> Result<(), OsError> {
        Ok(())
    }

    fn on_render(&mut self, canvas: &mut dyn Canvas, bounds: Rect) {
        let rt = mosaic_runtime::system_state();
        let stats = if rt.memory.total_usable_bytes > 0 {
            rt.memory
        } else {
            self.stats
        };
        let ticks = if rt.timer_ticks > 0 {
            rt.timer_ticks
        } else {
            self.timer_ticks
        };
        let svc_count = mosaic_runtime::service_snapshots().len();

        canvas.fill_rect(bounds, theme::SURFACE_DARK);

        let usable_mib = stats.total_usable_bytes / (1024 * 1024);
        let frame_kib = stats.allocated_bytes / 1024;
        let heap_used_kib = stats.heap_used_bytes / 1024;
        let heap_total_kib = stats.heap_total_bytes / 1024;

        let x = bounds.x + 12;
        let mut y = bounds.y + 12;
        draw::draw_text(canvas, x, y, "Live Kernel Metrics (Real Counters)", theme::ACCENT_TEAL);
        y += 18;
        draw::draw_text(
            canvas,
            x,
            y,
            &format!("Usable Physical RAM : {} MiB", usable_mib),
            theme::TEXT_PRIMARY,
        );
        y += 14;
        draw::draw_text(
            canvas,
            x,
            y,
            &format!("Allocated Frames    : {} KiB", frame_kib),
            theme::TEXT_PRIMARY,
        );
        y += 14;
        draw::draw_text(
            canvas,
            x,
            y,
            &format!("Kernel Heap         : {} / {} KiB", heap_used_kib, heap_total_kib),
            theme::TEXT_PRIMARY,
        );
        y += 14;
        draw::draw_text(
            canvas,
            x,
            y,
            &format!("PIT Timer Ticks     : {}", ticks),
            theme::TEXT_PRIMARY,
        );
        y += 14;
        draw::draw_text(
            canvas,
            x,
            y,
            &format!("Active Services     : {}", svc_count),
            theme::TEXT_PRIMARY,
        );
        y += 20;

        // Heap usage bar
        let bar_w = bounds.width.saturating_sub(24).min(240);
        let bar_rect = Rect {
            x,
            y,
            width: bar_w,
            height: 12,
        };
        canvas.fill_rect(bar_rect, theme::SURFACE_PANEL);
        if stats.heap_total_bytes > 0 {
            let filled = ((stats.heap_used_bytes * bar_w as u64)
                / stats.heap_total_bytes) as u32;
            canvas.fill_rect(
                Rect {
                    x,
                    y,
                    width: filled.min(bar_w),
                    height: 12,
                },
                theme::ACCENT_TEAL,
            );
        }
        draw::draw_border(canvas, bar_rect, theme::BORDER_SUBTLE);
    }

    fn on_stop(&mut self) {
        self.running = false;
    }
}
