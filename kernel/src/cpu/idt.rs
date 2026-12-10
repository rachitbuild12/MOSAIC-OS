use core::arch::naked_asm;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Lazy;
use x86_64::registers::control::Cr2;
use x86_64::structures::idt::{InterruptDescriptorTable, InterruptStackFrame, PageFaultErrorCode};
use x86_64::VirtAddr;

use super::{gdt, pic};
use crate::{power, serial_println};

pub static TIMER_TICKS: AtomicU64 = AtomicU64::new(0);
pub static BREAKPOINT_COUNT: AtomicU64 = AtomicU64::new(0);

/// Wraps a normal `extern "C" fn(&InterruptStackFrame)` in a naked x86-64 ISR stub
/// that preserves all volatile registers, aligns the stack to 16 bytes for SysV ABI,
/// and returns via `iretq`. Compiles on stable Rust without `abi_x86_interrupt`.
macro_rules! isr_no_err {
    ($wrapper:ident, $inner:ident) => {
        #[unsafe(naked)]
        unsafe extern "C" fn $wrapper() {
            naked_asm!(
                "push rax",
                "push rcx",
                "push rdx",
                "push rsi",
                "push rdi",
                "push r8",
                "push r9",
                "push r10",
                "push r11",
                // 9 pushed regs (72 bytes) + 5 CPU-pushed qwords (40 bytes) = 112 bytes = 16*7 (16-byte aligned!)
                // RDI = pointer to InterruptStackFrame at [rsp + 72]
                "lea rdi, [rsp + 72]",
                "call {handler}",
                "pop r11",
                "pop r10",
                "pop r9",
                "pop r8",
                "pop rdi",
                "pop rsi",
                "pop rdx",
                "pop rcx",
                "pop rax",
                "iretq",
                handler = sym $inner,
            );
        }
    };
}

/// Wraps `extern "C" fn(&InterruptStackFrame, u64)` for exceptions that push an error code.
macro_rules! isr_with_err {
    ($wrapper:ident, $inner:ident) => {
        #[unsafe(naked)]
        unsafe extern "C" fn $wrapper() {
            naked_asm!(
                "push rax",
                "push rcx",
                "push rdx",
                "push rsi",
                "push rdi",
                "push r8",
                "push r9",
                "push r10",
                "push r11",
                // 9 pushed regs (72 bytes) + error_code (8 bytes) + 5 CPU-pushed qwords (40 bytes) = 120 bytes.
                // Subtract 8 bytes so RSP is 16-byte aligned before `call`.
                "sub rsp, 8",
                // RSI = error_code at [rsp + 80]
                "mov rsi, [rsp + 80]",
                // RDI = pointer to InterruptStackFrame at [rsp + 88]
                "lea rdi, [rsp + 88]",
                "call {handler}",
                "add rsp, 8",
                "pop r11",
                "pop r10",
                "pop r9",
                "pop r8",
                "pop rdi",
                "pop rsi",
                "pop rdx",
                "pop rcx",
                "pop rax",
                // Pop CPU-pushed error code before iretq
                "add rsp, 8",
                "iretq",
                handler = sym $inner,
            );
        }
    };
}

isr_no_err!(divide_error_isr, divide_error_handler);
isr_no_err!(breakpoint_isr, breakpoint_handler);
isr_no_err!(invalid_opcode_isr, invalid_opcode_handler);
isr_with_err!(general_protection_fault_isr, general_protection_fault_handler);
isr_with_err!(page_fault_isr, page_fault_handler);
isr_with_err!(double_fault_isr, double_fault_handler);
isr_no_err!(timer_isr, timer_interrupt_handler);
isr_no_err!(keyboard_isr, keyboard_interrupt_handler);
isr_no_err!(mouse_isr, mouse_interrupt_handler);

