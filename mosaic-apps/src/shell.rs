//! MOSAIC OS Desktop Shell integrating all native utilities, Profiles, Command Palette & Network Guard.

use crate::apps::files::FilesApp;
use crate::apps::notifications::NotificationsApp;
use crate::apps::settings::{ControlTab, SettingsApp};
use crate::apps::slides::SlidesApp;
use crate::apps::sysmon::SystemMonitorApp;
use crate::apps::terminal::TerminalApp;
use crate::core::kernel::{format_uptime, uptime_ms};
use crate::core::netguard::NetworkGuard;
use crate::core::notifications::{NotificationCenter, NotificationLevel};
use crate::core::services::SystemRegistry;
use crate::core::settings::{Settings, SettingsStore};
use crate::core::vfs::Vfs;
use crate::ui::framebuffer::{Framebuffer, Rect};
use crate::ui::theme::Palette;

pub const TASKBAR_H: i32 = 38;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveApp {
    Files,
    Terminal,
    Settings,
    SysMon,
    Notifications,
    Slides,
}

pub struct DesktopShell {
    pub vfs: Vfs,
    pub registry: SystemRegistry,
    pub settings: Settings,
    pub settings_store: SettingsStore,
    pub notifications: NotificationCenter,
    pub netguard: NetworkGuard,
    pub active_app: ActiveApp,
    pub palette_open: bool,
    pub palette_query: String,
    pub files_app: FilesApp,
    pub terminal_app: TerminalApp,
    pub settings_app: SettingsApp,
    pub sysmon_app: SystemMonitorApp,
    pub notifications_app: NotificationsApp,
    pub slides_app: SlidesApp,
}

impl DesktopShell {
    pub fn new(vfs: Vfs, settings_store: SettingsStore) -> Self {
        let settings = settings_store.load();
        let registry = SystemRegistry::new();
        let mut notifications = NotificationCenter::new();
        notifications.push(
            "vfs-service",
            "MOSAIC OS Ready",
            "Your system. Your rules. Your capabilities.",
            NotificationLevel::Info,
        );

        let files_app = FilesApp::new(&vfs);
        let slides_app = SlidesApp::new(&vfs);

        Self {
            vfs,
            registry,
            settings,
            settings_store,
            notifications,
            netguard: NetworkGuard::new(),
            active_app: ActiveApp::Files,
            palette_open: false,
            palette_query: String::new(),
            files_app,
            terminal_app: TerminalApp::new(),
            settings_app: SettingsApp::new(),
            sysmon_app: SystemMonitorApp::new(),
            notifications_app: NotificationsApp::new(),
            slides_app,
        }
    }

    fn content_area(&self, width: i32, height: i32) -> Rect {
        Rect {
            x: 0,
            y: TASKBAR_H,
            width,
            height: (height - TASKBAR_H).max(120),
        }
    }

    pub fn toggle_command_palette(&mut self) {
        self.palette_open = !self.palette_open;
        if !self.palette_open {
            self.palette_query.clear();
        }
    }

    pub fn palette_actions(&self) -> Vec<(&'static str, &'static str)> {
        let all = [
            ("open:files", "Open Files Manager"),
            ("open:terminal", "Open Terminal"),
            ("open:settings", "Open Control Center (Settings)"),
            ("open:netguard", "Open Network Guard"),
            ("open:sysmon", "Open System Monitor"),
            ("open:notif", "Open Notifications"),
            ("open:slides", "Open Slides"),
            ("action:profile", "Switch User Profile"),
            ("action:theme", "Switch Desktop Theme"),
            ("action:diag", "Run System Diagnostics"),
        ];
        let q = self.palette_query.trim().to_ascii_lowercase();
        all.into_iter()
            .filter(|(_, label)| q.is_empty() || label.to_ascii_lowercase().contains(&q))
            .collect()
    }

