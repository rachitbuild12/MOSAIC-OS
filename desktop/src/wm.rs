use alloc::boxed::Box;
use alloc::vec::Vec;
use mosaic_abi::{
    AppState, Canvas, InputEvent, KeyEvent, MosaicApp, OsError, Rect, WindowId, WindowManager,
    WindowSpec,
};
use mosaic_ui::draw::{self, ClippedCanvas};
use mosaic_ui::theme;

pub const TITLEBAR_HEIGHT: i32 = 28;
pub const TASKBAR_HEIGHT: u32 = 36;
pub const MIN_WIN_WIDTH: u32 = 220;
pub const MIN_WIN_HEIGHT: u32 = 140;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragMode {
    None,
    Move { id: WindowId, grab_dx: i32, grab_dy: i32 },
    Resize { id: WindowId, start_w: i32, start_h: i32, start_mx: i32, start_my: i32 },
}

pub struct ManagedWindow {
    pub id: WindowId,
    pub spec: WindowSpec,
    pub minimized: bool,
    pub app_state: AppState,
    pub app: Option<Box<dyn MosaicApp>>,
}

impl ManagedWindow {
    pub fn close_button_rect(&self) -> Rect {
        Rect {
            x: self.spec.bounds.x + self.spec.bounds.width as i32 - 24,
            y: self.spec.bounds.y + 5,
            width: 18,
            height: 18,
        }
    }

    pub fn minimize_button_rect(&self) -> Rect {
        Rect {
            x: self.spec.bounds.x + self.spec.bounds.width as i32 - 46,
            y: self.spec.bounds.y + 5,
            width: 18,
            height: 18,
        }
    }

    pub fn titlebar_rect(&self) -> Rect {
        Rect {
            x: self.spec.bounds.x,
            y: self.spec.bounds.y,
            width: self.spec.bounds.width,
            height: TITLEBAR_HEIGHT as u32,
        }
    }

    pub fn resize_handle_rect(&self) -> Rect {
        Rect {
            x: self.spec.bounds.x + self.spec.bounds.width as i32 - 12,
            y: self.spec.bounds.y + self.spec.bounds.height as i32 - 12,
            width: 12,
            height: 12,
        }
    }

    pub fn client_rect(&self) -> Rect {
        Rect {
            x: self.spec.bounds.x + 1,
            y: self.spec.bounds.y + TITLEBAR_HEIGHT,
            width: self.spec.bounds.width.saturating_sub(2),
            height: self.spec.bounds.height.saturating_sub(TITLEBAR_HEIGHT as u32 + 1),
        }
    }
}

pub struct WindowTabInfo {
    pub id: WindowId,
    pub title: &'static str,
    pub focused: bool,
    pub minimized: bool,
}

pub struct DesktopWindowManager {
    screen_w: u32,
    screen_h: u32,
    next_id: WindowId,
    windows: Vec<ManagedWindow>,
    /// Back-to-front Z-order (last element is front-most).
    z_order: Vec<WindowId>,
    focused: Option<WindowId>,
    drag: DragMode,
}

impl DesktopWindowManager {
    pub fn new(screen_w: u32, screen_h: u32) -> Self {
        Self {
            screen_w,
            screen_h,
            next_id: 1,
            windows: Vec::new(),
            z_order: Vec::new(),
            focused: None,
            drag: DragMode::None,
        }
    }

    pub fn focused_window(&self) -> Option<WindowId> {
        self.focused
    }

    pub fn window_count(&self) -> usize {
        self.windows.len()
    }

    pub fn is_minimized(&self, id: WindowId) -> Option<bool> {
        self.windows.iter().find(|w| w.id == id).map(|w| w.minimized)
    }

    pub fn window_bounds(&self, id: WindowId) -> Option<Rect> {
        self.windows.iter().find(|w| w.id == id).map(|w| w.spec.bounds)
    }

    pub fn close_button_of(&self, id: WindowId) -> Option<Rect> {
        self.windows
            .iter()
            .find(|w| w.id == id)
            .map(|w| w.close_button_rect())
    }

    pub fn minimize_button_of(&self, id: WindowId) -> Option<Rect> {
        self.windows
            .iter()
            .find(|w| w.id == id)
            .map(|w| w.minimize_button_rect())
    }

