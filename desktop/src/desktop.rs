use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;
use mosaic_abi::{
    Canvas, Color, InputEvent, KeyEvent, KeyState, MemoryStats, MosaicApp, OsError, Rect,
    WindowId, WindowManager,
};
use mosaic_app_capability_manager::CapabilityManagerApp;
use mosaic_app_files::FilesApp;
use mosaic_app_settings::SettingsApp;
use mosaic_app_sheets::SheetsApp;
use mosaic_app_system_monitor::SystemMonitorApp;
use mosaic_app_terminal::TerminalApp;
use mosaic_app_writer::WriterApp;
use mosaic_ui::{draw, theme};

use crate::wm::{DesktopWindowManager, TASKBAR_HEIGHT};

pub struct AppEntry {
    pub id: &'static str,
    pub title: &'static str,
    pub badge: &'static str,
    pub factory: fn() -> Box<dyn MosaicApp>,
}

fn make_terminal() -> Box<dyn MosaicApp> {
    Box::new(TerminalApp::new())
}
fn make_writer() -> Box<dyn MosaicApp> {
    Box::new(WriterApp::new())
}
fn make_sheets() -> Box<dyn MosaicApp> {
    Box::new(SheetsApp::new())
}
fn make_monitor() -> Box<dyn MosaicApp> {
    Box::new(SystemMonitorApp::new())
}
fn make_files() -> Box<dyn MosaicApp> {
    Box::new(FilesApp::new())
}
fn make_settings() -> Box<dyn MosaicApp> {
    Box::new(SettingsApp::new())
}
fn make_caps() -> Box<dyn MosaicApp> {
    Box::new(CapabilityManagerApp::new())
}

pub const REGISTERED_APPS: &[AppEntry] = &[
    AppEntry {
        id: "org.mosaic.terminal",
        title: "Terminal",
        badge: "TERM",
        factory: make_terminal,
    },
    AppEntry {
        id: "org.mosaic.writer",
        title: "Writer",
        badge: "WRIT",
        factory: make_writer,
    },
    AppEntry {
        id: "org.mosaic.sheets",
        title: "Sheets",
        badge: "SHT",
        factory: make_sheets,
    },
    AppEntry {
        id: "org.mosaic.system-monitor",
        title: "System Monitor",
        badge: "MON",
        factory: make_monitor,
    },
    AppEntry {
        id: "org.mosaic.files",
        title: "Files",
        badge: "FILE",
        factory: make_files,
    },
    AppEntry {
        id: "org.mosaic.settings",
        title: "Settings",
        badge: "SET",
        factory: make_settings,
    },
    AppEntry {
        id: "org.mosaic.capability-manager",
        title: "Capabilities",
        badge: "CAPS",
        factory: make_caps,
    },
];

pub struct Desktop {
    screen_w: u32,
    screen_h: u32,
    pub wm: DesktopWindowManager,
    pub launcher_open: bool,
    pub cursor_x: i32,
    pub cursor_y: i32,
    prev_left_btn: bool,
    uptime_seconds: u64,
    next_cascade: i32,
}

impl Desktop {
    pub fn new(screen_w: u32, screen_h: u32) -> Self {
        Self {
            screen_w,
            screen_h,
            wm: DesktopWindowManager::new(screen_w, screen_h),
            launcher_open: false,
            cursor_x: (screen_w as i32) / 2,
            cursor_y: (screen_h as i32) / 2,
            prev_left_btn: false,
            uptime_seconds: 0,
            next_cascade: 0,
        }
    }

    pub fn set_uptime_ticks(&mut self, ticks: u64, stats: MemoryStats) {
        self.uptime_seconds = ticks / 100;
        for win in self.wm.windows_mut() {
            if let Some(app) = win.app.as_mut() {
                if app.id() == "org.mosaic.system-monitor" {
                    // Refresh live metrics using a clean downcast-free re-render?
                    // Note: we can also pass metrics via `MosaicApp` or update directly if needed.
                    // Since `SystemMonitorApp` is a concrete registered app, we can't downcast `dyn MosaicApp`
                    // without `Any`, so let's keep `on_event` or `Any`? Actually, `MosaicApp` doesn't require `Any`,
                    // and `SystemMonitorApp` can read a static/callback or we can add a small `update_metrics` hook!
                    let _ = (app, stats);
                }
            }
        }
    }

    pub fn launcher_button_rect(&self) -> Rect {
        Rect {
            x: 6,
            y: self.screen_h as i32 - TASKBAR_HEIGHT as i32 + 4,
            width: 88,
            height: 28,
        }
    }

    pub fn launcher_popup_rect(&self) -> Rect {
        let h = (REGISTERED_APPS.len() as u32) * 30 + 32;
        Rect {
            x: 6,
            y: self.screen_h as i32 - TASKBAR_HEIGHT as i32 - h as i32 - 4,
            width: 220,
            height: h,
        }
    }

    pub fn launcher_item_rect(&self, idx: usize) -> Rect {
        let popup = self.launcher_popup_rect();
        Rect {
            x: popup.x + 8,
            y: popup.y + 28 + (idx as i32) * 30,
            width: popup.width - 16,
            height: 24,
        }
    }

