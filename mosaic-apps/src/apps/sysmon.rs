//! Native System Monitor application for MOSAIC OS.
//! Displays genuine kernel memory/frame counts, allocator stats, uptime,
//! storage usage, registered apps/services/capabilities, and diagnostics.

use crate::core::kernel::{allocator_stats, format_uptime, system_info};
use crate::core::notifications::{NotificationCenter, NotificationLevel};
use crate::core::services::{ServiceState, SystemRegistry};
use crate::core::vfs::Vfs;
use crate::ui::framebuffer::{Framebuffer, Rect};
use crate::ui::theme::Palette;

pub struct SystemMonitorApp {
    pub last_diagnostic: String,
}

impl SystemMonitorApp {
    pub fn new() -> Self {
        Self {
            last_diagnostic: "Diagnostics: Ready (click 'Run Diagnostics' to verify)".to_string(),
        }
    }

    pub fn run_diagnostics(
        &mut self,
        vfs: &Vfs,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
    ) {
        if !reg.is_capability_enabled("sys.diagnostics") {
            self.last_diagnostic = "Diagnostics blocked: 'sys.diagnostics' disabled".to_string();
            return;
        }
        let info = system_info();
        let st = vfs.storage_stats();
        let running = reg
            .services
            .iter()
            .filter(|s| s.state == ServiceState::Running)
            .count();

        let summary = format!(
            "OK: {} avail frames, {}/{} services running, {} VFS files",
            info.memory.available_frames, running, reg.services.len(), st.file_count
        );
        self.last_diagnostic = summary.clone();
        notifs.push(
            "sysmon-service",
            "System Diagnostics Complete",
            &summary,
            NotificationLevel::Info,
        );
    }

    pub fn handle_click(
        &mut self,
        x: i32,
        y: i32,
        area: Rect,
        vfs: &Vfs,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
    ) {
        let diag_btn = Rect {
            x: area.x + area.width - 166,
            y: area.y + 10,
            width: 154,
            height: 28,
        };
        if diag_btn.contains(x, y) {
            self.run_diagnostics(vfs, reg, notifs);
        }
    }

