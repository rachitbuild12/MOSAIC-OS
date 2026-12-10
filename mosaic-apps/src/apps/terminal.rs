//! Native Terminal application with genuine command parser & kernel/VFS/service execution.

use crate::core::kernel::{allocator_stats, format_uptime, memory_info, system_info, uptime_ms};
use crate::core::notifications::{NotificationCenter, NotificationLevel};
use crate::core::services::{ServiceState, SystemRegistry};
use crate::core::vfs::Vfs;
use crate::ui::framebuffer::{Framebuffer, Rect};
use crate::ui::theme::Palette;

pub const MAX_TERMINAL_LINES: usize = 200;

pub struct TerminalApp {
    pub cwd: String,
    pub input: String,
    pub output_lines: Vec<String>,
}

impl TerminalApp {
    pub fn new() -> Self {
        Self {
            cwd: "/".to_string(),
            input: String::new(),
            output_lines: vec![
                "MOSAIC OS Native Terminal v1.0".to_string(),
                "Type 'help' for available commands.".to_string(),
            ],
        }
    }

    pub fn push_line(&mut self, line: impl Into<String>) {
        self.output_lines.push(line.into());
        if self.output_lines.len() > MAX_TERMINAL_LINES {
            let excess = self.output_lines.len() - MAX_TERMINAL_LINES;
            self.output_lines.drain(0..excess);
        }
    }

    pub fn execute_line(
        &mut self,
        line: &str,
        vfs: &Vfs,
        reg: &mut SystemRegistry,
        notifs: &mut NotificationCenter,
    ) {
        let prompt = format!("mosaic:{}> {}", self.cwd, line);
        self.push_line(prompt);

        let args = parse_command_args(line);
        if args.is_empty() {
            return;
        }
        let cmd = args[0].as_str();
        let rest = &args[1..];

        match cmd {
            "help" => {
                self.push_line("Commands: help, clear, sysinfo, memory, uptime, apps, services,");
                self.push_line("  capabilities, capability inspect|enable|disable <name>,");
                self.push_line("  ls [path], cd <path>, pwd, cat <file>");
            }
            "clear" => {
                self.output_lines.clear();
            }
            "sysinfo" => {
                let info = system_info();
                self.push_line(format!("Host: {}  Arch: {}  CPUs: {}", info.hostname, info.os_arch, info.processor_count));
                self.push_line(format!("Uptime: {}", format_uptime(info.uptime_ms)));
                self.push_line(format!(
                    "Physical RAM: {} MB / {} MB ({}% load)",
                    (info.memory.total_physical_bytes - info.memory.available_physical_bytes) / (1024 * 1024),
                    info.memory.total_physical_bytes / (1024 * 1024),
                    info.memory.memory_load_percent
                ));
            }
            "memory" => {
                let mem = memory_info();
                let alloc = allocator_stats();
                self.push_line(format!(
                    "Page Size: {} B | Frames: {} avail / {} total",
                    mem.page_size_bytes, mem.available_frames, mem.total_frames
                ));
                self.push_line(format!(
                    "MOSAIC Allocator: {} allocs, {} frees, {} B live, {} B peak",
                    alloc.allocations, alloc.deallocations, alloc.live_bytes, alloc.peak_bytes
                ));
            }
            "uptime" => {
                let ms = uptime_ms();
                self.push_line(format!("System Uptime: {} ({} ms)", format_uptime(ms), ms));
            }
            "apps" => {
                for app in &reg.apps {
                    self.push_line(format!("  {} ({}) - {}", app.name, app.id, app.description));
                }
            }
            "services" => {
                for svc in &reg.services {
                    let st = match svc.state {
                        ServiceState::Running => "RUNNING",
                        ServiceState::Stopped => "STOPPED",
                    };
                    self.push_line(format!("  [{}] {} - {}", st, svc.name, svc.description));
                }
            }
            "capabilities" => {
                for cap in &reg.capabilities {
                    let st = if cap.enabled { "ENABLED" } else { "DISABLED" };
                    self.push_line(format!("  [{}] {} ({})", st, cap.name, cap.scope));
                }
            }
            "capability" => self.exec_capability(rest, reg, notifs),
            "pwd" => {
                self.push_line(self.cwd.clone());
            }
            "ls" => {
                if !reg.is_capability_enabled("vfs.read") {
                    self.push_line("Error: capability 'vfs.read' is disabled");
                    return;
                }
                let target = rest.first().map(|s| s.as_str()).unwrap_or(".");
                match vfs.normalize_vfs_path(&self.cwd, target).and_then(|p| vfs.list_dir(&p)) {
                    Ok(entries) => {
                        if entries.is_empty() {
                            self.push_line("(empty)");
                        } else {
                            for e in entries {
                                let kind = if e.is_dir { "<DIR>" } else { "     " };
                                self.push_line(format!("  {} {:>8} B  {}", kind, e.size_bytes, e.name));
                            }
                        }
                    }
                    Err(e) => self.push_line(format!("ls error: {}", e)),
                }
            }
            "cd" => {
                let target = rest.first().map(|s| s.as_str()).unwrap_or("/");
                match vfs.normalize_vfs_path(&self.cwd, target) {
                    Ok(norm) if vfs.is_dir(&norm) => {
                        self.cwd = norm;
                    }
                    Ok(norm) => self.push_line(format!("cd: not a directory: {}", norm)),
                    Err(e) => self.push_line(format!("cd error: {}", e)),
                }
            }
            "cat" => {
                if !reg.is_capability_enabled("vfs.read") {
                    self.push_line("Error: capability 'vfs.read' is disabled");
                    return;
                }
                let Some(file) = rest.first() else {
                    self.push_line("Usage: cat <file>");
                    return;
                };
                match vfs.normalize_vfs_path(&self.cwd, file).and_then(|p| vfs.read_file(&p)) {
                    Ok(content) => {
                        for l in content.lines().take(40) {
                            self.push_line(l.to_string());
                        }
                    }
                    Err(e) => self.push_line(format!("cat error: {}", e)),
                }
            }
            other => {
                self.push_line(format!("Unknown command '{}'. Type 'help' for a list.", other));
            }
        }
    }

