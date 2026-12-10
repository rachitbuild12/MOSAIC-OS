use linked_list_allocator::LockedHeap;
use mosaic_abi::OsError;
use x86_64::structures::paging::{OffsetPageTable, PageTableFlags};

use super::frame::BitmapFrameAllocator;
use super::paging;

pub const HEAP_START: u64 = 0xffff_c000_0000_0000;
pub const HEAP_SIZE: usize = 8 * 1024 * 1024; // 8 MiB kernel heap (supports 4 MiB desktop backbuffer)

#[global_allocator]
static ALLOCATOR: LockedHeap = LockedHeap::empty();

pub fn init_heap(
    mapper: &mut OffsetPageTable<'_>,
    frame_allocator: &mut BitmapFrameAllocator,
) -> Result<(), OsError> {
    let flags = PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::NO_EXECUTE;
    paging::map_anonymous_range(mapper, frame_allocator, HEAP_START, HEAP_SIZE as u64, flags)?;

    // SAFETY: `HEAP_START..HEAP_START + HEAP_SIZE` has just been mapped to fresh writable frames.
    unsafe {
        ALLOCATOR.lock().init(HEAP_START as *mut u8, HEAP_SIZE);
    }

    Ok(())
}

pub fn heap_stats() -> (usize, usize) {
    let heap = ALLOCATOR.lock();
    (heap.used(), heap.size())
}
