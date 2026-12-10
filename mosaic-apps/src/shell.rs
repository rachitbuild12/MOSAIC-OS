//! MOSAIC OS Desktop Shell integrating all native utilities.

use crate::apps::files::FilesApp;
use crate::apps::notifications::NotificationsApp;
use crate::apps::settings::SettingsApp;
use crate::apps::slides::SlidesApp;
use crate::apps::sysmon::SystemMonitorApp;
use crate::apps::terminal::TerminalApp;
use crate::core::kernel::{format_uptime, uptime_ms};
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
    pub active_app: ActiveApp,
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
            "Native utilities initialized with sandboxed VFS",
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
            active_app: ActiveApp::Files,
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

    pub fn handle_click(&mut self, x: i32, y: i32, width: i32, height: i32) {
        if y < TASKBAR_H {
            for (i, app) in all_apps().iter().enumerate() {
                let rect = taskbar_btn_rect(i);
                if rect.contains(x, y) {
                    self.active_app = *app;
                    if *app == ActiveApp::Files {
                        self.files_app.refresh(&self.vfs);
                    }
                    return;
                }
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
        match self.active_app {
            ActiveApp::Files => self.files_app.handle_char(ch),
            ActiveApp::Terminal => self.terminal_app.handle_char(ch),
            _ => {}
        }
    }

    pub fn handle_backspace(&mut self) {
        match self.active_app {
            ActiveApp::Files => self.files_app.handle_backspace(),
            ActiveApp::Terminal => self.terminal_app.handle_backspace(),
            _ => {}
        }
    }

    pub fn handle_enter(&mut self) {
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
                ActiveApp::Settings => "Settings".to_string(),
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

        if self.settings.show_desktop_clock {
            let clock = format!("Up: {}", format_uptime(uptime_ms()));
            fb.draw_text(w - 140, 12, &clock, 0xFFE2E8F0, 12, false);
        }

        let area = self.content_area(w, h);
        match self.active_app {
            ActiveApp::Files => self.files_app.render(fb, area, &pal, &self.vfs),
            ActiveApp::Terminal => self.terminal_app.render(fb, area, &pal),
            ActiveApp::Settings => {
                self.settings_app
                    .render(fb, area, &pal, &self.settings, &self.vfs, &self.registry);
            }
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