    pub fn run_palette_action(&mut self, id: &str) {
        self.palette_open = false;
        self.palette_query.clear();
        match id {
            "open:files" => {
                self.active_app = ActiveApp::Files;
                self.files_app.refresh(&self.vfs);
            }
            "open:terminal" => self.active_app = ActiveApp::Terminal,
            "open:settings" => {
                self.active_app = ActiveApp::Settings;
                self.settings_app.active_tab = ControlTab::General;
            }
            "open:netguard" => {
                self.active_app = ActiveApp::Settings;
                self.settings_app.active_tab = ControlTab::NetworkGuard;
            }
            "open:sysmon" => self.active_app = ActiveApp::SysMon,
            "open:notif" => self.active_app = ActiveApp::Notifications,
            "open:slides" => self.active_app = ActiveApp::Slides,
            "action:profile" => {
                self.settings.profile = self.settings.profile.next();
                self.settings_app.save_settings(
                    &self.settings,
                    &self.settings_store,
                    &self.registry,
                    &mut self.notifications,
                );
            }
            "action:theme" => {
                self.settings.theme = self.settings.theme.next();
                self.settings_app.save_settings(
                    &self.settings,
                    &self.settings_store,
                    &self.registry,
                    &mut self.notifications,
                );
            }
            "action:diag" => {
                self.active_app = ActiveApp::SysMon;
                self.sysmon_app
                    .run_diagnostics(&self.vfs, &self.registry, &mut self.notifications);
            }
            _ => {}
        }
    }

    pub fn handle_click(&mut self, x: i32, y: i32, width: i32, height: i32) {
        if self.palette_open {
            let p_rect = palette_rect(width, height);
            if p_rect.contains(x, y) {
                let row = ((y - p_rect.y - 46) / 26).max(0) as usize;
                let actions = self.palette_actions();
                if let Some((id, _)) = actions.get(row) {
                    self.run_palette_action(id);
                }
                return;
            } else {
                self.palette_open = false;
                self.palette_query.clear();
            }
        }

        if y < TASKBAR_H {
            for (i, app) in all_apps().iter().enumerate() {
                if taskbar_btn_rect(i).contains(x, y) {
                    self.active_app = *app;
                    if *app == ActiveApp::Files {
                        self.files_app.refresh(&self.vfs);
                    }
                    return;
                }
            }
            if cmd_btn_rect().contains(x, y) {
                self.toggle_command_palette();
            }
            return;
        }

        let area = self.content_area(width, height);
        match self.active_app {
            ActiveApp::Files => {
                self.files_app.handle_click(
                    x,
                    y,
                    area,
                    &self.vfs,
                    &self.registry,
                    &mut self.notifications,
                );
            }
            ActiveApp::Terminal => {}
            ActiveApp::Settings => {
                self.settings_app.handle_click(
                    x,
                    y,
                    area,
                    &mut self.settings,
                    &self.settings_store,
                    &mut self.registry,
                    &mut self.notifications,
                    &mut self.netguard,
                );
            }
            ActiveApp::SysMon => {
                self.sysmon_app
                    .handle_click(x, y, area, &self.vfs, &self.registry, &mut self.notifications);
            }
            ActiveApp::Notifications => {
                self.notifications_app
                    .handle_click(x, y, area, &mut self.notifications);
            }
            ActiveApp::Slides => {
                self.slides_app.handle_click(x, y, area);
            }
        }
    }

    pub fn handle_char(&mut self, ch: char) {
        if self.palette_open {
            if !ch.is_control() && self.palette_query.len() < 40 {
                self.palette_query.push(ch);
            }
            return;
        }
        match self.active_app {
            ActiveApp::Files => self.files_app.handle_char(ch),
            ActiveApp::Terminal => self.terminal_app.handle_char(ch),
            _ => {}
        }
    }

    pub fn handle_backspace(&mut self) {
        if self.palette_open {
            self.palette_query.pop();
            return;
        }
        match self.active_app {
            ActiveApp::Files => self.files_app.handle_backspace(),
            ActiveApp::Terminal => self.terminal_app.handle_backspace(),
            _ => {}
        }
    }

    pub fn handle_enter(&mut self) {
        if self.palette_open {
            let actions = self.palette_actions();
            if let Some((id, _)) = actions.first() {
                self.run_palette_action(id);
            }
            return;
        }
        match self.active_app {
            ActiveApp::Terminal => {
                self.terminal_app
                    .handle_enter(&self.vfs, &mut self.registry, &mut self.notifications);
            }
            ActiveApp::Files => {
                if self.files_app.focused == crate::apps::files::FilesField::SearchInput {
                    self.files_app.run_search(&self.vfs);
                }
            }
            _ => {}
        }
    }

