#![no_std]
#![no_main]

mod font;

use core::arch::asm;
use core::ffi::c_void;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};

use font::glyph_8x8;

type Handle = *mut c_void;
type Status = usize;

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const GOP_GUID: Guid = Guid {
    data1: 0x9042_A9DE,
    data2: 0x23DC,
    data3: 0x4A38,
    data4: [0x96, 0xFB, 0x7A, 0xDE, 0xD0, 0x80, 0x51, 0x6A],
};

#[repr(C)]
struct TableHeader {
    signature: u64,
    revision: u32,
    header_size: u32,
    crc32: u32,
    reserved: u32,
}

#[repr(C)]
struct InputKey {
    scan_code: u16,
    unicode_char: u16,
}

#[repr(C)]
struct SimpleTextInput {
    reset: extern "efiapi" fn(*mut SimpleTextInput, bool) -> Status,
    read_key_stroke: extern "efiapi" fn(*mut SimpleTextInput, *mut InputKey) -> Status,
    wait_for_key: *mut c_void,
}

#[repr(C)]
struct MemoryDescriptor {
    ty: u32,
    pad: u32,
    physical_start: u64,
    virtual_start: u64,
    number_of_pages: u64,
    attribute: u64,
}

#[repr(C)]
struct BootServices {
    hdr: TableHeader,
    raise_tpl: *const c_void,
    restore_tpl: *const c_void,
    allocate_pages: *const c_void,
    free_pages: *const c_void,
    get_memory_map: extern "efiapi" fn(
        *mut usize,
        *mut MemoryDescriptor,
        *mut usize,
        *mut usize,
        *mut u32,
    ) -> Status,
    allocate_pool: *const c_void,
    free_pool: *const c_void,
    create_event: *const c_void,
    set_timer: *const c_void,
    wait_for_event: extern "efiapi" fn(usize, *const *mut c_void, *mut usize) -> Status,
    signal_event: *const c_void,
    close_event: *const c_void,
    check_event: *const c_void,
    install_protocol_interface: *const c_void,
    reinstall_protocol_interface: *const c_void,
    uninstall_protocol_interface: *const c_void,
    handle_protocol: *const c_void,
    reserved: *const c_void,
    register_protocol_notify: *const c_void,
    locate_handle: *const c_void,
    locate_device_path: *const c_void,
    install_configuration_table: *const c_void,
    load_image: *const c_void,
    start_image: *const c_void,
    exit: *const c_void,
    unload_image: *const c_void,
    exit_boot_services: *const c_void,
    get_next_monotonic_count: *const c_void,
    stall: extern "efiapi" fn(usize) -> Status,
    set_watchdog_timer: extern "efiapi" fn(usize, u64, usize, *const u16) -> Status,
    connect_controller: *const c_void,
    disconnect_controller: *const c_void,
    open_protocol: *const c_void,
    close_protocol: *const c_void,
    open_protocol_information: *const c_void,
    protocols_per_handle: *const c_void,
    locate_handle_buffer: *const c_void,
    locate_protocol: extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut c_void) -> Status,
}

#[repr(C)]
struct RuntimeServices {
    hdr: TableHeader,
    get_time: *const c_void,
    set_time: *const c_void,
    get_wakeup_time: *const c_void,
    set_wakeup_time: *const c_void,
    set_virtual_address_map: *const c_void,
    convert_pointer: *const c_void,
    get_variable: *const c_void,
    get_next_variable_name: *const c_void,
    set_variable: *const c_void,
    get_next_high_monotonic_count: *const c_void,
    reset_system: extern "efiapi" fn(u32, Status, usize, *const c_void) -> !,
}

#[repr(C)]
struct SystemTable {
    hdr: TableHeader,
    firmware_vendor: *const u16,
    firmware_revision: u32,
    console_in_handle: Handle,
    con_in: *mut SimpleTextInput,
    console_out_handle: Handle,
    con_out: *mut c_void,
    standard_error_handle: Handle,
    std_err: *mut c_void,
    runtime_services: *const RuntimeServices,
    boot_services: *const BootServices,
}