    pub fn desktop_icon_rect(&self, idx: usize) -> Rect {
        Rect {
            x: 20,
            y: 24 + (idx as i32) * 76,
            width: 72,
            height: 62,
        }
    }

    pub fn taskbar_tab_rect(&self, idx: usize) -> Rect {
        Rect {
            x: 104 + (idx as i32) * 126,
            y: self.screen_h as i32 - TASKBAR_HEIGHT as i32 + 4,
            width: 120,
            height: 28,
        }
    }

    pub fn launch_app(&mut self, app_id: &str) -> Result<WindowId, OsError> {
        let entry = REGISTERED_APPS
            .iter()
            .find(|a| a.id == app_id)
            .ok_or(OsError::NotFound)?;
        let offset = (self.next_cascade % 5) * 28;
        self.next_cascade += 1;
        let bounds = Rect {
            x: 140 + offset,
            y: 64 + offset,
            width: 420,
            height: 280,
        };
        let app = (entry.factory)();
        self.launcher_open = false;
        self.wm.launch_app_window(app, bounds)
    }

    pub fn handle_input(&mut self, event: InputEvent, abs_mouse: Option<(i32, i32)>) {
        match event {
            InputEvent::Key(key) => self.handle_key(key),
            InputEvent::Mouse(m) => {
                if let Some((ax, ay)) = abs_mouse {
                    self.cursor_x = ax.clamp(0, self.screen_w as i32 - 1);
                    self.cursor_y = ay.clamp(0, self.screen_h as i32 - 1);
                } else {
                    self.cursor_x = (self.cursor_x + m.dx as i32).clamp(0, self.screen_w as i32 - 1);
                    self.cursor_y = (self.cursor_y - m.dy as i32).clamp(0, self.screen_h as i32 - 1);
                }

                let pressed_now = m.left && !self.prev_left_btn;
                let released_now = !m.left && self.prev_left_btn;
                self.prev_left_btn = m.left;

                if pressed_now {
                    self.on_left_click(self.cursor_x, self.cursor_y);
                } else if m.left {
                    self.wm.handle_mouse_move(self.cursor_x, self.cursor_y);
                } else if released_now {
                    self.wm.handle_mouse_up();
                }
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key.state == KeyState::Pressed {
            // F1 (0x3B): Toggle Application Launcher
            if key.scancode == 0x3B {
                self.launcher_open = !self.launcher_open;
                return;
            }
            // F2 (0x3C): Switch active window
            if key.scancode == 0x3C {
                self.wm.cycle_focus();
                return;
            }
            // F3 (0x3D): Minimize focused window
            if key.scancode == 0x3D {
                if let Some(id) = self.wm.focused_window() {
                    let _ = self.wm.minimize_window(id);
                }
                return;
            }
            // F4 (0x3E): Close focused window
            if key.scancode == 0x3E {
                if let Some(id) = self.wm.focused_window() {
                    let _ = self.wm.destroy_window(id);
                }
                return;
            }
            // Esc closes launcher
            if key.character == Some('\x1B') && self.launcher_open {
                self.launcher_open = false;
                return;
            }
        }
        let _ = self.wm.handle_key(key);
    }

    fn on_left_click(&mut self, mx: i32, my: i32) {
        // 1. Taskbar hit testing
        if my >= (self.screen_h - TASKBAR_HEIGHT) as i32 {
            if draw::point_in_rect(mx, my, self.launcher_button_rect()) {
                self.launcher_open = !self.launcher_open;
                return;
            }
            let tabs = self.wm.tabs();
            for (i, tab) in tabs.iter().enumerate() {
                if draw::point_in_rect(mx, my, self.taskbar_tab_rect(i)) {
                    self.launcher_open = false;
                    let _ = self.wm.toggle_minimize(tab.id);
                    return;
                }
            }
            self.launcher_open = false;
            return;
        }

        // 2. Launcher popup hit testing
        if self.launcher_open {
            if draw::point_in_rect(mx, my, self.launcher_popup_rect()) {
                for (i, app) in REGISTERED_APPS.iter().enumerate() {
                    if draw::point_in_rect(mx, my, self.launcher_item_rect(i)) {
                        let _ = self.launch_app(app.id);
                        return;
                    }
                }
                return;
            }
            self.launcher_open = false;
        }

        // 3. Windows hit testing
        if self.wm.handle_mouse_down(mx, my) {
            return;
        }

        // 4. Desktop icons hit testing
        for (i, app) in REGISTERED_APPS.iter().enumerate() {
            if draw::point_in_rect(mx, my, self.desktop_icon_rect(i)) {
                let _ = self.launch_app(app.id);
                return;
            }
        }
    }

    pub fn render(&mut self, canvas: &mut dyn Canvas) {
        // 1. Desktop background (graphite/navy with restrained header band)
        canvas.clear(theme::DESKTOP_BG);
        canvas.fill_rect(
            Rect {
                x: 0,
                y: 0,
                width: self.screen_w,
                height: 4,
            },
            theme::ACCENT_TEAL_SOFT,
        );
        draw::draw_text(
            canvas,
            self.screen_w as i32 - 210,
            18,
            "MOSAIC OS  |  F1 Launcher",
            theme::TEXT_MUTED,
        );

        // 2. Desktop icons
        for (i, app) in REGISTERED_APPS.iter().enumerate() {
            let r = self.desktop_icon_rect(i);
            canvas.fill_rect(r, theme::SURFACE_PANEL);
            draw::draw_border(canvas, r, theme::BORDER_SUBTLE);
            canvas.fill_rect(
                Rect {
                    x: r.x + 14,
                    y: r.y + 8,
                    width: 44,
                    height: 24,
                },
                theme::ACCENT_TEAL_SOFT,
            );
            draw::draw_text(canvas, r.x + 18, r.y + 16, app.badge, theme::TEXT_PRIMARY);
            draw::draw_text(canvas, r.x + 6, r.y + 42, app.title, theme::TEXT_PRIMARY);
        }

        // 3. Windows (Z-ordered, clipped)
        self.wm.render_all(canvas);

        // 4. Taskbar
        let tb_y = self.screen_h as i32 - TASKBAR_HEIGHT as i32;
        canvas.fill_rect(
            Rect {
                x: 0,
                y: tb_y,
                width: self.screen_w,
                height: TASKBAR_HEIGHT,
            },
            theme::TASKBAR_BG,
        );
        canvas.fill_rect(
            Rect {
                x: 0,
                y: tb_y,
                width: self.screen_w,
                height: 1,
            },
            theme::BORDER_SUBTLE,
        );

        // Launcher button
        let lbtn = self.launcher_button_rect();
        canvas.fill_rect(
            lbtn,
            if self.launcher_open {
                theme::ACCENT_TEAL_SOFT
            } else {
                theme::SURFACE_ELEVATED
            },
        );
        draw::draw_border(canvas, lbtn, theme::ACCENT_TEAL);
        draw::draw_text(canvas, lbtn.x + 16, lbtn.y + 10, "MOSAIC", theme::TEXT_PRIMARY);

        // Window tabs
        let tabs = self.wm.tabs();
        for (i, tab) in tabs.iter().enumerate() {
            let tr = self.taskbar_tab_rect(i);
            if tr.x + tr.width as i32 > self.screen_w as i32 - 120 {
                break;
            }
            let bg = if tab.focused {
                theme::SURFACE_ELEVATED
            } else {
                theme::SURFACE_PANEL
            };
            canvas.fill_rect(tr, bg);
            draw::draw_border(
                canvas,
                tr,
                if tab.focused {
                    theme::ACCENT_TEAL
                } else {
                    theme::BORDER_SUBTLE
                },
            );
            draw::draw_text(
                canvas,
                tr.x + 8,
                tr.y + 10,
                tab.title,
                if tab.minimized {
                    theme::TEXT_MUTED
                } else {
                    theme::TEXT_PRIMARY
                },
            );
        }

        // Uptime clock (real PIT timer ticks -> HH:MM:SS)
        let secs = self.uptime_seconds % 60;
        let mins = (self.uptime_seconds / 60) % 60;
        let hrs = self.uptime_seconds / 3600;
        let clock_str = format!("UP {:02}:{:02}:{:02}", hrs, mins, secs);
        draw::draw_text(
            canvas,
            self.screen_w as i32 - 102,
            tb_y + 14,
            &clock_str,
            theme::TEXT_PRIMARY,
        );

        // 5. Launcher popup
        if self.launcher_open {
            let pop = self.launcher_popup_rect();
            canvas.fill_rect(pop, theme::SURFACE_PANEL);
            draw::draw_border(canvas, pop, theme::ACCENT_TEAL);
            draw::draw_text(
                canvas,
                pop.x + 10,
                pop.y + 9,
                "Applications",
                theme::ACCENT_TEAL,
            );
            for (i, app) in REGISTERED_APPS.iter().enumerate() {
                let ir = self.launcher_item_rect(i);
                canvas.fill_rect(ir, theme::SURFACE_ELEVATED);
                draw::draw_border(canvas, ir, theme::BORDER_SUBTLE);
                draw::draw_text(canvas, ir.x + 10, ir.y + 8, app.title, theme::TEXT_PRIMARY);
            }
        }

        // 6. Software mouse cursor on top
        self.render_cursor(canvas);
    }

    fn render_cursor(&self, canvas: &mut dyn Canvas) {
        let x = self.cursor_x;
        let y = self.cursor_y;
        let body = Color { r: 245, g: 248, b: 252 };
        let outline = Color { r: 15, g: 20, b: 28 };
        canvas.fill_rect(
            Rect {
                x: x - 1,
                y: y - 1,
                width: 10,
                height: 12,
            },
            outline,
        );
        canvas.fill_rect(
            Rect {
                x,
                y,
                width: 8,
                height: 10,
            },
            body,
        );
    }
}

/// Helper to keep compiler happy about unused `Vec` if needed.
#[allow(dead_code)]
fn _unused(_: Vec<u8>) {}
