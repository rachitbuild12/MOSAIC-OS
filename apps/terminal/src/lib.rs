#![no_std]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mosaic_abi::{Canvas, InputEvent, KeyState, MosaicApp, OsError, Rect, Widget};
use mosaic_ui::text::TextInput;
use mosaic_ui::widgets::StatusBar;
use mosaic_ui::{draw, layout, theme};

pub struct TerminalApp {
    history: Vec<String>,
    input: TextInput,
    status: StatusBar,
    running: bool,
}

impl TerminalApp {
    pub fn new() -> Self {
        let mut input = TextInput::new("Enter command...");
        input.focused = true;
        Self {
            history: Vec::new(),
            input,
            status: StatusBar::new("Ready", "Shell"),
            running: false,
        }
    }

    pub fn input_buffer(&self) -> &str {
        self.input.text()
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    fn execute_command(&mut self, cmd: &str) {
        let mut echoed = String::from("mosaic> ");
        echoed.push_str(cmd);
        self.history.push(echoed);

        match cmd.trim() {
            "" => {}
            "help" => {
                self.history.push(String::from("Commands: help, clear, about, uname, services"));
            }
            "services" | "svc" => {
                for snap in mosaic_runtime::service_snapshots() {
                    self.history.push(format!(
                        "{} [{:?}] v{}.{} tx={}",
                        snap.meta.id,
                        snap.meta.status,
                        snap.meta.contract_version.0,
                        snap.meta.contract_version.1,
                        snap.enqueued
                    ));
                }
            }
            "clear" => {
                self.history.clear();
            }
            "about" => {
                self.history.push(String::from("MOSAIC OS - Native Ring-0 Kernel"));
            }
            "uname" => {
                self.history.push(String::from("MOSAIC OS 0.1.0 x86_64 Limine"));
            }
            other => {
                let mut msg = String::from("Unknown command: ");
                msg.push_str(other);
                self.history.push(msg);
            }
        }

        while self.history.len() > 14 {
            self.history.remove(0);
        }
        self.status.right = format!("{} lines", self.history.len());
    }
}

impl MosaicApp for TerminalApp {
    fn id(&self) -> &'static str {
        "org.mosaic.terminal"
    }

    fn title(&self) -> &'static str {
        "Terminal"
    }

    fn required_capabilities(&self) -> &'static [&'static str] {
        &["serial.log", "desktop.wm"]
    }

    fn on_start(&mut self) -> Result<(), OsError> {
        self.running = true;
        self.history.clear();
        self.input.set_text("");
        self.input.focused = true;
        self.history.push(String::from("MOSAIC Native Terminal v0.1"));
        self.history.push(String::from("Type 'help' for available commands."));
        Ok(())
    }

    fn on_event(&mut self, event: InputEvent) -> Result<(), OsError> {
        if let InputEvent::Key(key) = event {
            if key.state == KeyState::Pressed && key.character == Some('\n') {
                let cmd = String::from(self.input.text());
                self.input.set_text("");
                self.execute_command(&cmd);
                return Ok(());
            }
        }
        let _ = self.input.handle_event(event);
        Ok(())
    }

    fn on_render(&mut self, canvas: &mut dyn Canvas, bounds: Rect) {
        let (main, status_r) = layout::split_bottom(bounds, 22);
        let (hist_r, input_r) = layout::split_bottom(main, 26);

        canvas.fill_rect(hist_r, theme::SURFACE_DARK);
        let mut y = hist_r.y + 8;
        for line in &self.history {
            if y + 12 > hist_r.y + hist_r.height as i32 {
                break;
            }
            draw::draw_text(canvas, hist_r.x + 8, y, line, theme::TEXT_MUTED);
            y += 12;
        }

        self.input.render(canvas, input_r);
        self.status.render(canvas, status_r);
    }

    fn on_stop(&mut self) {
        self.running = false;
    }
}
