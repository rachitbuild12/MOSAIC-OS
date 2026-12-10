#![no_std]
#![no_main]

extern crate alloc;

mod boot;
mod cpu;
mod memory;
mod power;
mod serial;
mod task;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::panic::PanicInfo;
use core::sync::atomic::Ordering;
use core::task::Poll;
use mosaic_abi::{
    BlockDevice, Canvas, Color, FrameAllocator, FramebufferInfo, InputEvent, KernelLogger,
    LogLevel, NodeKind, OsError, Rect, Vfs,
};
use mosaic_desktop::backbuffer::BackbufferCanvas;
use mosaic_desktop::desktop::Desktop;
use mosaic_drivers::ata::{AtaDrive, AtaPioDevice};
use mosaic_drivers::framebuffer::Framebuffer;
use mosaic_drivers::input::{self, BoundedEventQueue, MouseState, EVENT_QUEUE_CAPACITY};
use mosaic_storage::{app_data, PersistentVfs, SeekWhence};
use x86_64::instructions::interrupts;
use x86_64::VirtAddr;

#[no_mangle]
pub extern "C" fn _start() -> ! {
    serial::init();
    serial_println!("==========================================");
    serial_println!("  MOSAIC OS Kernel v0.1.0 (x86_64 Limine)");
    serial_println!("==========================================");

    let logger = serial::SerialLogger;
    logger.log(LogLevel::Info, "boot", "COM1 serial initialized");

    let boot_info = match boot::validate_and_collect() {
        Ok(info) => info,
        Err(reason) => {
            serial_println!("[BOOT][FATAL] Boot validation failed: {}", reason);
            power::halt_forever();
        }
    };

    serial_println!(
        "[BOOT] Limine rev={}, HHDM=0x{:016x}, kernel_phys=0x{:016x}, kernel_virt=0x{:016x}",
        boot_info.limine_revision,
        boot_info.hhdm_offset,
        boot_info.kernel_phys_base,
        boot_info.kernel_virt_base
    );

    if let Some(fb) = boot_info.framebuffer {
        serial_println!(
            "[BOOT] Framebuffer: {}x{} ({} bpp, pitch={}, addr=0x{:016x})",
            fb.width,
            fb.height,
            fb.bpp,
            fb.pitch,
            fb.addr
        );
    } else {
        serial_println!("[BOOT] Framebuffer: not provided (serial-only mode)");
    }

    cpu::init();

    if let Err(err) = memory::init(&boot_info) {
        serial_println!("[MEM][FATAL] Memory initialization failed: {:?}", err);
        power::halt_forever();
    }

    input::init_ps2_mouse();
    serial_println!("[INPUT] PS/2 keyboard (IRQ1) and mouse (IRQ12) initialized");

    let mut fb = boot_info.framebuffer.and_then(|fb_info| {
        input::set_mouse_bounds(fb_info.width, fb_info.height);
        match Framebuffer::new(fb_info) {
            Ok(fb) => {
                serial_println!(
                    "[GFX] Framebuffer validated ({}x{}, {} bpp)",
                    fb_info.width,
                    fb_info.height,
                    fb_info.bpp
                );
                Some(fb)
            }
            Err(e) => {
                serial_println!("[GFX][WARN] Framebuffer validation failed: {:?}", e);
                None
            }
        }
    });

    run_self_tests(boot_info.kernel_virt_base, fb.as_mut(), boot_info.framebuffer);

    serial_println!("[OK] MOSAIC OS kernel initialization and self-tests complete.");

    #[cfg(feature = "test-reboot")]
    {
        serial_println!("[TEST] Triggering system reboot (test-reboot feature)...");
        power::reboot();
    }

    #[cfg(not(feature = "test-reboot"))]
    {
        if let (Some(fb), Some(fb_info)) = (fb.as_mut(), boot_info.framebuffer) {
            let mut backbuffer = BackbufferCanvas::new(fb_info.width, fb_info.height);
            let mut desktop = Desktop::new(fb_info.width, fb_info.height);
            let _ = desktop.launch_app("org.mosaic.terminal");
            desktop.set_uptime_ticks(
                cpu::idt::TIMER_TICKS.load(Ordering::Relaxed),
                memory::current_stats(),
            );
            desktop.render(&mut backbuffer);
            backbuffer.present(fb);

            serial_println!("[DESKTOP] Native graphical desktop active.");
            let mut last_sec = cpu::idt::TIMER_TICKS.load(Ordering::Relaxed) / 100;

            loop {
                let mut dirty = false;
                while let Some(ev) = input::pop_event() {
                    let abs_mouse = match ev {
                        InputEvent::Mouse(_) => {
                            let (mx, my, _, _, _) = input::mouse_position();
                            Some((mx, my))
                        }
                        _ => None,
                    };
                    desktop.handle_input(ev, abs_mouse);
                    dirty = true;
                }

                let ticks = cpu::idt::TIMER_TICKS.load(Ordering::Relaxed);
                let cur_sec = ticks / 100;
                if cur_sec != last_sec {
                    last_sec = cur_sec;
                    desktop.set_uptime_ticks(ticks, memory::current_stats());
                    dirty = true;
                }

                if dirty {
                    desktop.render(&mut backbuffer);
                    backbuffer.present(fb);
                }

                x86_64::instructions::hlt();
            }
        } else {
            serial_println!("[BOOT] System ready (serial-only mode).");
            loop {
                x86_64::instructions::hlt();
            }
        }
    }
}

