use x86_64::instructions::interrupts;
use x86_64::instructions::port::Port;

/// Halt the CPU indefinitely with interrupts disabled.
pub fn halt_forever() -> ! {
    interrupts::disable();
    loop {
        x86_64::instructions::hlt();
    }
}

/// Reboot the machine via the 8042 PS/2 controller reset line,
/// falling back to a triple-fault if 8042 reset does not trigger.
pub fn reboot() -> ! {
    interrupts::disable();

    // Wait for 8042 input buffer empty, then pulse CPU reset (0xFE).
    // SAFETY: Standard x86 PS/2 controller command port 0x64.
    unsafe {
        let mut status_port = Port::<u8>::new(0x64);
        for _ in 0..100_000 {
            if status_port.read() & 0x02 == 0 {
                break;
            }
        }
        status_port.write(0xFE);
    }

    // Brief spin before triple-fault fallback.
    for _ in 0..1_000_000 {
        core::hint::spin_loop();
    }

    // Triple-fault fallback: load null IDT and trigger an interrupt.
    // SAFETY: Intentional triple fault to force hardware reset when 8042 fails.
    unsafe {
        let null_idt = x86_64::structures::DescriptorTablePointer {
            limit: 0,
            base: x86_64::VirtAddr::zero(),
        };
        x86_64::instructions::tables::lidt(&null_idt);
        core::arch::asm!("int3", options(noreturn));
    }
}
