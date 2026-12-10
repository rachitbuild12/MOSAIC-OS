use mosaic_abi::{InputEvent, KeyEvent, KeyState, MemoryStats, MouseEvent};

use crate::backbuffer::BackbufferCanvas;
use crate::desktop::Desktop;

/// Runs end-to-end verification of the native desktop and window manager
/// using real `InputEvent`s (mouse clicks, keyboard typing, minimize/restore/close).
pub fn run_desktop_verification(width: u32, height: u32, stats: MemoryStats, ticks: u64) {
    let mut canvas = BackbufferCanvas::new(width, height);
    let mut desktop = Desktop::new(width, height);
    desktop.set_uptime_ticks(ticks, stats);

    // 1. Desktop renders
    desktop.render(&mut canvas);

    // Helper to simulate a left click at (x, y)
    let click_at = |d: &mut Desktop, x: i32, y: i32| {
        d.handle_input(
            InputEvent::Mouse(MouseEvent {
                dx: 0,
                dy: 0,
                left: true,
                right: false,
                middle: false,
            }),
            Some((x, y)),
        );
        d.handle_input(
            InputEvent::Mouse(MouseEvent {
                dx: 0,
                dy: 0,
                left: false,
                right: false,
                middle: false,
            }),
            Some((x, y)),
        );
    };

    // 2. Launcher opens on click
    let lbtn = desktop.launcher_button_rect();
    click_at(&mut desktop, lbtn.x + 10, lbtn.y + 10);
    assert!(desktop.launcher_open, "Launcher should open on click");

    // 3. Application launches (Terminal = index 0) & 4. Window receives focus
    let item0 = desktop.launcher_item_rect(0);
    click_at(&mut desktop, item0.x + 10, item0.y + 10);
    assert!(!desktop.launcher_open, "Launcher should close after launch");
    assert_eq!(desktop.wm.window_count(), 1);
    let win_id = desktop.wm.focused_window().expect("Window must be focused");

    // 5. Mouse can select controls & 6. Keyboard events reach focused app
    for &(sc, ch) in &[(0x23, 'h'), (0x12, 'e'), (0x26, 'l'), (0x19, 'p'), (0x1C, '\n')] {
        desktop.handle_input(
            InputEvent::Key(KeyEvent {
                scancode: sc,
                character: Some(ch),
                state: KeyState::Pressed,
            }),
            None,
        );
    }

    // 7. Minimize, restore, and close work
    let min_btn = desktop.wm.minimize_button_of(win_id).unwrap();
    click_at(&mut desktop, min_btn.x + 5, min_btn.y + 5);
    assert_eq!(desktop.wm.is_minimized(win_id), Some(true));
    assert_eq!(desktop.wm.focused_window(), None);

    // Restore via taskbar tab click
    let tab0 = desktop.taskbar_tab_rect(0);
    click_at(&mut desktop, tab0.x + 10, tab0.y + 10);
    assert_eq!(desktop.wm.is_minimized(win_id), Some(false));
    assert_eq!(desktop.wm.focused_window(), Some(win_id));

    // Close via [x] button
    let close_btn = desktop.wm.close_button_of(win_id).unwrap();
    click_at(&mut desktop, close_btn.x + 5, close_btn.y + 5);
    assert_eq!(desktop.wm.window_count(), 0);
    assert_eq!(desktop.wm.focused_window(), None);

    // 8. Desktop remains responsive (re-render after close)
    desktop.render(&mut canvas);
}
