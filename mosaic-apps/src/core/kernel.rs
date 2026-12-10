//! Kernel & System Information API for MOSAIC OS.
//! Queries genuine host kernel metrics (memory, physical frames, uptime, storage)
//! without inventing unsupported metrics like fake CPU % or fake process lists.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static FREE_COUNT: AtomicU64 = AtomicU64::new(0);
static LIVE_ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static PEAK_ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

pub fn record_alloc(bytes: usize) {
    ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
    let cur = LIVE_ALLOC_BYTES.fetch_add(bytes as u64, Ordering::Relaxed) + bytes as u64;
    let mut peak = PEAK_ALLOC_BYTES.load(Ordering::Relaxed);
    while cur > peak {
        match PEAK_ALLOC_BYTES.compare_exchange_weak(peak, cur, Ordering::Relaxed, Ordering::Relaxed)
        {
            Ok(_) => break,
            Err(p) => peak = p,
        }
    }
}

pub fn record_free(bytes: usize) {
    FREE_COUNT.fetch_add(1, Ordering::Relaxed);
    let _ = LIVE_ALLOC_BYTES.try_update(Ordering::Relaxed, Ordering::Relaxed, |cur| {
        Some(cur.saturating_sub(bytes as u64))
    });
}

#[derive(Debug, Clone)]
pub struct AllocatorStats {
    pub allocations: u64,
    pub deallocations: u64,
    pub live_bytes: u64,
    pub peak_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct MemoryInfo {
    pub page_size_bytes: u64,
    pub total_physical_bytes: u64,
    pub available_physical_bytes: u64,
    pub total_frames: u64,
    pub available_frames: u64,
    pub memory_load_percent: u32,
}

#[derive(Debug, Clone)]
pub struct DiskInfo {
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct SystemInfo {
    pub hostname: String,
    pub os_arch: String,
    pub processor_count: u32,
    pub uptime_ms: u64,
    pub memory: MemoryInfo,
}

pub fn allocator_stats() -> AllocatorStats {
    AllocatorStats {
        allocations: ALLOC_COUNT.load(Ordering::Relaxed),
        deallocations: FREE_COUNT.load(Ordering::Relaxed),
        live_bytes: LIVE_ALLOC_BYTES.load(Ordering::Relaxed),
        peak_bytes: PEAK_ALLOC_BYTES.load(Ordering::Relaxed),
    }
}

pub fn uptime_ms() -> u64 {
    #[cfg(windows)]
    unsafe {
        GetTickCount64()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

pub fn format_uptime(ms: u64) -> String {
    let total_secs = ms / 1000;
    let days = total_secs / 86_400;
    let hours = (total_secs % 86_400) / 3_600;
    let mins = (total_secs % 3_600) / 60;
    let secs = total_secs % 60;
    if days > 0 {
        format!("{}d {}h {}m {}s", days, hours, mins, secs)
    } else {
        format!("{}h {}m {}s", hours, mins, secs)
    }
}

pub fn memory_info() -> MemoryInfo {
    #[cfg(windows)]
    unsafe {
        let mut sys: SystemInfoWin = std::mem::zeroed();
        GetSystemInfo(&mut sys);
        let page_size = (sys.dw_page_size as u64).max(4096);

        let mut mem: MemoryStatusEx = std::mem::zeroed();
        mem.dw_length = std::mem::size_of::<MemoryStatusEx>() as u32;
        if GlobalMemoryStatusEx(&mut mem) != 0 {
            return MemoryInfo {
                page_size_bytes: page_size,
                total_physical_bytes: mem.ull_total_phys,
                available_physical_bytes: mem.ull_avail_phys,
                total_frames: mem.ull_total_phys / page_size,
                available_frames: mem.ull_avail_phys / page_size,
                memory_load_percent: mem.dw_memory_load,
            };
        }
    }

    MemoryInfo {
        page_size_bytes: 4096,
        total_physical_bytes: 0,
        available_physical_bytes: 0,
        total_frames: 0,
        available_frames: 0,
        memory_load_percent: 0,
    }
}

pub fn system_info() -> SystemInfo {
    #[cfg(windows)]
    let (hostname, proc_count) = unsafe {
        let mut sys: SystemInfoWin = std::mem::zeroed();
        GetSystemInfo(&mut sys);

        let mut buf = [0u16; 128];
        let mut len = buf.len() as u32;
        let host = if GetComputerNameW(buf.as_mut_ptr(), &mut len) != 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            "MOSAIC-HOST".to_string()
        };
        (host, sys.dw_number_of_processors.max(1))
    };

    #[cfg(not(windows))]
    let (hostname, proc_count) = ("MOSAIC-HOST".to_string(), 1u32);

    SystemInfo {
        hostname,
        os_arch: std::env::consts::ARCH.to_string(),
        processor_count: proc_count,
        uptime_ms: uptime_ms(),
        memory: memory_info(),
    }
}

pub fn disk_info(path: &Path) -> DiskInfo {
    #[cfg(windows)]
    unsafe {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_avail: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free: u64 = 0;
        if GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_avail,
            &mut total_bytes,
            &mut total_free,
        ) != 0
        {
            return DiskInfo {
                total_bytes,
                free_bytes: free_avail,
            };
        }
    }
    let _ = path;
    DiskInfo {
        total_bytes: 0,
        free_bytes: 0,
    }
}

#[cfg(windows)]
#[repr(C)]
struct MemoryStatusEx {
    dw_length: u32,
    dw_memory_load: u32,
    ull_total_phys: u64,
    ull_avail_phys: u64,
    ull_total_page_file: u64,
    ull_avail_page_file: u64,
    ull_total_virtual: u64,
    ull_avail_virtual: u64,
    ull_avail_extended_virtual: u64,
}

#[cfg(windows)]
#[repr(C)]
struct SystemInfoWin {
    w_processor_architecture: u16,
    w_reserved: u16,
    dw_page_size: u32,
    lp_minimum_application_address: *mut std::ffi::c_void,
    lp_maximum_application_address: *mut std::ffi::c_void,
    dw_active_processor_mask: usize,
    dw_number_of_processors: u32,
    dw_processor_type: u32,
    dw_allocation_granularity: u32,
    w_processor_level: u16,
    w_processor_revision: u16,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
    fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    fn GetSystemInfo(lp_system_info: *mut SystemInfoWin);
    fn GetComputerNameW(lp_buffer: *mut u16, n_size: *mut u32) -> i32;
    fn GetDiskFreeSpaceExW(
        lp_directory_name: *const u16,
        lp_free_bytes_available_to_caller: *mut u64,
        lp_total_number_of_bytes: *mut u64,
        lp_total_number_of_free_bytes: *mut u64,
    ) -> i32;
}
