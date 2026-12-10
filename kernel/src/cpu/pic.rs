use pic8259::ChainedPics;
use spin::Mutex;
use x86_64::instructions::port::Port;

pub const PIC_1_OFFSET: u8 = 32;
pub const PIC_2_OFFSET: u8 = PIC_1_OFFSET + 8;

pub const TIMER_IRQ_VECTOR: u8 = PIC_1_OFFSET;
pub const KEYBOARD_IRQ_VECTOR: u8 = PIC_1_OFFSET + 1;
pub const MOUSE_IRQ_VECTOR: u8 = PIC_2_OFFSET + 4;

// SAFETY: Standard PC/AT 8259 PIC offsets remapped to 32..47 to avoid CPU exceptions 0..31.
pub static PICS: Mutex<ChainedPics> =
    Mutex::new(unsafe { ChainedPics::new(PIC_1_OFFSET, PIC_2_OFFSET) });

/// Initialize 8259 PIC (unmasking IRQ0 timer, IRQ1 keyboard, IRQ2 cascade, IRQ12 mouse)
/// and configure PIT channel 0 to ~100 Hz.
pub fn init() {
    // SAFETY: Initializing remapped 8259 PICs and programming PIT channel 0 (ports 0x40, 0x43).
    unsafe {
        let mut pics = PICS.lock();
        pics.initialize();
        // Master: unmask IRQ0 (timer), IRQ1 (keyboard), IRQ2 (slave cascade).
        // Slave: unmask IRQ12 (PS/2 mouse, line 4 on slave).
        pics.write_masks(0b1111_1000, 0b1110_1111);

        // PIT oscillator = 1,193,182 Hz; divisor 11,931 => ~100.006 Hz.
        let divisor: u16 = 11_931;
        Port::<u8>::new(0x43).write(0x36); // Channel 0, lobyte/hibyte, rate generator
        Port::<u8>::new(0x40).write((divisor & 0xFF) as u8);
        Port::<u8>::new(0x40).write((divisor >> 8) as u8);
    }
}

#[inline]
pub fn end_of_interrupt(vector: u8) {
    // Lock-free EOI directly to 8259 PIC command ports (0x20 master, 0xA0 slave).
    // Avoids acquiring `PICS` mutex inside interrupt context.
    // SAFETY: Standard x86 8259 PIC EOI (0x20) command.
    unsafe {
        if vector >= PIC_2_OFFSET {
            Port::<u8>::new(0xA0).write(0x20);
        }
        Port::<u8>::new(0x20).write(0x20);
    }
}
