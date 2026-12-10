use mosaic_abi::OsError;
use x86_64::registers::control::Cr3;
use x86_64::structures::paging::{
    FrameAllocator, Mapper, OffsetPageTable, Page, PageTable, PageTableFlags, Size4KiB, Translate,
};
use x86_64::{PhysAddr, VirtAddr};

/// Initializes an `OffsetPageTable` for the currently active CR3 level-4 page table.
///
/// # Safety
/// Caller must ensure `hhdm_offset` is the valid Limine Higher-Half Direct Map offset
/// and that the entire physical memory is mapped at `hhdm_offset + phys_addr`.
pub unsafe fn init_offset_page_table(hhdm_offset: u64) -> OffsetPageTable<'static> {
    let (level_4_table_frame, _) = Cr3::read();
    let phys = level_4_table_frame.start_address().as_u64();
    let virt = VirtAddr::new(hhdm_offset + phys);
    let page_table_ptr: *mut PageTable = virt.as_mut_ptr();
    OffsetPageTable::new(&mut *page_table_ptr, VirtAddr::new(hhdm_offset))
}

/// Translates a virtual address using the active page table.
pub fn translate_addr(mapper: &OffsetPageTable<'_>, addr: VirtAddr) -> Option<PhysAddr> {
    mapper.translate_addr(addr)
}

/// Maps `[start_virt, start_virt + size)` to newly allocated physical frames.
pub fn map_anonymous_range<A: FrameAllocator<Size4KiB>>(
    mapper: &mut OffsetPageTable<'_>,
    frame_allocator: &mut A,
    start_virt: u64,
    size: u64,
    flags: PageTableFlags,
) -> Result<(), OsError> {
    let start_page = Page::<Size4KiB>::containing_address(VirtAddr::new(start_virt));
    let end_page = Page::<Size4KiB>::containing_address(VirtAddr::new(start_virt + size - 1));

    for page in Page::range_inclusive(start_page, end_page) {
        let frame = frame_allocator
            .allocate_frame()
            .ok_or(OsError::OutOfMemory)?;
        // SAFETY: `page` is unmapped in the reserved kernel heap virtual range,
        // and `frame` is a freshly allocated, unaliased 4 KiB physical frame.
        unsafe {
            mapper
                .map_to(page, frame, flags, frame_allocator)
                .map_err(|_| OsError::HardwareFault)?
                .flush();
        }
    }

    Ok(())
}
