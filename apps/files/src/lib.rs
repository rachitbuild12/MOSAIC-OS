#![no_std]

extern crate alloc;

use alloc::string::String;
use alloc::vec;
use mosaic_abi::{Canvas, InputEvent, MosaicApp, OsError, Rect, Widget};
use mosaic_ui::layout;
use mosaic_ui::widgets::{ListView, StatusBar, Toolbar};

const SUMMARIES: &[&str] = &[
    "Monolithic Ring-0 design & module boundaries",
    "Shared ABI contracts in runtime/abi",
    "Limine v8 boot protocol configuration",
    "x86_64-unknown-none higher-half kernel",
];

pub struct FilesApp {
    toolbar: Toolbar,
    list: ListView,
    status: StatusBar,
    running: bool,
}

impl FilesApp {
    pub fn new() -> Self {
        Self {
            toolbar: Toolbar::new(&["Refresh", "Open"]),
            list: ListView::new(vec![
                String::from("[DOC] ARCHITECTURE.md"),
                String::from("[DOC] INTERFACES.md"),
                String::from("[CFG] limine.conf"),
                String::from("[ELF] mosaic-kernel"),
            ]),
            status: StatusBar::new(SUMMARIES[0], "4 items"),
            running: false,
        }
    }
}

impl MosaicApp for FilesApp {
    fn id(&self) -> &'static str {
        "org.mosaic.files"
    }

    fn title(&self) -> &'static str {
        "Files"
    }

    fn required_capabilities(&self) -> &'static [&'static str] {
        &["desktop.wm"]
    }

    fn on_start(&mut self) -> Result<(), OsError> {
        self.running = true;
        self.list.focused = true;
        Ok(())
    }

    fn on_event(&mut self, event: InputEvent) -> Result<(), OsError> {
        if self.list.handle_event(event) {
            if let Some(summary) = SUMMARIES.get(self.list.selected) {
                self.status.left = String::from(*summary);
            }
        }
        Ok(())
    }

    fn on_render(&mut self, canvas: &mut dyn Canvas, bounds: Rect) {
        let (top, rest) = layout::split_top(bounds, 28);
        let (body, bottom) = layout::split_bottom(rest, 22);
        self.toolbar.render(canvas, top);
        self.list.render(canvas, body);
        self.status.render(canvas, bottom);
    }

    fn on_stop(&mut self) {
        self.running = false;
    }
}