fn run_self_tests(
    kernel_virt_base: u64,
    fb_opt: Option<&mut Framebuffer>,
    fb_info_opt: Option<FramebufferInfo>,
) {
    serial_println!("[TEST] Running kernel, memory, and CPU self-tests...");

    // 1. Physical frame allocator test
    {
        let mut alloc = memory::FRAME_ALLOCATOR.lock();
        let before = alloc.stats();

        let f1 = alloc.allocate_frame().expect("alloc frame 1");
        let f2 = alloc.allocate_frame().expect("alloc frame 2");
        assert_ne!(f1, f2);
        assert!(f1.start_address() >= 0x10_0000);
        assert!(f2.start_address() >= 0x10_0000);

        // SAFETY: `f1` and `f2` were just allocated above and are not aliased.
        unsafe {
            alloc.deallocate_frame(f1).expect("free frame 1");
            alloc.deallocate_frame(f2).expect("free frame 2");
        }
        let after = alloc.stats();
        assert_eq!(before.allocated_bytes, after.allocated_bytes);
        serial_println!(
            "[TEST] Frame allocator PASS (f1=0x{:x}, f2=0x{:x}, freed cleanly)",
            f1.start_address(),
            f2.start_address()
        );
    }

    // 2. Heap allocation + OOM error handling test
    {
        let boxed = Box::new(0x4D4F_5341_4943_u64);
        assert_eq!(*boxed, 0x4D4F_5341_4943_u64);

        let mut vec = Vec::new();
        for i in 0..32u32 {
            vec.push(i * 2);
        }
        assert_eq!(vec.len(), 32);
        assert_eq!(vec[31], 62);

        let mut oom_vec: Vec<u8> = Vec::new();
        let oom_res = oom_vec
            .try_reserve(usize::MAX / 2)
            .map_err(|_| OsError::OutOfMemory);
        assert_eq!(oom_res, Err(OsError::OutOfMemory));
        serial_println!("[TEST] Heap allocator + OOM handling PASS");
    }

    // 3. Page-table inspection test
    {
        let guard = memory::PAGE_TABLE.lock();
        let mapper = guard.as_ref().expect("page table initialized");
        let k_phys = memory::paging::translate_addr(mapper, VirtAddr::new(kernel_virt_base));
        let h_phys =
            memory::paging::translate_addr(mapper, VirtAddr::new(memory::heap::HEAP_START));
        assert!(k_phys.is_some());
        assert!(h_phys.is_some());
        serial_println!(
            "[TEST] Page-table translation PASS (kernel_virt->0x{:x}, heap_virt->0x{:x})",
            k_phys.unwrap().as_u64(),
            h_phys.unwrap().as_u64()
        );
    }

    // 4. Breakpoint exception diagnostics test
    {
        let before = cpu::idt::BREAKPOINT_COUNT.load(Ordering::Relaxed);
        x86_64::instructions::interrupts::int3();
        let after = cpu::idt::BREAKPOINT_COUNT.load(Ordering::Relaxed);
        assert_eq!(after, before + 1);
        serial_println!("[TEST] Exception handler (#BP) PASS (count={})", after);
    }

    // 5. Cooperative task foundation test
    {
        struct CounterTask {
            remaining: u8,
        }
        impl task::CooperativeTask for CounterTask {
            fn name(&self) -> &'static str {
                "counter-check"
            }
            fn poll(&mut self) -> Poll<()> {
                if self.remaining == 0 {
                    Poll::Ready(())
                } else {
                    self.remaining -= 1;
                    Poll::Pending
                }
            }
        }

        let mut exec = task::CooperativeExecutor::new();
        exec.spawn(Box::new(CounterTask { remaining: 2 }));
        exec.spawn(Box::new(CounterTask { remaining: 1 }));
        let done = exec.run_until_idle(16);
        assert_eq!(done, 2);
        serial_println!(
            "[TEST] Cooperative task foundation PASS (completed={})",
            done
        );
    }

    // 6. Timer IRQ0 real ticks test
    {
        let start_ticks = cpu::idt::TIMER_TICKS.load(Ordering::Relaxed);
        interrupts::enable();
        while cpu::idt::TIMER_TICKS.load(Ordering::Relaxed) < start_ticks + 10 {
            x86_64::instructions::hlt();
        }
        let end_ticks = cpu::idt::TIMER_TICKS.load(Ordering::Relaxed);
        serial_println!(
            "[TEST] PIT Timer IRQ0 PASS (ticks: {} -> {})",
            start_ticks,
            end_ticks
        );
    }

    // 7. Framebuffer rendering, pixel colors, and clipping test
    if let (Some(fb), Some(fb_info)) = (fb_opt, fb_info_opt) {
        let bg = Color { r: 18, g: 24, b: 36 };
        let header = Color { r: 34, g: 82, b: 140 };
        let accent = Color { r: 80, g: 200, b: 120 };
        let white = Color { r: 240, g: 244, b: 248 };

        fb.clear(bg);
        fb.fill_rect(
            Rect {
                x: 0,
                y: 0,
                width: fb_info.width,
                height: 32,
            },
            header,
        );
        fb.draw_text(12, 12, "MOSAIC OS v0.1.0 - Framebuffer & Input Verified", white, None);

        // Bordered panel + diagonal line
        let panel = Rect {
            x: 24,
            y: 56,
            width: 320,
            height: 140,
        };
        fb.draw_rect(panel, accent);
        fb.draw_line(24, 56, 343, 195, accent);
        fb.draw_text(36, 72, "Your system. Your rules.", white, None);

        // Clipping verification: restrict clip to [400..440, 80..120] and draw [390..460, 70..140]
        fb.set_clip(Rect {
            x: 400,
            y: 80,
            width: 40,
            height: 40,
        });
        fb.fill_rect(
            Rect {
                x: 390,
                y: 70,
                width: 70,
                height: 70,
            },
            accent,
        );
        fb.reset_clip();

        let inside = fb.get_pixel_rgb(410, 90);
        let outside = fb.get_pixel_rgb(395, 75);
        assert_eq!(inside, Some(accent));
        assert_eq!(outside, Some(bg));
        serial_println!("[TEST] Framebuffer pixel color & clipping PASS");
    } else {
        serial_println!("[TEST] Framebuffer skipped (no Limine framebuffer)");
    }

    // 8. Input queue overflow & mouse screen-edge bounds test
    {
        let mut q = BoundedEventQueue::new();
        let dummy = InputEvent::Key(mosaic_abi::KeyEvent {
            scancode: 0x1E,
            character: Some('a'),
            state: mosaic_abi::KeyState::Pressed,
        });
        for _ in 0..EVENT_QUEUE_CAPACITY {
            assert!(q.push(dummy));
        }
        assert!(!q.push(dummy));
        assert_eq!(q.len(), EVENT_QUEUE_CAPACITY);
        assert_eq!(q.dropped_count(), 1);

        let mut m = MouseState::new();
        m.set_bounds(800, 600);
        // Move far left/up: header 0x38 (always-1 + x-sign + y-sign) with dx=-120, dy=+120
        // Repeated packets clamp at (0, 0) and never go negative or out of bounds.
        for _ in 0..10 {
            let _ = m.process_byte(0x18);
            let _ = m.process_byte(0x88); // dx = -120
            let _ = m.process_byte(0x78); // dy = +120 (up)
        }
        assert_eq!(m.x, 0);
        assert_eq!(m.y, 0);
        serial_println!("[TEST] Input queue overflow & mouse bounds PASS");
    }

    // 9. Native UI Toolkit verification
    mosaic_ui::self_test::run_ui_toolkit_verification();
    serial_println!("[TEST] Native UI Toolkit PASS");

    // 10. Native Desktop & Window Manager end-to-end verification
    if let Some(fb_info) = fb_info_opt {
        mosaic_desktop::self_test::run_desktop_verification(
            fb_info.width,
            fb_info.height,
            memory::current_stats(),
            cpu::idt::TIMER_TICKS.load(Ordering::Relaxed),
        );
        serial_println!("[TEST] Native Desktop & Window Manager PASS");
    }

    // 11. Persistent ATA PIO + FAT VFS verification
    let (disk_attached, disk_sectors) = run_storage_tests();

    // 12. Service Registry & Bounded IPC verification + live registration
    mosaic_runtime::self_test::run_service_ipc_verification();
    {
        let mut reg = mosaic_runtime::SERVICE_REGISTRY.lock();
        mosaic_runtime::initial_services::register_initial_services(&mut reg)
            .expect("register initial services");
    }
    {
        let mut st = mosaic_runtime::SYSTEM_STATE.lock();
        st.timer_ticks = cpu::idt::TIMER_TICKS.load(Ordering::Relaxed);
        st.memory = memory::current_stats();
        st.disk_attached = disk_attached;
        st.disk_sectors = disk_sectors;
        st.registered_apps = mosaic_desktop::desktop::REGISTERED_APPS.len();
    }
    serial_println!("[TEST] Service Registry & Bounded IPC PASS (5 initial services online)");

    // 13. Declarative Capability Engine & Focus Mode verification
    mosaic_capabilities::self_test::run_capability_engine_verification();
    mosaic_capabilities::install_default_capabilities();
    serial_println!("[TEST] Capability Engine & Focus Mode PASS");

    // 14. MOSAIC Studio (Writer + Sheets) verification
    run_studio_tests(disk_attached);
    serial_println!("[TEST] MOSAIC Studio (Writer .mwd & Sheets .mss) PASS");

    let stats = memory::current_stats();
    serial_println!(
        "[MEM] Post-test stats: usable={} KiB, frame_alloc={} KiB, heap_used={} B / {} KiB",
        stats.total_usable_bytes / 1024,
        stats.allocated_bytes / 1024,
        stats.heap_used_bytes,
        stats.heap_total_bytes / 1024
    );
}

