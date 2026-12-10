use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use mosaic_abi::{Canvas, Color, InputEvent, KeyEvent, KeyState, MouseEvent, Rect, Widget};

use crate::draw::ClippedCanvas;
use crate::layout::{self, Edges};
use crate::text::{TextEditor, TextInput};
use crate::tree::WidgetTree;
use crate::widgets::{
    Button, Checkbox, Dialog, DialogResult, Label, ListView, Menu, MenuItem, ScrollPanel,
    StatusBar, TabBar, Toolbar,
};

struct TestCanvas {
    w: u32,
    h: u32,
    last_pixel: Option<(u32, u32, Color)>,
    out_of_clip_writes: u32,
}

impl TestCanvas {
    fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            last_pixel: None,
            out_of_clip_writes: 0,
        }
    }
}

impl Canvas for TestCanvas {
    fn dimensions(&self) -> (u32, u32) {
        (self.w, self.h)
    }

    fn put_pixel(&mut self, x: u32, y: u32, color: Color) {
        self.last_pixel = Some((x, y, color));
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        if rect.width > 0 && rect.height > 0 {
            self.last_pixel = Some((rect.x as u32, rect.y as u32, color));
        }
    }

    fn clear(&mut self, _color: Color) {}
}

pub fn run_ui_toolkit_verification() {
    let mut canvas = TestCanvas::new(640, 480);
    let area = Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 480,
    };

    // 1. Layout helpers
    let (top, body) = layout::split_top(area, 30);
    let (mid, bottom) = layout::split_bottom(body, 24);
    assert_eq!(top.height, 30);
    assert_eq!(bottom.height, 24);
    assert_eq!(mid.height, 426);

    // 2. Button, Checkbox, Toolbar, StatusBar, TabBar, Dialog, Menu
    let mut btn = Button::new("Save");
    btn.focused = true;
    btn.render(&mut canvas, Rect { x: 10, y: 10, width: 80, height: 26 });
    assert!(btn.handle_event(InputEvent::Mouse(MouseEvent {
        dx: 20,
        dy: 10,
        left: true,
        right: false,
        middle: false,
    })));
    assert!(btn.take_click());

    let mut cb = Checkbox::new("Enable", false);
    assert!(cb.handle_event(InputEvent::Key(KeyEvent {
        scancode: 0x39,
        character: Some(' '),
        state: KeyState::Pressed,
    })));
    assert!(cb.checked);

    let mut tb = Toolbar::new(&["New", "Open", "Save"]);
    tb.render(&mut canvas, top);
    assert_eq!(tb.handle_click(10), Some(0));

    let sb = StatusBar::new("Ready", "UTF-8");
    sb.render(&mut canvas, bottom);

    let mut tabs = TabBar::new(vec!["Edit", "Preview"]);
    tabs.render(&mut canvas, Rect { x: 0, y: 32, width: 300, height: 26 });
    assert_eq!(tabs.handle_click(80), Some(1));
    assert_eq!(tabs.active, 1);

    let mut dlg = Dialog::new("Confirm", "Save changes?");
    dlg.open = true;
    dlg.render(&mut canvas, Rect { x: 100, y: 100, width: 280, height: 120 });
    assert!(dlg.handle_event(InputEvent::Key(KeyEvent {
        scancode: 0x1C,
        character: Some('\n'),
        state: KeyState::Pressed,
    })));
    assert_eq!(dlg.result, Some(DialogResult::Accepted));

    let mut menu = Menu::new(vec![
        MenuItem { label: "Copy", enabled: true },
        MenuItem { label: "Paste", enabled: false },
    ]);
    menu.open = true;
    menu.render(&mut canvas, Rect { x: 10, y: 30, width: 140, height: 60 });
    assert!(menu.handle_event(InputEvent::Key(KeyEvent {
        scancode: 0x1C,
        character: Some('\n'),
        state: KeyState::Pressed,
    })));
    assert_eq!(menu.take_activated(), Some(0));

    // 3. TextInput: UTF-8 insert, cursor move, selection, delete
    let mut input = TextInput::new("Type...");
    input.focused = true;
    for ch in ['H', 'é', 'l', 'l', 'o'] {
        input.insert_char(ch);
    }
    assert_eq!(input.text(), "Héllo");
    input.move_left(false);
    input.move_left(false);
    input.backspace(); // removes first 'l' -> "Hélo"
    assert_eq!(input.text(), "Hélo");
    input.move_home();
    input.move_right(false);
    input.delete_forward(); // removes 'é' -> "Hlo"
    assert_eq!(input.text(), "Hlo");
    input.select_all();
    assert!(input.delete_selection());
    assert_eq!(input.text(), "");
    input.render(&mut canvas, Rect { x: 10, y: 60, width: 200, height: 26 });

    // 4. TextEditor: multiline, cursor Up/Down, scroll
    let mut ed = TextEditor::new();
    ed.focused = true;
    ed.set_text("line1\nline2\nline3");
    ed.move_up();
    assert_eq!(ed.cursor_line_col().0, 1);
    ed.move_down();
    assert_eq!(ed.cursor_line_col().0, 2);
    ed.scroll_by(1);
    assert_eq!(ed.scroll_line(), 1);
    ed.render(&mut canvas, Rect { x: 10, y: 90, width: 300, height: 100 });

    // 5. ScrollPanel & ListView
    let mut sp = ScrollPanel::new(400);
    sp.scroll_by(50, 120);
    assert_eq!(sp.scroll_y, 50);
    sp.render_with(&mut canvas, Rect { x: 10, y: 200, width: 200, height: 120 }, |c, r| {
        Label::new("Scrolled").render(c, r);
    });

    let mut lv = ListView::new(vec![String::from("One"), String::from("Two")]);
    assert!(lv.handle_event(InputEvent::Key(KeyEvent {
        scancode: 0x50, // Down arrow
        character: None,
        state: KeyState::Pressed,
    })));
    assert_eq!(lv.selected, 1);
    lv.render(&mut canvas, Rect { x: 220, y: 200, width: 180, height: 100 });

    // 6. WidgetTree focus cycling & mouse hit testing
    let mut tree = WidgetTree::new();
    let idx0 = tree.add(
        Rect { x: 10, y: 10, width: 100, height: 24 },
        Edges::ZERO,
        true,
        Box::new(Button::new("First")),
    );
    let idx1 = tree.add(
        Rect { x: 10, y: 40, width: 100, height: 24 },
        Edges::ZERO,
        true,
        Box::new(Checkbox::new("Second", false)),
    );
    assert_eq!(tree.focused_index(), Some(idx0));
    assert!(tree.handle_event(InputEvent::Key(KeyEvent {
        scancode: 0x0F,
        character: Some('\t'),
        state: KeyState::Pressed,
    })));
    assert_eq!(tree.focused_index(), Some(idx1));
    assert!(tree.handle_event(InputEvent::Mouse(MouseEvent {
        dx: 20,
        dy: 20,
        left: true,
        right: false,
        middle: false,
    })));
    assert_eq!(tree.focused_index(), Some(idx0));
    tree.render(&mut canvas);

    // 7. Clipping verification
    canvas.last_pixel = None;
    let mut clipped = ClippedCanvas::new(
        &mut canvas,
        Rect {
            x: 50,
            y: 50,
            width: 20,
            height: 20,
        },
    );
    clipped.put_pixel(10, 10, Color { r: 255, g: 0, b: 0 });
    assert!(canvas.last_pixel.is_none(), "Out-of-clip pixel must be dropped");
}
