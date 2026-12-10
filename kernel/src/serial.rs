use core::fmt::{self, Write};
use mosaic_abi::{KernelLogger, LogLevel};
use spin::Mutex;
use x86_64::instructions::interrupts;
use x86_64::instructions::port::Port;

const COM1_BASE: u16 = 0x3F8;

pub struct SerialPort {
    base: u16,
    initialized: bool,
}

impl SerialPort {
    const fn new(base: u16) -> Self {
        Self {
            base,
            initialized: false,
        }
    }

    pub fn init(&mut self) {
        if self.initialized {
            return;
        }
        // SAFETY: Standard x86 COM1 UART I/O ports (0x3F8..0x3FD).
        unsafe {
            Port::<u8>::new(self.base + 1).write(0x00); // Disable interrupts
            Port::<u8>::new(self.base + 3).write(0x80); // Enable DLAB
            Port::<u8>::new(self.base).write(0x01); // 115200 baud (divisor = 1)
            Port::<u8>::new(self.base + 1).write(0x00);
            Port::<u8>::new(self.base + 3).write(0x03); // 8 bits, no parity, 1 stop bit
            Port::<u8>::new(self.base + 2).write(0xC7); // Enable FIFO, clear, 14-byte threshold
            Port::<u8>::new(self.base + 4).write(0x0B); // IRQs enabled, RTS/DSR set
        }
        self.initialized = true;
    }

    fn is_transmit_empty(&self) -> bool {
        // SAFETY: Reading COM1 Line Status Register (offset +5).
        unsafe { Port::<u8>::new(self.base + 5).read() & 0x20 != 0 }
    }

    pub fn write_byte(&mut self, byte: u8) {
        if !self.initialized {
            self.init();
        }
        while !self.is_transmit_empty() {
            core::hint::spin_loop();
        }
        // SAFETY: Writing byte to COM1 THR (offset +0).
        unsafe {
            Port::<u8>::new(self.base).write(byte);
        }
    }
}

impl Write for SerialPort {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for byte in s.bytes() {
            if byte == b'\n' {
                self.write_byte(b'\r');
            }
            self.write_byte(byte);
        }
        Ok(())
    }
}

pub static SERIAL1: Mutex<SerialPort> = Mutex::new(SerialPort::new(COM1_BASE));

pub fn init() {
    interrupts::without_interrupts(|| {
        SERIAL1.lock().init();
    });
}

#[doc(hidden)]
pub fn _print(args: fmt::Arguments<'_>) {
    // Disable interrupts while holding SERIAL1 so ISRs or panics do not deadlock.
    interrupts::without_interrupts(|| {
        let mut port = SERIAL1.lock();
        let _ = port.write_fmt(args);
    });
}

#[macro_export]
macro_rules! serial_print {
    ($($arg:tt)*) => {
        $crate::serial::_print(format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! serial_println {
    () => ($crate::serial_print!("\n"));
    ($fmt:expr) => ($crate::serial_print!(concat!($fmt, "\n")));
    ($fmt:expr, $($arg:tt)*) => ($crate::serial_print!(concat!($fmt, "\n"), $($arg)*));
}

pub struct SerialLogger;

impl KernelLogger for SerialLogger {
    fn log(&self, level: LogLevel, module: &str, message: &str) {
        let tag = match level {
            LogLevel::Error => "ERROR",
            LogLevel::Warn => "WARN",
            LogLevel::Info => "INFO",
            LogLevel::Debug => "DEBUG",
            LogLevel::Trace => "TRACE",
        };
        serial_println!("[{}][{}] {}", tag, module, message);
    }
}