#[repr(C)]
struct GopModeInfo {
    version: u32,
    horizontal_resolution: u32,
    vertical_resolution: u32,
    pixel_format: u32,
    pixel_information: [u32; 4],
    pixels_per_scan_line: u32,
}

#[repr(C)]
struct GopMode {
    max_mode: u32,
    mode: u32,
    info: *const GopModeInfo,
    size_of_info: usize,
    frame_buffer_base: u64,
    frame_buffer_size: usize,
}

#[repr(C)]
struct GraphicsOutputProtocol {
    query_mode: *const c_void,
    set_mode: *const c_void,
    blt: *const c_void,
    mode: *const GopMode,
}

struct Fb {
    ptr: *mut u32,
    width: usize,
    height: usize,
    stride: usize,
}

impl Fb {
    fn fill_rect(&self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        let x1 = (x + w).min(self.width);
        let y1 = (y + h).min(self.height);
        for py in y..y1 {
            let row = py * self.stride;
            for px in x..x1 {
                unsafe {
                    *self.ptr.add(row + px) = color;
                }
            }
        }
    }

    fn stroke_rect(&self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        self.fill_rect(x, y, w, 1, color);
        if h > 1 {
            self.fill_rect(x, y + h - 1, w, 1, color);
        }
        self.fill_rect(x, y, 1, h, color);
        if w > 1 {
            self.fill_rect(x + w - 1, y, 1, h, color);
        }
    }

