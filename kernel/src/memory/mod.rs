pub mod frame;
pub mod heap;
pub mod paging;

use mosaic_abi::{BootInfo, FrameAllocator, MemoryRegionKind, MemoryStats, OsError};
use spin::Mutex;
use x86_64::structures::paging::OffsetPageTable;

use crate::serial_println;
use frame::BitmapFrameAllocator;

pub static FRAME_ALLOCATOR: Mutex<BitmapFrameAllocator> =
    Mutex::new(BitmapFrameAllocator::new_empty());
pub static PAGE_TABLE: Mutex<Option<OffsetPageTable<'static>>> = Mutex::new(None);

pub fn init(boot_info: &BootInfo) -> Result<(), OsError> {
    print_and_validate_memory_map(boot_info);

    let mut mapper = {
        let mut frame_alloc = FRAME_ALLOCATOR.lock();
        frame_alloc.init_from_memory_map(boot_info.memory_regions);
        let stats = frame_alloc.stats();
        serial_println!(
            "[MEM] Frame allocator initialized: usable={} KiB, free={} KiB",
            stats.total_usable_bytes / 1024,
            stats.free_bytes / 1024
        );

        // SAFETY: `boot_info.hhdm_offset` was validated during boot info collection.
        let mut mapper = unsafe { paging::init_offset_page_table(boot_info.hhdm_offset) };
        heap::init_heap(&mut mapper, &mut frame_alloc)?;
        mapper
    };

    let _ = &mut mapper;
    let (heap_used, heap_total) = heap::heap_stats();
    serial_println!(
        "[MEM] Kernel heap initialized at 0x{:016x} ({} KiB total, {} B used)",
        heap::HEAP_START,
        heap_total / 1024,
        heap_used
    );

    *PAGE_TABLE.lock() = Some(mapper);
    Ok(())
}

pub fn current_stats() -> MemoryStats {
    let mut stats = FRAME_ALLOCATOR.lock().stats();
    let (used, total) = heap::heap_stats();
    stats.heap_used_bytes = used as u64;
    stats.heap_total_bytes = total as u64;
    stats
}

fn print_and_validate_memory_map(boot_info: &BootInfo) {
    let mut usable_bytes: u64 = 0;
    let mut reserved_bytes: u64 = 0;

    serial_println!(
        "[MEM] Memory map entries ({}):",
        boot_info.memory_regions.len()
    );
    for (idx, region) in boot_info.memory_regions.iter().enumerate() {
        let kind_str = match region.kind {
            MemoryRegionKind::Usable => {
                usable_bytes = usable_bytes.saturating_add(region.length);
                "Usable"
            }
            MemoryRegionKind::Reserved => {
                reserved_bytes = reserved_bytes.saturating_add(region.length);
                "Reserved"
            }
            MemoryRegionKind::AcpiReclaimable => {
                reserved_bytes = reserved_bytes.saturating_add(region.length);
                "AcpiReclaimable"
            }
            MemoryRegionKind::AcpiNvs => {
                reserved_bytes = reserved_bytes.saturating_add(region.length);
                "AcpiNvs"
            }
            MemoryRegionKind::BadMemory => {
                reserved_bytes = reserved_bytes.saturating_add(region.length);
                "BadMemory"
            }
            MemoryRegionKind::BootloaderReclaimable => {
                reserved_bytes = reserved_bytes.saturating_add(region.length);
                "BootloaderReclaimable"
            }
            MemoryRegionKind::KernelAndModules => {
                reserved_bytes = reserved_bytes.saturating_add(region.length);
                "KernelAndModules"
            }
            MemoryRegionKind::Framebuffer => {
                reserved_bytes = reserved_bytes.saturating_add(region.length);
                "Framebuffer"
            }
        };
        serial_println!(
            "  [{:02}] 0x{:012x}..0x{:012x} ({:7} KiB) {}",
            idx,
            region.base,
            region.base.saturating_add(region.length),
            region.length / 1024,
            kind_str
        );
    }

    serial_println!(
        "[MEM] Totals: usable={} MiB, excluded/reserved={} MiB",
        usable_bytes / (1024 * 1024),
        reserved_bytes / (1024 * 1024)
    );
}
