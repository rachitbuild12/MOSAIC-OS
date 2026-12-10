pub mod gdt;
pub mod idt;
pub mod pic;

use crate::serial_println;

pub fn init() {
    gdt::init();
    serial_println!("[CPU] GDT + TSS (IST0 double-fault stack) loaded");

    idt::init();
    serial_println!("[CPU] IDT exception & IRQ handlers loaded");

    pic::init();
    serial_println!("[CPU] 8259 PIC remapped (32..47) + PIT timer configured at ~100 Hz");
}
