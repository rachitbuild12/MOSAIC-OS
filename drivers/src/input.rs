use mosaic_abi::{InputEvent, KeyEvent, KeyState, MouseEvent};
use spin::Mutex;
use x86_64::instructions::interrupts;
use x86_64::instructions::port::Port;

pub const EVENT_QUEUE_CAPACITY: usize = 128;

pub struct BoundedEventQueue {
    buf: [Option<InputEvent>; EVENT_QUEUE_CAPACITY],
    head: usize,
    tail: usize,
    len: usize,
    dropped: u64,
}

impl BoundedEventQueue {
    pub const fn new() -> Self {
        Self {
            buf: [None; EVENT_QUEUE_CAPACITY],
            head: 0,
            tail: 0,
            len: 0,
            dropped: 0,
        }
    }

    pub fn push(&mut self, event: InputEvent) -> bool {
        if self.len >= EVENT_QUEUE_CAPACITY {
            self.dropped = self.dropped.saturating_add(1);
            return false;
        }
        self.buf[self.tail] = Some(event);
        self.tail = (self.tail + 1) % EVENT_QUEUE_CAPACITY;
        self.len += 1;
        true
    }

    pub fn pop(&mut self) -> Option<InputEvent> {
        if self.len == 0 {
            return None;
        }
        let item = self.buf[self.head].take();
        self.head = (self.head + 1) % EVENT_QUEUE_CAPACITY;
        self.len -= 1;
        item
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn dropped_count(&self) -> u64 {
        self.dropped
    }
}

pub static INPUT_QUEUE: Mutex<BoundedEventQueue> = Mutex::new(BoundedEventQueue::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtendedKey {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Delete,
}

pub struct KeyboardState {
    left_shift: bool,
    right_shift: bool,
    ctrl: bool,
    alt: bool,
    caps_lock: bool,
    extended_e0: bool,
}

impl KeyboardState {
    pub const fn new() -> Self {
        Self {
            left_shift: false,
            right_shift: false,
            ctrl: false,
            alt: false,
            caps_lock: false,
            extended_e0: false,
        }
    }

    pub fn modifiers(&self) -> (bool, bool, bool, bool) {
        (
            self.left_shift || self.right_shift,
            self.ctrl,
            self.alt,
            self.caps_lock,
        )
    }

    pub fn process_scancode(&mut self, scancode: u8) -> Option<KeyEvent> {
        if scancode == 0xE0 {
            self.extended_e0 = true;
            return None;
        }

        let released = (scancode & 0x80) != 0;
        let code = scancode & 0x7F;
        let state = if released {
            KeyState::Released
        } else {
            KeyState::Pressed
        };

        if self.extended_e0 {
            self.extended_e0 = false;
            match code {
                0x1D => self.ctrl = !released,
                0x38 => self.alt = !released,
                _ => {}
            }
            return Some(KeyEvent {
                scancode,
                character: None,
                state,
            });
        }

        match code {
            0x2A => {
                self.left_shift = !released;
                return Some(KeyEvent {
                    scancode,
                    character: None,
                    state,
                });
            }
            0x36 => {
                self.right_shift = !released;
                return Some(KeyEvent {
                    scancode,
                    character: None,
                    state,
                });
            }
            0x1D => {
                self.ctrl = !released;
                return Some(KeyEvent {
                    scancode,
                    character: None,
                    state,
                });
            }
            0x38 => {
                self.alt = !released;
                return Some(KeyEvent {
                    scancode,
                    character: None,
                    state,
                });
            }
            0x3A => {
                if !released {
                    self.caps_lock = !self.caps_lock;
                }
                return Some(KeyEvent {
                    scancode,
                    character: None,
                    state,
                });
            }
            _ => {}
        }

        let shift = self.left_shift || self.right_shift;
        let ch = scancode_to_ascii(code, shift, self.caps_lock);
        Some(KeyEvent {
            scancode,
            character: ch,
            state,
        })
    }
}

pub fn decode_extended_arrow(scancode: u8) -> Option<ExtendedKey> {
    match scancode & 0x7F {
        0x48 => Some(ExtendedKey::Up),
        0x50 => Some(ExtendedKey::Down),
        0x4B => Some(ExtendedKey::Left),
        0x4D => Some(ExtendedKey::Right),
        0x47 => Some(ExtendedKey::Home),
        0x4F => Some(ExtendedKey::End),
        0x53 => Some(ExtendedKey::Delete),
        _ => None,
    }
}

fn scancode_to_ascii(code: u8, shift: bool, caps: bool) -> Option<char> {
    let ch = match code {
        0x01 => return Some('\x1B'), // Esc
        0x02 => if shift { '!' } else { '1' },
        0x03 => if shift { '@' } else { '2' },
        0x04 => if shift { '#' } else { '3' },
        0x05 => if shift { '$' } else { '4' },
        0x06 => if shift { '%' } else { '5' },
        0x07 => if shift { '^' } else { '6' },
        0x08 => if shift { '&' } else { '7' },
        0x09 => if shift { '*' } else { '8' },
        0x0A => if shift { '(' } else { '9' },
        0x0B => if shift { ')' } else { '0' },
        0x0C => if shift { '_' } else { '-' },
        0x0D => if shift { '+' } else { '=' },
        0x0E => return Some('\x08'), // Backspace
        0x0F => return Some('\t'),   // Tab
        0x10 => 'q',
        0x11 => 'w',
        0x12 => 'e',
        0x13 => 'r',
        0x14 => 't',
        0x15 => 'y',
        0x16 => 'u',
        0x17 => 'i',
        0x18 => 'o',
        0x19 => 'p',
        0x1A => if shift { '{' } else { '[' },
        0x1B => if shift { '}' } else { ']' },
        0x1C => return Some('\n'), // Enter
        0x1E => 'a',
        0x1F => 's',
        0x20 => 'd',
        0x21 => 'f',
        0x22 => 'g',
        0x23 => 'h',
        0x24 => 'j',
        0x25 => 'k',
        0x26 => 'l',
        0x27 => if shift { ':' } else { ';' },
        0x28 => if shift { '"' } else { '\'' },
        0x29 => if shift { '~' } else { '`' },
        0x2B => if shift { '|' } else { '\\' },
        0x2C => 'z',
        0x2D => 'x',
        0x2E => 'c',
        0x2F => 'v',
        0x30 => 'b',
        0x31 => 'n',
        0x32 => 'm',
        0x33 => if shift { '<' } else { ',' },
        0x34 => if shift { '>' } else { '.' },
        0x35 => if shift { '?' } else { '/' },
        0x39 => ' ',
        _ => return None,
    };

    if ch.is_ascii_lowercase() && (shift ^ caps) {
        Some(ch.to_ascii_uppercase())
    } else {
        Some(ch)
    }
}

pub struct MouseState {
    cycle: u8,
    packet: [u8; 3],
    pub x: i32,
    pub y: i32,
    pub max_x: i32,
    pub max_y: i32,
    pub left: bool,
    pub right: bool,
    pub middle: bool,
}

impl MouseState {
    pub const fn new() -> Self {
        Self {
            cycle: 0,
            packet: [0; 3],
            x: 0,
            y: 0,
            max_x: 1023,
            max_y: 767,
            left: false,
            right: false,
            middle: false,
        }
    }

    pub fn set_bounds(&mut self, width: u32, height: u32) {
        self.max_x = (width as i32).saturating_sub(1).max(0);
        self.max_y = (height as i32).saturating_sub(1).max(0);
        self.x = self.max_x / 2;
        self.y = self.max_y / 2;
    }

    pub fn process_byte(&mut self, byte: u8) -> Option<MouseEvent> {
        match self.cycle {
            0 => {
                // Bit 3 must always be 1 in a valid PS/2 3-byte packet header.
                if (byte & 0x08) == 0 {
                    return None;
                }
                self.packet[0] = byte;
                self.cycle = 1;
                None
            }
            1 => {
                self.packet[1] = byte;
                self.cycle = 2;
                None
            }
            _ => {
                self.packet[2] = byte;
                self.cycle = 0;

                let flags = self.packet[0];
                // Discard packet if X or Y overflow bits are set.
                if (flags & 0xC0) != 0 {
                    return None;
                }

                let dx = if (flags & 0x10) != 0 {
                    (self.packet[1] as i16) - 256
                } else {
                    self.packet[1] as i16
                };
                let dy = if (flags & 0x20) != 0 {
                    (self.packet[2] as i16) - 256
                } else {
                    self.packet[2] as i16
                };

                self.left = (flags & 0x01) != 0;
                self.right = (flags & 0x02) != 0;
                self.middle = (flags & 0x04) != 0;

                // PS/2 Y-axis is bottom-to-top; screen Y is top-to-bottom.
                self.x = (self.x + dx as i32).clamp(0, self.max_x);
                self.y = (self.y - dy as i32).clamp(0, self.max_y);

                Some(MouseEvent {
                    dx,
                    dy,
                    left: self.left,
                    right: self.right,
                    middle: self.middle,
                })
            }
        }
    }
}

pub static KEYBOARD: Mutex<KeyboardState> = Mutex::new(KeyboardState::new());
pub static MOUSE: Mutex<MouseState> = Mutex::new(MouseState::new());

/// Non-blocking ISR handler for PS/2 keyboard IRQ1 (port 0x60).
pub fn handle_keyboard_irq() {
    // SAFETY: Reading PS/2 data port 0x60 in IRQ1 handler.
    let scancode = unsafe { Port::<u8>::new(0x60).read() };
    if let Some(mut kb) = KEYBOARD.try_lock() {
        if let Some(ev) = kb.process_scancode(scancode) {
            if let Some(mut q) = INPUT_QUEUE.try_lock() {
                let _ = q.push(InputEvent::Key(ev));
            }
        }
    }
}

/// Non-blocking ISR handler for PS/2 mouse IRQ12 (port 0x60).
pub fn handle_mouse_irq() {
    // SAFETY: Reading PS/2 data port 0x60 in IRQ12 handler.
    let byte = unsafe { Port::<u8>::new(0x60).read() };
    if let Some(mut mouse) = MOUSE.try_lock() {
        if let Some(ev) = mouse.process_byte(byte) {
            if let Some(mut q) = INPUT_QUEUE.try_lock() {
                let _ = q.push(InputEvent::Mouse(ev));
            }
        }
    }
}

/// Pops the next input event safely outside interrupt context.
pub fn pop_event() -> Option<InputEvent> {
    interrupts::without_interrupts(|| INPUT_QUEUE.lock().pop())
}

pub fn queue_stats() -> (usize, u64) {
    interrupts::without_interrupts(|| {
        let q = INPUT_QUEUE.lock();
        (q.len(), q.dropped_count())
    })
}

pub fn set_mouse_bounds(width: u32, height: u32) {
    interrupts::without_interrupts(|| {
        MOUSE.lock().set_bounds(width, height);
    });
}

pub fn mouse_position() -> (i32, i32, bool, bool, bool) {
    interrupts::without_interrupts(|| {
        let m = MOUSE.lock();
        (m.x, m.y, m.left, m.right, m.middle)
    })
}

/// Initializes the 8042 PS/2 auxiliary mouse device and enables IRQ12.
pub fn init_ps2_mouse() {
    // SAFETY: Standard 8042 PS/2 controller ports 0x60 and 0x64 during boot init.
    unsafe {
        wait_write();
        Port::<u8>::new(0x64).write(0xA8); // Enable auxiliary (mouse) port

        wait_write();
        Port::<u8>::new(0x64).write(0x20); // Read controller config byte
        wait_read();
        let mut status = Port::<u8>::new(0x60).read();
        status |= 0x02; // Enable IRQ12
        status &= !0x20; // Clear disable-mouse-clock bit

        wait_write();
        Port::<u8>::new(0x64).write(0x60); // Write controller config byte
        wait_write();
        Port::<u8>::new(0x60).write(status);

        // Set defaults (0xF6) and enable data reporting (0xF4)
        mouse_write(0xF6);
        let _ = mouse_read();
        mouse_write(0xF4);
        let _ = mouse_read();
    }
}

unsafe fn wait_write() {
    let mut port = Port::<u8>::new(0x64);
    for _ in 0..100_000 {
        if (port.read() & 0x02) == 0 {
            return;
        }
    }
}

unsafe fn wait_read() {
    let mut port = Port::<u8>::new(0x64);
    for _ in 0..100_000 {
        if (port.read() & 0x01) != 0 {
            return;
        }
    }
}

unsafe fn mouse_write(val: u8) {
    wait_write();
    Port::<u8>::new(0x64).write(0xD4);
    wait_write();
    Port::<u8>::new(0x60).write(val);
}

unsafe fn mouse_read() -> u8 {
    wait_read();
    Port::<u8>::new(0x60).read()
}