    pub fn render(
        &self,
        fb: &mut Framebuffer,
        area: Rect,
        pal: &Palette,
        vfs: &Vfs,
        reg: &SystemRegistry,
    ) {
        fb.fill_rect(area, pal.bg);

        let info = system_info();
        let alloc = allocator_stats();
        let st = vfs.storage_stats();

        fb.draw_text(area.x + 12, area.y + 14, "System Monitor (Live Kernel & Service Data)", pal.text, 15, true);
        let diag_btn = Rect {
            x: area.x + area.width - 166,
            y: area.y + 10,
            width: 154,
            height: 28,
        };
        fb.draw_button(diag_btn, "Run Diagnostics", pal, true);

        let col_w = (area.width - 30) / 2;
        let left = Rect {
            x: area.x + 10,
            y: area.y + 46,
            width: col_w,
            height: area.height - 84,
        };
        let right = Rect {
            x: left.x + col_w + 10,
            y: area.y + 46,
            width: area.width - 30 - col_w,
            height: area.height - 84,
        };

        // Left: Kernel, Physical Frames, Allocator, Storage
        fb.fill_rect(left, pal.panel_bg);
        fb.stroke_rect(left, pal.border, 1);
        let lx = left.x + 12;
        let mut ly = left.y + 12;

        fb.draw_text_in(lx, ly, "Kernel & Hardware", pal.accent, 14, true, left);
        ly += 22;
        fb.draw_text_in(lx, ly, &format!("Host: {} ({})", info.hostname, info.os_arch), pal.text, 13, false, left);
        ly += 18;
        fb.draw_text_in(lx, ly, &format!("Logical CPUs: {}", info.processor_count), pal.text, 13, false, left);
        ly += 18;
        fb.draw_text_in(lx, ly, &format!("Uptime: {}", format_uptime(info.uptime_ms)), pal.text, 13, false, left);
        ly += 26;

        fb.draw_text_in(lx, ly, "Physical Memory & Frame Counts", pal.accent, 14, true, left);
        ly += 22;
        fb.draw_text_in(lx, ly, &format!("Page Size: {} bytes", info.memory.page_size_bytes), pal.text, 13, false, left);
        ly += 18;
        fb.draw_text_in(
            lx,
            ly,
            &format!("Frames: {} avail / {} total", info.memory.available_frames, info.memory.total_frames),
            pal.text,
            13,
            false,
            left,
        );
        ly += 18;
        fb.draw_text_in(
            lx,
            ly,
            &format!(
                "RAM: {} MB free / {} MB total ({}% load)",
                info.memory.available_physical_bytes / (1024 * 1024),
                info.memory.total_physical_bytes / (1024 * 1024),
                info.memory.memory_load_percent
            ),
            pal.text,
            13,
            false,
            left,
        );
        ly += 26;

        fb.draw_text_in(lx, ly, "MOSAIC Allocator Statistics", pal.accent, 14, true, left);
        ly += 22;
        fb.draw_text_in(
            lx,
            ly,
            &format!("Allocs: {}  Frees: {}", alloc.allocations, alloc.deallocations),
            pal.text,
            13,
            false,
            left,
        );
        ly += 18;
        fb.draw_text_in(
            lx,
            ly,
            &format!("Live: {} B  Peak: {} B", alloc.live_bytes, alloc.peak_bytes),
            pal.text,
            13,
            false,
            left,
        );
        ly += 26;

        fb.draw_text_in(lx, ly, "Storage Usage", pal.accent, 14, true, left);
        ly += 22;
        fb.draw_text_in(
            lx,
            ly,
            &format!("VFS: {} B ({} files, {} dirs)", st.vfs_used_bytes, st.file_count, st.dir_count),
            pal.text,
            13,
            false,
            left,
        );
        ly += 18;
        fb.draw_text_in(
            lx,
            ly,
            &format!(
                "Disk: {} GB free / {} GB total",
                st.disk_free_bytes / (1024 * 1024 * 1024),
                st.disk_total_bytes / (1024 * 1024 * 1024)
            ),
            pal.text,
            13,
            false,
            left,
        );

        // Right: Registered Apps, Services, Capabilities
        fb.fill_rect(right, pal.panel_bg);
        fb.stroke_rect(right, pal.border, 1);
        let rx = right.x + 12;
        let mut ry = right.y + 12;

        fb.draw_text_in(rx, ry, &format!("Registered Apps ({})", reg.apps.len()), pal.accent, 14, true, right);
        ry += 20;
        let app_names: Vec<&str> = reg.apps.iter().map(|a| a.name.as_str()).collect();
        fb.draw_text_in(rx, ry, &app_names.join(", "), pal.text, 12, false, right);
        ry += 26;

        fb.draw_text_in(rx, ry, &format!("Registered Services ({})", reg.services.len()), pal.accent, 14, true, right);
        ry += 20;
        for svc in &reg.services {
            let st_txt = if svc.state == ServiceState::Running { "RUN" } else { "STOP" };
            fb.draw_text_in(rx, ry, &format!("[{}] {}", st_txt, svc.name), pal.text, 12, false, right);
            ry += 17;
        }
        ry += 10;

        fb.draw_text_in(
            rx,
            ry,
            &format!("Installed Capabilities ({})", reg.capabilities.len()),
            pal.accent,
            14,
            true,
            right,
        );
        ry += 20;
        for cap in &reg.capabilities {
            let st_txt = if cap.enabled { "ON " } else { "OFF" };
            fb.draw_text_in(rx, ry, &format!("[{}] {}", st_txt, cap.name), pal.text, 12, false, right);
            ry += 17;
        }

        fb.draw_text(area.x + 12, area.y + area.height - 22, &self.last_diagnostic, pal.muted_text, 12, false);
    }
}