    pub fn launch_app_window(
        &mut self,
        mut app: Box<dyn MosaicApp>,
        bounds: Rect,
    ) -> Result<WindowId, OsError> {
        let title = app.title();
        app.on_start()?;
        let id = self.create_window(WindowSpec {
            title,
            bounds,
            resizable: true,
        })?;
        if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
            win.app = Some(app);
            win.app_state = AppState::Running;
        }
        Ok(id)
    }

    pub fn windows_mut(&mut self) -> impl Iterator<Item = &mut ManagedWindow> {
        self.windows.iter_mut()
    }

    pub fn tabs(&self) -> Vec<WindowTabInfo> {
        self.windows
            .iter()
            .map(|w| WindowTabInfo {
                id: w.id,
                title: w.spec.title,
                focused: self.focused == Some(w.id) && !w.minimized,
                minimized: w.minimized,
            })
            .collect()
    }

    pub fn minimize_window(&mut self, id: WindowId) -> Result<(), OsError> {
        let win = self
            .windows
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or(OsError::NotFound)?;
        win.minimized = true;
        if let Some(app) = win.app.as_mut() {
            let _ = app;
        }
        win.app_state = AppState::Suspended;
        if self.focused == Some(id) {
            self.focused = self.top_visible_window();
        }
        Ok(())
    }

    pub fn restore_window(&mut self, id: WindowId) -> Result<(), OsError> {
        {
            let win = self
                .windows
                .iter_mut()
                .find(|w| w.id == id)
                .ok_or(OsError::NotFound)?;
            win.minimized = false;
            win.app_state = AppState::Running;
        }
        self.focus_window(id)
    }

    pub fn toggle_minimize(&mut self, id: WindowId) -> Result<(), OsError> {
        let is_min = self.is_minimized(id).ok_or(OsError::NotFound)?;
        if is_min {
            self.restore_window(id)
        } else if self.focused == Some(id) {
            self.minimize_window(id)
        } else {
            self.focus_window(id)
        }
    }

    pub fn cycle_focus(&mut self) {
        if self.z_order.is_empty() {
            return;
        }
        let next = self
            .z_order
            .iter()
            .copied()
            .find(|&id| Some(id) != self.focused && self.is_minimized(id) == Some(false));
        if let Some(id) = next {
            let _ = self.focus_window(id);
        }
    }

    fn top_visible_window(&self) -> Option<WindowId> {
        self.z_order
            .iter()
            .rev()
            .copied()
            .find(|&id| self.is_minimized(id) == Some(false))
    }

    fn clamp_bounds(&self, mut b: Rect) -> Rect {
        b.width = b.width.max(MIN_WIN_WIDTH).min(self.screen_w);
        b.height = b
            .height
            .max(MIN_WIN_HEIGHT)
            .min(self.screen_h.saturating_sub(TASKBAR_HEIGHT));
        let max_x = (self.screen_w as i32).saturating_sub(40);
        let max_y = (self.screen_h.saturating_sub(TASKBAR_HEIGHT) as i32).saturating_sub(32);
        b.x = b.x.clamp(0, max_x.max(0));
        b.y = b.y.clamp(0, max_y.max(0));
        b
    }

    /// Handles left mouse button press inside the desktop work area.
    /// Returns `true` if a window consumed the click.
    pub fn handle_mouse_down(&mut self, mx: i32, my: i32) -> bool {
        let hit_id = self
            .z_order
            .iter()
            .rev()
            .copied()
            .find(|&id| {
                self.windows
                    .iter()
                    .find(|w| w.id == id && !w.minimized)
                    .map(|w| draw::point_in_rect(mx, my, w.spec.bounds))
                    .unwrap_or(false)
            });

        let Some(id) = hit_id else {
            self.focused = None;
            return false;
        };

        let _ = self.focus_window(id);

        let (close_r, min_r, title_r, resize_r, client_r, resizable, bounds) = {
            let w = self.windows.iter().find(|w| w.id == id).unwrap();
            (
                w.close_button_rect(),
                w.minimize_button_rect(),
                w.titlebar_rect(),
                w.resize_handle_rect(),
                w.client_rect(),
                w.spec.resizable,
                w.spec.bounds,
            )
        };

        if draw::point_in_rect(mx, my, close_r) {
            let _ = self.destroy_window(id);
            return true;
        }

        if draw::point_in_rect(mx, my, min_r) {
            let _ = self.minimize_window(id);
            return true;
        }

        if resizable && draw::point_in_rect(mx, my, resize_r) {
            self.drag = DragMode::Resize {
                id,
                start_w: bounds.width as i32,
                start_h: bounds.height as i32,
                start_mx: mx,
                start_my: my,
            };
            return true;
        }

        if draw::point_in_rect(mx, my, title_r) {
            self.drag = DragMode::Move {
                id,
                grab_dx: mx - bounds.x,
                grab_dy: my - bounds.y,
            };
            return true;
        }

        if draw::point_in_rect(mx, my, client_r) {
            if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                if let Some(app) = win.app.as_mut() {
                    let _ = app.on_event(InputEvent::Mouse(mosaic_abi::MouseEvent {
                        dx: (mx - client_r.x) as i16,
                        dy: (my - client_r.y) as i16,
                        left: true,
                        right: false,
                        middle: false,
                    }));
                }
            }
        }
        true
    }

    pub fn handle_mouse_move(&mut self, mx: i32, my: i32) {
        match self.drag {
            DragMode::None => {}
            DragMode::Move { id, grab_dx, grab_dy } => {
                let work_h = self.screen_h.saturating_sub(TASKBAR_HEIGHT) as i32;
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                    win.spec.bounds.x = (mx - grab_dx).clamp(0, (self.screen_w as i32) - 40);
                    win.spec.bounds.y = (my - grab_dy).clamp(0, work_h - TITLEBAR_HEIGHT);
                }
            }
            DragMode::Resize {
                id,
                start_w,
                start_h,
                start_mx,
                start_my,
            } => {
                let max_h = self.screen_h.saturating_sub(TASKBAR_HEIGHT);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                    let new_w = (start_w + (mx - start_mx)).max(MIN_WIN_WIDTH as i32) as u32;
                    let new_h = (start_h + (my - start_my)).max(MIN_WIN_HEIGHT as i32) as u32;
                    win.spec.bounds.width =
                        new_w.min(self.screen_w.saturating_sub(win.spec.bounds.x as u32));
                    win.spec.bounds.height =
                        new_h.min(max_h.saturating_sub(win.spec.bounds.y as u32));
                }
            }
        }
    }

    pub fn handle_mouse_up(&mut self) {
        self.drag = DragMode::None;
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> bool {
        let Some(fid) = self.focused else {
            return false;
        };
        if let Some(win) = self.windows.iter_mut().find(|w| w.id == fid && !w.minimized) {
            if let Some(app) = win.app.as_mut() {
                let _ = app.on_event(InputEvent::Key(key));
                return true;
            }
        }
        false
    }

    pub fn render_all(&mut self, canvas: &mut dyn Canvas) {
        let work_clip = Rect {
            x: 0,
            y: 0,
            width: self.screen_w,
            height: self.screen_h.saturating_sub(TASKBAR_HEIGHT),
        };

        let z_snapshot = self.z_order.clone();
        for id in z_snapshot {
            let focused = self.focused == Some(id);
            let Some(win) = self.windows.iter_mut().find(|w| w.id == id) else {
                continue;
            };
            if win.minimized {
                continue;
            }

            let bounds = win.spec.bounds;
            let title_r = win.titlebar_rect();
            let close_r = win.close_button_rect();
            let min_r = win.minimize_button_rect();
            let client_r = win.client_rect();

            let mut win_canvas = ClippedCanvas::new(canvas, work_clip);

            // Outer frame & titlebar
            win_canvas.fill_rect(bounds, theme::SURFACE_DARK);
            let tb_color = if focused {
                theme::SURFACE_ELEVATED
            } else {
                theme::SURFACE_PANEL
            };
            win_canvas.fill_rect(title_r, tb_color);

            let border_color = if focused {
                theme::BORDER_FOCUSED
            } else {
                theme::BORDER_SUBTLE
            };
            draw::draw_border(&mut win_canvas, bounds, border_color);

            // Title text
            draw::draw_text(
                &mut win_canvas,
                bounds.x + 10,
                bounds.y + 10,
                win.spec.title,
                if focused {
                    theme::TEXT_PRIMARY
                } else {
                    theme::TEXT_MUTED
                },
            );

            // Minimize button [_]
            win_canvas.fill_rect(min_r, theme::CONTROL_MINIMIZE);
            draw::draw_text(&mut win_canvas, min_r.x + 5, min_r.y + 5, "_", theme::TEXT_PRIMARY);

            // Close button [X]
            win_canvas.fill_rect(close_r, theme::CONTROL_CLOSE);
            draw::draw_text(&mut win_canvas, close_r.x + 5, close_r.y + 5, "x", theme::TEXT_PRIMARY);

            // Client area (strictly clipped to client_r intersected with work_clip)
            if let Some(app) = win.app.as_mut() {
                let mut client_canvas = ClippedCanvas::new(&mut win_canvas, client_r);
                app.on_render(&mut client_canvas, client_r);
            }

            // Subtle resize grip
            if win.spec.resizable {
                let rg = win.resize_handle_rect();
                win_canvas.fill_rect(
                    Rect {
                        x: rg.x + 6,
                        y: rg.y + 6,
                        width: 4,
                        height: 4,
                    },
                    theme::BORDER_SUBTLE,
                );
            }
        }
    }
}