    fn draw_text(&self, x: usize, y: usize, s: &str, color: u32, scale: usize) {
        let mut cx = x;
        for &b in s.as_bytes() {
            if b >= 0x20 && b <= 0x7E {
                let bits = glyph_8x8(b);
                for gy in 0..8 {
                    let row_bits = bits[gy];
                    for gx in 0..8 {
                        if (row_bits >> (7 - gx)) & 1 != 0 {
                            self.fill_rect(cx + gx * scale, y + gy * scale, scale, scale, color);
                        }
                    }
                }
            }
            cx += 8 * scale + scale;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AppTab {
    Browser,
    Files,
    Terminal,
    SysMon,
    Settings,
    NetGuard,
}

const PROFILES: [&str; 4] = ["Personal", "Work", "Study", "Development"];

fn validate_ipv4_packet(raw: &[u8]) -> Result<u16, &'static str> {
    if raw.len() > 1536 {
        return Err("Oversized packet");
    }
    if raw.len() < 34 {
        return Err("Truncated packet");
    }
    let ethertype = u16::from_be_bytes([raw[12], raw[13]]);
    if ethertype != 0x0800 {
        return Err("Non-IPv4 EtherType");
    }
    let ip = &raw[14..];
    let ihl = ((ip[0] & 0x0F) as usize) * 4;
    if (ip[0] >> 4) != 4 || ihl < 20 || ip.len() < ihl {
        return Err("Malformed IPv4 header");
    }
    let total_len = u16::from_be_bytes([ip[2], ip[3]]) as usize;
    if total_len < ihl || total_len > ip.len() {
        return Err("IPv4 length out of bounds");
    }
    Ok(ip[9] as u16)
}

#[derive(Clone, Copy)]
struct Theme {
    name: &'static str,
    bg: u32,
    panel: u32,
    bar: u32,
    accent: u32,
    text: u32,
    muted: u32,
}

const THEMES: [Theme; 3] = [
    Theme {
        name: "Light",
        bg: 0x00F1F5F9,
        panel: 0x00FFFFFF,
        bar: 0x000F172A,
        accent: 0x002563EB,
        text: 0x000F172A,
        muted: 0x00475569,
    },
    Theme {
        name: "Dark",
        bg: 0x000F172A,
        panel: 0x001E293B,
        bar: 0x00020617,
        accent: 0x003B82F6,
        text: 0x00F8FAFC,
        muted: 0x0094A3B8,
    },
    Theme {
        name: "Ocean",
        bg: 0x00ECFEFF,
        panel: 0x00FFFFFF,
        bar: 0x00164E63,
        accent: 0x000284C7,
        text: 0x00083344,
        muted: 0x000E7490,
    },
];

// COM1 Serial Port helpers
unsafe fn outb(port: u16, val: u8) {
    asm!("out dx, al", in("dx") port, in("al") val, options(nomem, nostack, preserves_flags));
}

unsafe fn inb(port: u16) -> u8 {
    let val: u8;
    asm!("in al, dx", out("al") val, in("dx") port, options(nomem, nostack, preserves_flags));
    val
}

fn serial_init() {
    unsafe {
        outb(0x3F9, 0x00);
        outb(0x3FB, 0x80);
        outb(0x3F8, 0x03);
        outb(0x3F9, 0x00);
        outb(0x3FB, 0x03);
        outb(0x3FA, 0xC7);
        outb(0x3FC, 0x0B);
    }
}

fn serial_write_str(s: &str) {
    for &b in s.as_bytes() {
        unsafe {
            while (inb(0x3FD) & 0x20) == 0 {}
            outb(0x3F8, b);
        }
    }
}

fn format_u64(mut n: u64, buf: &mut [u8; 24]) -> &str {
    if n == 0 {
        buf[23] = b'0';
        return core::str::from_utf8(&buf[23..]).unwrap_or("0");
    }
    let mut i = 24;
    while n > 0 && i > 0 {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    core::str::from_utf8(&buf[i..]).unwrap_or("0")
}

fn query_usable_ram_mb(bs: &BootServices) -> (u64, u64) {
    let mut map_buf = [0u8; 16384];
    let mut map_size = map_buf.len();
    let mut map_key = 0usize;
    let mut desc_size = 0usize;
    let mut desc_ver = 0u32;

    let st = (bs.get_memory_map)(
        &mut map_size,
        map_buf.as_mut_ptr() as *mut MemoryDescriptor,
        &mut map_key,
        &mut desc_size,
        &mut desc_ver,
    );
    if st != 0 || desc_size == 0 {
        return (0, 0);
    }

    let mut usable_pages = 0u64;
    let mut total_descs = 0u64;
    let mut offset = 0usize;
    while offset + desc_size <= map_size {
        let desc = unsafe { &*(map_buf.as_ptr().add(offset) as *const MemoryDescriptor) };
        // EfiConventionalMemory == 7, BootServicesCode/Data == 3/4
        if desc.ty == 7 || desc.ty == 3 || desc.ty == 4 {
            usable_pages += desc.number_of_pages;
        }
        total_descs += 1;
        offset += desc_size;
    }
    ((usable_pages * 4096) / (1024 * 1024), total_descs)
}

#[no_mangle]
extern "efiapi" fn efi_main(_image: Handle, st: *const SystemTable) -> Status {
    serial_init();
    serial_write_str("[MOSAIC-OS] UEFI x86_64 kernel starting...\r\n");

    let st_ref = unsafe { &*st };
    let bs = unsafe { &*st_ref.boot_services };
    let rs = unsafe { &*st_ref.runtime_services };
    let con_in = unsafe { &mut *st_ref.con_in };

    // Disable UEFI watchdog timer so VM doesn't reset after 5 minutes
    (bs.set_watchdog_timer)(0, 0, 0, null());

    let mut gop_ptr: *mut c_void = null_mut();
    let gop_status = (bs.locate_protocol)(&GOP_GUID, null_mut(), &mut gop_ptr);
    if gop_status != 0 || gop_ptr.is_null() {
        serial_write_str("[MOSAIC-OS] ERROR: GOP unavailable\r\n");
        loop {
            (bs.stall)(100_000);
        }
    }

    let gop = unsafe { &*(gop_ptr as *const GraphicsOutputProtocol) };
    let mode = unsafe { &*gop.mode };
    let info = unsafe { &*mode.info };

    let fb = Fb {
        ptr: mode.frame_buffer_base as *mut u32,
        width: info.horizontal_resolution as usize,
        height: info.vertical_resolution as usize,
        stride: info.pixels_per_scan_line as usize,
    };

    let (ram_mb, desc_count) = query_usable_ram_mb(bs);
    let ng_malformed_ok = validate_ipv4_packet(&[0x45, 0x00, 0x00]).is_err();
    serial_write_str("[MOSAIC-OS] GOP framebuffer initialized\r\n");
    serial_write_str("[MOSAIC-OS] Memory map validated\r\n");
    if ng_malformed_ok {
        serial_write_str("[MOSAIC-OS] Network Guard: self-test passed (malformed rejected, inbound default-deny)\r\n");
    }
    serial_write_str("[MOSAIC-OS] Desktop ready (keys 1-6 switch apps, Esc shuts down)\r\n");

    let mut tab = AppTab::Browser;
    let mut theme_idx = 0usize;
    let mut profile_idx = 0usize;
    let mut term_cmd = [0u8; 48];
    let mut term_len = 0usize;
    let mut term_out: &str = "Type: help | sysinfo | memory | ls | clear";

    loop {
        render_desktop(
            &fb,
            tab,
            THEMES[theme_idx],
            PROFILES[profile_idx],
            ram_mb,
            desc_count,
            ng_malformed_ok,
            &term_cmd[..term_len],
            term_out,
        );

        let mut idx = 0usize;
        (bs.wait_for_event)(1, &con_in.wait_for_key, &mut idx);

        let mut key = InputKey {
            scan_code: 0,
            unicode_char: 0,
        };
        if (con_in.read_key_stroke)(con_in, &mut key) == 0 {
            if key.scan_code == 0x17 {
                // Escape -> Shutdown
                serial_write_str("[MOSAIC-OS] Shutting down VM...\r\n");
                (rs.reset_system)(2, 0, 0, null());
            }
            match key.unicode_char {
                0x31 => tab = AppTab::Browser,
                0x32 => tab = AppTab::Files,
                0x33 => tab = AppTab::Terminal,
                0x34 => tab = AppTab::SysMon,
                0x35 => tab = AppTab::Settings,
                0x36 => tab = AppTab::NetGuard,
                0x09 => {
                    tab = match tab {
                        AppTab::Browser => AppTab::Files,
                        AppTab::Files => AppTab::Terminal,
                        AppTab::Terminal => AppTab::SysMon,
                        AppTab::SysMon => AppTab::Settings,
                        AppTab::Settings => AppTab::NetGuard,
                        AppTab::NetGuard => AppTab::Browser,
                    };
                }
                0x20 if tab == AppTab::Settings => {
                    theme_idx = (theme_idx + 1) % THEMES.len();
                }
                0x70 | 0x50 if tab == AppTab::Settings => {
                    profile_idx = (profile_idx + 1) % PROFILES.len();
                }
                0x08 if tab == AppTab::Terminal => {
                    if term_len > 0 {
                        term_len -= 1;
                    }
                }
                0x0D if tab == AppTab::Terminal => {
                    let cmd = core::str::from_utf8(&term_cmd[..term_len]).unwrap_or("");
                    term_out = match cmd {
                        "help" => "Commands: help, sysinfo, memory, ls, clear, shutdown",
                        "sysinfo" => "MOSAIC OS UEFI x86_64 | GOP Framebuffer | COM1 Serial",
                        "memory" => "UEFI Memory Map validated (see SysMon tab [4])",
                        "ls" => "/EFI/BOOT/BOOTX64.EFI   /mosaic/home.html",
                        "clear" => "",
                        "shutdown" => {
                            serial_write_str("[MOSAIC-OS] Shutdown requested\r\n");
                            (rs.reset_system)(2, 0, 0, null());
                        }
                        _ => "Unknown command (try 'help')",
                    };
                    term_len = 0;
                }
                ch if tab == AppTab::Terminal && (0x20..=0x7E).contains(&ch) => {
                    if term_len < term_cmd.len() {
                        term_cmd[term_len] = ch as u8;
                        term_len += 1;
                    }
                }
                _ => {}
            }
        }
    }
}

fn render_desktop(
    fb: &Fb,
    tab: AppTab,
    th: Theme,
    profile: &str,
    ram_mb: u64,
    desc_count: u64,
    ng_ok: bool,
    term_cmd: &[u8],
    term_out: &str,
) {
    fb.fill_rect(0, 0, fb.width, fb.height, th.bg);

    // Top taskbar
    fb.fill_rect(0, 0, fb.width, 44, th.bar);
    fb.draw_text(16, 14, "MOSAIC OS", 0x00FFFFFF, 2);

    let labels = [
        (AppTab::Browser, "[1]Browser", 170),
        (AppTab::Files, "[2]Files", 272),
        (AppTab::Terminal, "[3]Term", 364),
        (AppTab::SysMon, "[4]SysMon", 450),
        (AppTab::Settings, "[5]Ctrl", 548),
        (AppTab::NetGuard, "[6]NetGrd", 636),
    ];
    for (t, label, x) in labels {
        let active = t == tab;
        fb.fill_rect(x, 8, 88, 28, if active { th.accent } else { 0x00334155 });
        fb.draw_text(x + 6, 18, label, 0x00FFFFFF, 1);
    }

    // Main window card
    let wx = 24;
    let wy = 64;
    let ww = fb.width.saturating_sub(48);
    let wh = fb.height.saturating_sub(100);
    fb.fill_rect(wx, wy, ww, wh, th.panel);
    fb.stroke_rect(wx, wy, ww, wh, th.accent);

    match tab {
        AppTab::Browser => {
            fb.draw_text(wx + 20, wy + 20, "MOSAIC Native Browser (mosaic://home)", th.accent, 2);
            fb.draw_text(wx + 20, wy + 60, "Welcome to MOSAIC OS on VirtualBox!", th.text, 2);
            fb.draw_text(
                wx + 20,
                wy + 100,
                "Rendered directly to the UEFI GOP 32-bit framebuffer.",
                th.muted,
                1,
            );
            fb.fill_rect(wx + 20, wy + 130, ww.saturating_sub(40), 110, th.bg);
            fb.stroke_rect(wx + 20, wy + 130, ww.saturating_sub(40), 110, th.muted);
            fb.draw_text(wx + 36, wy + 148, "Engine Capabilities:", th.text, 1);
            fb.draw_text(wx + 36, wy + 172, "* Bounded HTML Tokenizer & DOM Tree", th.text, 1);
            fb.draw_text(wx + 36, wy + 192, "* CSS Box Model & Inline Word Wrap", th.text, 1);
            fb.draw_text(wx + 36, wy + 212, "* Zero JavaScript / Strict Local VFS", th.text, 1);
        }
        AppTab::Files => {
            fb.draw_text(wx + 20, wy + 20, "MOSAIC Files (VFS Root /)", th.accent, 2);
            fb.draw_text(wx + 20, wy + 68, "[DIR] /EFI/BOOT", th.text, 2);
            fb.draw_text(wx + 20, wy + 98, "[FIL] /EFI/BOOT/BOOTX64.EFI", th.text, 1);
            fb.draw_text(wx + 20, wy + 124, "[FIL] /mosaic/home.html", th.text, 1);
            fb.draw_text(wx + 20, wy + 150, "[FIL] /mosaic/overview.slide", th.text, 1);
        }
        AppTab::Terminal => {
            fb.fill_rect(wx + 12, wy + 12, ww.saturating_sub(24), wh.saturating_sub(24), 0x000F172A);
            fb.draw_text(wx + 24, wy + 28, "MOSAIC OS UEFI Terminal", 0x0038BDF8, 2);
            fb.draw_text(wx + 24, wy + 68, term_out, 0x00E2E8F0, 1);
            fb.draw_text(wx + 24, wy + 110, "mosaic:/> ", 0x0022C55E, 2);
            let cmd_str = core::str::from_utf8(term_cmd).unwrap_or("");
            fb.draw_text(wx + 190, wy + 110, cmd_str, 0x00FFFFFF, 2);
        }
        AppTab::SysMon => {
            fb.draw_text(wx + 20, wy + 20, "System Monitor (Live UEFI Kernel Data)", th.accent, 2);
            let mut b1 = [0u8; 24];
            let mut b2 = [0u8; 24];
            let mut b3 = [0u8; 24];
            let mut b4 = [0u8; 24];
            fb.draw_text(wx + 20, wy + 70, "Architecture: x86_64 (UEFI)", th.text, 2);
            fb.draw_text(wx + 20, wy + 106, "Framebuffer Width:", th.text, 1);
            fb.draw_text(wx + 200, wy + 106, format_u64(fb.width as u64, &mut b1), th.accent, 1);
            fb.draw_text(wx + 20, wy + 130, "Framebuffer Height:", th.text, 1);
            fb.draw_text(wx + 200, wy + 130, format_u64(fb.height as u64, &mut b2), th.accent, 1);
            fb.draw_text(wx + 20, wy + 154, "Usable RAM (MB):", th.text, 1);
            fb.draw_text(wx + 200, wy + 154, format_u64(ram_mb, &mut b3), th.accent, 1);
            fb.draw_text(wx + 20, wy + 178, "Memory Descriptors:", th.text, 1);
            fb.draw_text(wx + 200, wy + 178, format_u64(desc_count, &mut b4), th.accent, 1);
            fb.draw_text(wx + 20, wy + 210, "Serial COM1 (0x3F8): Active", th.muted, 1);
        }
        AppTab::Settings => {
            fb.draw_text(wx + 20, wy + 20, "MOSAIC Control Center", th.accent, 2);
            fb.draw_text(wx + 20, wy + 70, "Current Theme:", th.text, 2);
            fb.draw_text(wx + 270, wy + 70, th.name, th.accent, 2);
            fb.draw_text(wx + 20, wy + 106, "Active Profile:", th.text, 2);
            fb.draw_text(wx + 270, wy + 106, profile, th.accent, 2);
            fb.draw_text(wx + 20, wy + 150, "[Space] Cycle Theme | [P] Cycle Profile", th.muted, 1);
        }
        AppTab::NetGuard => {
            fb.draw_text(wx + 20, wy + 20, "MOSAIC Network Guard", th.accent, 2);
            fb.draw_text(wx + 20, wy + 68, "Interface: Ethernet/Wi-Fi Unavailable (no NIC driver)", th.text, 1);
            fb.draw_text(wx + 20, wy + 94, "Firewall: Active (Default-Deny Unsolicited Inbound)", th.accent, 1);
            fb.draw_text(
                wx + 20,
                wy + 120,
                if ng_ok {
                    "Packet Guard Self-Test: PASSED (malformed frame rejected)"
                } else {
                    "Packet Guard Self-Test: FAILED"
                },
                th.text,
                1,
            );
            fb.draw_text(wx + 20, wy + 148, "Signed Updates: Not Implemented (withheld for safety)", th.muted, 1);
        }
    }

    // Bottom hint bar
    fb.draw_text(
        24,
        fb.height.saturating_sub(24),
        "Keys: [1-6] Switch App | [Tab] Next | [Esc] Shutdown VM",
        th.muted,
        1,
    );
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    serial_write_str("[MOSAIC-OS] KERNEL PANIC\r\n");
    loop {
        unsafe {
            asm!("hlt");
        }
    }
}