    pub fn handle_left(&mut self) {
        if self.active_app == ActiveApp::Slides {
            self.slides_app.prev();
        }
    }

    pub fn handle_right(&mut self) {
        if self.active_app == ActiveApp::Slides {
            self.slides_app.next();
        }
    }

    pub fn render(&self, fb: &mut Framebuffer) {
        let w = fb.width as i32;
        let h = fb.height as i32;
        let pal = Palette::from_theme(self.settings.theme);

        // Taskbar
        fb.fill_rect(
            Rect {
                x: 0,
                y: 0,
                width: w,
                height: TASKBAR_H,
            },
            pal.taskbar_bg,
        );

        let unread = self.notifications.active_count();
        for (i, app) in all_apps().iter().enumerate() {
            let rect = taskbar_btn_rect(i);
            let label = match app {
                ActiveApp::Files => "Files".to_string(),
                ActiveApp::Terminal => "Terminal".to_string(),
                ActiveApp::Settings => "Control".to_string(),
                ActiveApp::SysMon => "SysMon".to_string(),
                ActiveApp::Notifications => {
                    if unread > 0 {
                        format!("Notif({})", unread)
                    } else {
                        "Notif".to_string()
                    }
                }
                ActiveApp::Slides => "Slides".to_string(),
            };
            fb.draw_button(rect, &label, &pal, self.active_app == *app);
        }

        fb.draw_button(cmd_btn_rect(), "Cmd", &pal, self.palette_open);

        if self.settings.show_desktop_clock {
            let status = format!(
                "{} | Up: {}",
                self.settings.profile.as_str(),
                format_uptime(uptime_ms())
            );
            fb.draw_text(w - 220, 12, &status, 0xFFE2E8F0, 12, false);
        }

        let area = self.content_area(w, h);
        match self.active_app {
            ActiveApp::Files => self.files_app.render(fb, area, &pal, &self.vfs),
            ActiveApp::Terminal => self.terminal_app.render(fb, area, &pal),
            ActiveApp::Settings => self.settings_app.render(
                fb,
                area,
                &pal,
                &self.settings,
                &self.vfs,
                &self.registry,
                &self.netguard,
            ),
            ActiveApp::SysMon => {
                self.sysmon_app
                    .render(fb, area, &pal, &self.vfs, &self.registry);
            }
            ActiveApp::Notifications => {
                self.notifications_app
                    .render(fb, area, &pal, &self.notifications);
            }
            ActiveApp::Slides => self.slides_app.render(fb, area, &pal),
        }

        if self.palette_open {
            let p_rect = palette_rect(w, h);
            fb.fill_rect(p_rect, pal.panel_bg);
            fb.stroke_rect(p_rect, pal.accent, 2);
            let input_rect = Rect {
                x: p_rect.x + 10,
                y: p_rect.y + 10,
                width: p_rect.width - 20,
                height: 28,
            };
            fb.draw_input(
                input_rect,
                &self.palette_query,
                "Command Palette: type to filter...",
                true,
                &pal,
            );
            for (i, (_, label)) in self.palette_actions().iter().take(8).enumerate() {
                let ry = p_rect.y + 46 + (i as i32) * 26;
                fb.draw_text_in(
                    p_rect.x + 16,
                    ry + 4,
                    label,
                    if i == 0 { pal.accent } else { pal.text },
                    13,
                    i == 0,
                    p_rect,
                );
            }
        }
    }
}

fn all_apps() -> [ActiveApp; 6] {
    [
        ActiveApp::Files,
        ActiveApp::Terminal,
        ActiveApp::Settings,
        ActiveApp::SysMon,
        ActiveApp::Notifications,
        ActiveApp::Slides,
    ]
}

fn taskbar_btn_rect(idx: usize) -> Rect {
    Rect {
        x: 8 + (idx as i32) * 98,
        y: 5,
        width: 92,
        height: 28,
    }
}

fn cmd_btn_rect() -> Rect {
    Rect {
        x: 8 + 6 * 98,
        y: 5,
        width: 56,
        height: 28,
    }
}

fn palette_rect(width: i32, height: i32) -> Rect {
    let pw = 420.min(width - 40);
    let ph = 270.min(height - 80);
    Rect {
        x: (width - pw) / 2,
        y: TASKBAR_H + 18,
        width: pw,
        height: ph,
    }
}