impl WindowManager for DesktopWindowManager {
    fn create_window(&mut self, mut spec: WindowSpec) -> Result<WindowId, OsError> {
        let id = self.next_id;
        self.next_id += 1;
        spec.bounds = self.clamp_bounds(spec.bounds);
        self.windows.push(ManagedWindow {
            id,
            spec,
            minimized: false,
            app_state: AppState::Registered,
            app: None,
        });
        self.z_order.push(id);
        self.focused = Some(id);
        Ok(id)
    }

    fn destroy_window(&mut self, id: WindowId) -> Result<(), OsError> {
        let pos = self
            .windows
            .iter()
            .position(|w| w.id == id)
            .ok_or(OsError::NotFound)?;
        let mut win = self.windows.remove(pos);
        if let Some(mut app) = win.app.take() {
            app.on_stop();
        }
        win.app_state = AppState::Stopped;
        self.z_order.retain(|&z| z != id);
        if self.focused == Some(id) {
            self.focused = self.top_visible_window();
        }
        Ok(())
    }

    fn focus_window(&mut self, id: WindowId) -> Result<(), OsError> {
        if !self.windows.iter().any(|w| w.id == id) {
            return Err(OsError::NotFound);
        }
        self.z_order.retain(|&z| z != id);
        self.z_order.push(id);
        self.focused = Some(id);
        Ok(())
    }
}