fn run_storage_tests() -> (bool, u64) {
    // Verify missing slave disk returns NotFound cleanly.
    let slave_probe = AtaPioDevice::probe(AtaDrive::PrimarySlave);
    assert!(
        slave_probe.is_err(),
        "PrimarySlave should not exist in standard QEMU config"
    );

    let ata = match AtaPioDevice::probe(AtaDrive::PrimaryMaster) {
        Ok(dev) => {
            serial_println!(
                "[STORAGE] ATA PrimaryMaster detected: {} sectors ({} KiB)",
                dev.block_count(),
                (dev.block_count() * dev.block_size() as u64) / 1024
            );
            dev
        }
        Err(err) => {
            serial_println!(
                "[STORAGE] No ATA PrimaryMaster disk attached ({:?}); missing-disk check PASS",
                err
            );
            return (false, 0);
        }
    };

    let sectors = ata.block_count();

    assert_eq!(ata.block_size(), 512);
    let mut oob_buf = [0u8; 512];
    assert_eq!(
        ata.read_block(u64::MAX, &mut oob_buf),
        Err(OsError::InvalidArgument)
    );

    let mut vfs = PersistentVfs::mount(ata).expect("mount FAT filesystem");
    serial_println!("[STORAGE] FAT VFS mounted on ATA PrimaryMaster");

    // Invalid paths & missing file checks
    assert_eq!(vfs.stat(""), Err(OsError::InvalidArgument));
    assert_eq!(vfs.stat("/../escape"), Err(OsError::InvalidArgument));
    assert_eq!(vfs.stat("/no_such_dir/x.txt"), Err(OsError::NotFound));

    // Directory, create, seek, write, read, rename, delete, flush checks
    vfs.ensure_dir("/tmp").expect("create /tmp");
    vfs.create_file("/tmp/a.txt").expect("create /tmp/a.txt");
    vfs.write_seek("/tmp/a.txt", SeekWhence::Start(0), b"HELLO-MOSAIC", false)
        .expect("write_seek");
    let mut seek_buf = [0u8; 6];
    let n = vfs
        .read_seek("/tmp/a.txt", SeekWhence::Start(6), &mut seek_buf)
        .expect("read_seek");
    assert_eq!(&seek_buf[..n], b"MOSAIC");

    vfs.rename("/tmp/a.txt", "/tmp/b.txt").expect("rename");
    let (kind, size) = vfs.stat("/tmp/b.txt").expect("stat renamed");
    assert_eq!(kind, NodeKind::File);
    assert_eq!(size, 12);

    let entries = vfs.list_dir("/tmp").expect("list /tmp");
    assert!(entries.iter().any(|e| e.name.eq_ignore_ascii_case("b.txt")));

    vfs.delete("/tmp/b.txt").expect("delete /tmp/b.txt");
    vfs.delete("/tmp").expect("delete /tmp");
    vfs.flush().expect("flush");
    serial_println!("[TEST] VFS operations (dir/create/seek/rename/delete/flush/errors) PASS");

    // Cross-boot persistence test
    const EXPECTED: &str = "MOSAIC-PERSIST-VERIFIED-2026";
    if vfs.stat("/docs/persist.txt").is_ok() {
        let data = vfs.read_all("/docs/persist.txt", 4096).expect("read persist.txt");
        let text = core::str::from_utf8(&data).expect("utf8 persist.txt");
        assert_eq!(text, EXPECTED);

        let writer = app_data::load_writer_doc(&vfs, "notes.txt").expect("load writer doc");
        assert_eq!(writer, "Persistent Writer Document");
        let sheet = app_data::load_sheets_doc(&vfs, "budget.csv").expect("load sheet doc");
        assert_eq!(sheet, "Item,Cost\nQEMU,0\n");
        let bms = app_data::load_browser_bookmarks(&vfs).expect("load bookmarks");
        assert!(bms.contains("mosaic.local"));
        let hist = app_data::load_browser_history(&vfs).expect("load history");
        assert!(hist.contains("mosaic.local"));
        let cfg = app_data::load_user_settings(&vfs).expect("load settings");
        assert_eq!(cfg, "theme=graphite-teal\n");
        let appd = app_data::load_app_data(&vfs, "state.bin").expect("load app data");
        assert_eq!(&appd, b"MOSAIC-APP-STATE");

        serial_println!("[STORAGE] RUN2: Readback from persistent disk EXACT MATCH!");
    } else {
        app_data::ensure_system_dirs(&vfs).expect("ensure system dirs");
        app_data::save_writer_doc(&mut vfs, "notes.txt", "Persistent Writer Document")
            .expect("save writer doc");
        app_data::save_sheets_doc(&mut vfs, "budget.csv", "Item,Cost\nQEMU,0\n")
            .expect("save sheet doc");
        app_data::save_browser_bookmarks(&mut vfs, "mosaic.local\n").expect("save bookmarks");
        app_data::append_browser_history(&vfs, "http://mosaic.local/docs").expect("append history");
        app_data::save_user_settings(&mut vfs, "theme=graphite-teal\n").expect("save settings");
        app_data::save_app_data(&mut vfs, "state.bin", b"MOSAIC-APP-STATE").expect("save app data");
        vfs.write_file("/docs/persist.txt", EXPECTED.as_bytes())
            .expect("write persist.txt");
        vfs.flush().expect("flush persist.txt");
        serial_println!("[STORAGE] RUN1: Wrote and flushed /docs/persist.txt & app data");
    }
    mosaic_storage::install_global_vfs(vfs);
    (true, sectors)
}