    fn exec_capability(
        &mut self,
        args: &[String],
        reg: &mut SystemRegistry,
        notifs: &mut NotificationCenter,
    ) {
        if args.len() < 2 {
            self.push_line("Usage: capability inspect|enable|disable <name>");
            return;
        }
        let sub = args[0].as_str();
        let name = args[1].as_str();
        match sub {
            "inspect" => {
                if let Some(cap) = reg.inspect_capability(name) {
                    self.push_line(format!(
                        "{}: enabled={}, scope={}, desc={}",
                        cap.name, cap.enabled, cap.scope, cap.description
                    ));
                } else {
                    self.push_line(format!("Unknown capability: {}", name));
                }
            }
            "enable" | "disable" => {
                let enable = sub == "enable";
                match reg.set_capability(name, enable) {
                    Ok(()) => {
                        self.push_line(format!("Capability '{}' set to {}", name, enable));
                        notifs.push(
                            "terminal-service",
                            "Capability Updated",
                            &format!("{} -> {}", name, if enable { "enabled" } else { "disabled" }),
                            NotificationLevel::Info,
                        );
                    }
                    Err(e) => self.push_line(e),
                }
            }
            _ => self.push_line("Usage: capability inspect|enable|disable <name>"),
        }
    }

    pub fn handle_char(&mut self, ch: char) {
        if !ch.is_control() && self.input.len() < 200 {
            self.input.push(ch);
        }
    }

    pub fn handle_backspace(&mut self) {
        self.input.pop();
    }

    pub fn handle_enter(
        &mut self,
        vfs: &Vfs,
        reg: &mut SystemRegistry,
        notifs: &mut NotificationCenter,
    ) {
        let cmd = std::mem::take(&mut self.input);
        self.execute_line(&cmd, vfs, reg, notifs);
    }

    pub fn render(&self, fb: &mut Framebuffer, area: Rect, pal: &Palette) {
        fb.fill_rect(area, pal.terminal_bg);
        fb.stroke_rect(area, pal.border, 1);

        let line_h = 18;
        let max_rows = ((area.height - 46) / line_h).max(1) as usize;
        let start = self.output_lines.len().saturating_sub(max_rows);
        let mut y = area.y + 10;

        for line in &self.output_lines[start..] {
            fb.draw_text_in(area.x + 12, y, line, pal.terminal_fg, 13, false, area);
            y += line_h;
        }

        // Prompt bar
        let prompt_rect = Rect {
            x: area.x + 8,
            y: area.y + area.height - 34,
            width: area.width - 16,
            height: 26,
        };
        fb.fill_rect(prompt_rect, pal.panel_bg);
        fb.stroke_rect(prompt_rect, pal.accent, 1);
        let prompt_str = format!("mosaic:{}> {}|", self.cwd, self.input);
        fb.draw_text_in(
            prompt_rect.x + 8,
            prompt_rect.y + 6,
            &prompt_str,
            pal.text,
            13,
            false,
            prompt_rect,
        );
    }
}

pub fn parse_command_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes: Option<char> = None;

    for ch in input.trim().chars() {
        match (in_quotes, ch) {
            (Some(q), c) if c == q => {
                in_quotes = None;
            }
            (Some(_), c) => {
                cur.push(c);
            }
            (None, '"' | '\'') => {
                in_quotes = Some(ch);
            }
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            (None, c) => {
                cur.push(c);
            }
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}