static IDT: Lazy<InterruptDescriptorTable> = Lazy::new(|| {
    let mut idt = InterruptDescriptorTable::new();
    // SAFETY: Each naked ISR wrapper preserves registers, aligns the stack, and ends with `iretq`.
    unsafe {
        idt.divide_error
            .set_handler_addr(VirtAddr::new(divide_error_isr as *const () as u64));
        idt.breakpoint
            .set_handler_addr(VirtAddr::new(breakpoint_isr as *const () as u64));
        idt.invalid_opcode
            .set_handler_addr(VirtAddr::new(invalid_opcode_isr as *const () as u64));
        idt.general_protection_fault
            .set_handler_addr(VirtAddr::new(general_protection_fault_isr as *const () as u64));
        idt.page_fault
            .set_handler_addr(VirtAddr::new(page_fault_isr as *const () as u64));
        idt.double_fault
            .set_handler_addr(VirtAddr::new(double_fault_isr as *const () as u64))
            .set_stack_index(gdt::DOUBLE_FAULT_IST_INDEX);

        idt[pic::TIMER_IRQ_VECTOR].set_handler_addr(VirtAddr::new(timer_isr as *const () as u64));
        idt[pic::KEYBOARD_IRQ_VECTOR]
            .set_handler_addr(VirtAddr::new(keyboard_isr as *const () as u64));
        idt[pic::MOUSE_IRQ_VECTOR].set_handler_addr(VirtAddr::new(mouse_isr as *const () as u64));
    }
    idt
});

pub fn init() {
    IDT.load();
}

extern "C" fn divide_error_handler(stack_frame: &InterruptStackFrame) {
    serial_println!("[EXC] DIVIDE ERROR (#DE)\n{:#?}", stack_frame);
    power::halt_forever();
}

extern "C" fn breakpoint_handler(stack_frame: &InterruptStackFrame) {
    BREAKPOINT_COUNT.fetch_add(1, Ordering::Relaxed);
    serial_println!(
        "[EXC] BREAKPOINT (#BP) at RIP=0x{:016x}, CS=0x{:x}, RFLAGS=0x{:x}",
        stack_frame.instruction_pointer.as_u64(),
        stack_frame.code_segment.0,
        stack_frame.cpu_flags.bits()
    );
}

extern "C" fn invalid_opcode_handler(stack_frame: &InterruptStackFrame) {
    serial_println!("[EXC] INVALID OPCODE (#UD)\n{:#?}", stack_frame);
    power::halt_forever();
}

extern "C" fn general_protection_fault_handler(
    stack_frame: &InterruptStackFrame,
    error_code: u64,
) {
    serial_println!(
        "[EXC] GENERAL PROTECTION FAULT (#GP) error_code=0x{:x}\n{:#?}",
        error_code,
        stack_frame
    );
    power::halt_forever();
}

extern "C" fn page_fault_handler(stack_frame: &InterruptStackFrame, error_code: u64) {
    let cr2 = Cr2::read_raw();
    let pf_err = PageFaultErrorCode::from_bits_truncate(error_code);
    serial_println!(
        "[EXC] PAGE FAULT (#PF) CR2=0x{:016x} RIP=0x{:016x} RSP=0x{:016x} err={:?}",
        cr2,
        stack_frame.instruction_pointer.as_u64(),
        stack_frame.stack_pointer.as_u64(),
        pf_err
    );
    power::halt_forever();
}

extern "C" fn double_fault_handler(stack_frame: &InterruptStackFrame, error_code: u64) -> ! {
    serial_println!(
        "[EXC] DOUBLE FAULT (#DF) error_code=0x{:x}\n{:#?}",
        error_code,
        stack_frame
    );
    power::halt_forever();
}

/// Timer IRQ0 handler: lock-free atomic increment + PIC EOI.
/// Never allocates on the heap or acquires blocking locks.
extern "C" fn timer_interrupt_handler(_stack_frame: &InterruptStackFrame) {
    TIMER_TICKS.fetch_add(1, Ordering::Relaxed);
    pic::end_of_interrupt(pic::TIMER_IRQ_VECTOR);
}

/// PS/2 Keyboard IRQ1 handler: non-blocking scancode enqueue + PIC EOI.
extern "C" fn keyboard_interrupt_handler(_stack_frame: &InterruptStackFrame) {
    mosaic_drivers::input::handle_keyboard_irq();
    pic::end_of_interrupt(pic::KEYBOARD_IRQ_VECTOR);
}

/// PS/2 Mouse IRQ12 handler: non-blocking packet enqueue + PIC EOI.
extern "C" fn mouse_interrupt_handler(_stack_frame: &InterruptStackFrame) {
    mosaic_drivers::input::handle_mouse_irq();
    pic::end_of_interrupt(pic::MOUSE_IRQ_VECTOR);
}