fn run_studio_tests(disk_attached: bool) {
    use mosaic_app_sheets::formula::SheetError;
    use mosaic_app_sheets::model::{CellValue, SheetDocument};
    use mosaic_app_writer::model::{HeadingStyle, TextStyle, WriterDocument};

    // 1. Writer: create, edit, format, find/replace, serialize/parse, VFS save & reopen
    let mut doc = WriterDocument::new();
    doc.set_heading(HeadingStyle::H1);
    for ch in "Hello MOSAIC".chars() {
        doc.insert_char(ch);
    }
    doc.apply_style_to_current_paragraph(TextStyle {
        bold: true,
        italic: false,
        underline: true,
    });
    doc.split_paragraph();
    for ch in "Draft note".chars() {
        doc.insert_char(ch);
    }
    assert_eq!(doc.find_and_replace("Draft", "Final"), 1);
    assert!(doc.modified);
    assert_eq!(doc.to_plain_text(), "Hello MOSAIC\nFinal note");

    let mwd_raw = doc.to_mwd();
    let parsed_doc = WriterDocument::from_mwd(&mwd_raw).expect("parse mwd");
    assert_eq!(parsed_doc.paragraphs.len(), 2);
    assert_eq!(parsed_doc.paragraphs[0].style, HeadingStyle::H1);
    assert_eq!(parsed_doc.to_plain_text(), "Hello MOSAIC\nFinal note");

    if disk_attached {
        doc.save_to_vfs("/docs/studio.mwd").expect("save writer .mwd");
        assert!(!doc.modified);
        let mut reopened = WriterDocument::new();
        reopened
            .open_from_vfs("/docs/studio.mwd")
            .expect("reopen writer .mwd");
        assert_eq!(reopened.to_plain_text(), "Hello MOSAIC\nFinal note");
        assert_eq!(reopened.paragraphs[0].style, HeadingStyle::H1);
    }

    // 2. Sheets: values, operator precedence, aggregates, errors, .mss & CSV, VFS save & reopen
    let mut sheet = SheetDocument::new();
    sheet.set_cell_raw(0, 0, "10").unwrap(); // A1
    sheet.set_cell_raw(1, 0, "20").unwrap(); // A2
    sheet.set_cell_raw(2, 0, "30").unwrap(); // A3
    sheet.set_cell_raw(0, 1, "2").unwrap(); // B1
    sheet.set_cell_raw(0, 2, "=A1+B1*2").unwrap(); // C1 = 14
    sheet.set_cell_raw(1, 2, "=SUM(A1:A3)").unwrap(); // C2 = 60
    sheet.set_cell_raw(2, 2, "=AVERAGE(A1:A3)").unwrap(); // C3 = 20
    sheet.set_cell_raw(3, 2, "=MIN(A1:A3)").unwrap(); // C4 = 10
    sheet.set_cell_raw(4, 2, "=MAX(A1:A3)").unwrap(); // C5 = 30
    sheet.set_cell_raw(5, 2, "=COUNT(A1:A3)").unwrap(); // C6 = 3

    assert_eq!(sheet.cells[0][2].value, CellValue::Number(14.0));
    assert_eq!(sheet.cells[1][2].value, CellValue::Number(60.0));
    assert_eq!(sheet.cells[2][2].value, CellValue::Number(20.0));
    assert_eq!(sheet.cells[3][2].value, CellValue::Number(10.0));
    assert_eq!(sheet.cells[4][2].value, CellValue::Number(30.0));
    assert_eq!(sheet.cells[5][2].value, CellValue::Number(3.0));

    // Error handling: div-by-zero, bad ref, cycle
    sheet.set_cell_raw(0, 3, "=1/0").unwrap();
    assert_eq!(sheet.cells[0][3].value, CellValue::Error(SheetError::DivZero));
    sheet.set_cell_raw(1, 3, "=Z99").unwrap();
    assert_eq!(sheet.cells[1][3].value, CellValue::Error(SheetError::BadRef));
    sheet.set_cell_raw(2, 3, "=D4").unwrap();
    sheet.set_cell_raw(3, 3, "=D3").unwrap();
    assert_eq!(sheet.cells[2][3].value, CellValue::Error(SheetError::Cycle));

    let csv = sheet.to_csv();
    assert!(csv.contains("10,2,14"));

    if disk_attached {
        sheet.save_to_vfs("/sheets/studio.mss").expect("save sheet .mss");
        assert!(!sheet.modified);
        let mut reopened_sheet = SheetDocument::new();
        reopened_sheet
            .open_from_vfs("/sheets/studio.mss")
            .expect("reopen sheet .mss");
        assert_eq!(reopened_sheet.cells[0][2].value, CellValue::Number(14.0));
        assert_eq!(reopened_sheet.cells[1][2].value, CellValue::Number(60.0));
    }
}

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    serial_println!("[PANIC] {}", info);
    power::halt_forever();
}
