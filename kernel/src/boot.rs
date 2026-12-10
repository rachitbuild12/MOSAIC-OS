use limine::memory_map::EntryType;
use limine::request::{
    ExecutableAddressRequest, FramebufferRequest, HhdmRequest, MemoryMapRequest,
    RequestsEndMarker, RequestsStartMarker,
};
use limine::BaseRevision;
use mosaic_abi::{BootInfo, FramebufferInfo, MemoryRegion, MemoryRegionKind};

#[used]
#[link_section = ".limine_requests_start"]
static _START_MARKER: RequestsStartMarker = RequestsStartMarker::new();

#[used]
#[link_section = ".limine_requests"]
static BASE_REVISION: BaseRevision = BaseRevision::new();

#[used]
#[link_section = ".limine_requests"]
static HHDM_REQUEST: HhdmRequest = HhdmRequest::new();

#[used]
#[link_section = ".limine_requests"]
static MEMORY_MAP_REQUEST: MemoryMapRequest = MemoryMapRequest::new();

#[used]
#[link_section = ".limine_requests"]
static EXECUTABLE_ADDRESS_REQUEST: ExecutableAddressRequest = ExecutableAddressRequest::new();

#[used]
#[link_section = ".limine_requests"]
static FRAMEBUFFER_REQUEST: FramebufferRequest = FramebufferRequest::new();

#[used]
#[link_section = ".limine_requests_end"]
static _END_MARKER: RequestsEndMarker = RequestsEndMarker::new();

const MAX_MEMORY_REGIONS: usize = 128;
static mut MEMORY_REGIONS_BUF: [MemoryRegion; MAX_MEMORY_REGIONS] = [MemoryRegion {
    base: 0,
    length: 0,
    kind: MemoryRegionKind::Reserved,
}; MAX_MEMORY_REGIONS];

fn map_entry_type(t: EntryType) -> MemoryRegionKind {
    match t {
        EntryType::USABLE => MemoryRegionKind::Usable,
        EntryType::RESERVED => MemoryRegionKind::Reserved,
        EntryType::ACPI_RECLAIMABLE => MemoryRegionKind::AcpiReclaimable,
        EntryType::ACPI_NVS => MemoryRegionKind::AcpiNvs,
        EntryType::BAD_MEMORY => MemoryRegionKind::BadMemory,
        EntryType::BOOTLOADER_RECLAIMABLE => MemoryRegionKind::BootloaderReclaimable,
        EntryType::EXECUTABLE_AND_MODULES => MemoryRegionKind::KernelAndModules,
        EntryType::FRAMEBUFFER => MemoryRegionKind::Framebuffer,
        _ => MemoryRegionKind::Reserved,
    }
}

pub fn validate_and_collect() -> Result<BootInfo, &'static str> {
    if !BASE_REVISION.is_supported() {
        return Err("Limine base revision is not supported by bootloader");
    }

    let hhdm = HHDM_REQUEST
        .get_response()
        .ok_or("Missing Limine HHDM response")?;
    let hhdm_offset = hhdm.offset();
    if hhdm_offset == 0 {
        return Err("Invalid HHDM offset (0)");
    }

    let exec_addr = EXECUTABLE_ADDRESS_REQUEST
        .get_response()
        .ok_or("Missing Limine ExecutableAddress response")?;

    let mmap = MEMORY_MAP_REQUEST
        .get_response()
        .ok_or("Missing Limine MemoryMap response")?;
    let entries = mmap.entries();
    if entries.is_empty() {
        return Err("Limine MemoryMap is empty");
    }

    let count = entries.len().min(MAX_MEMORY_REGIONS);
    // SAFETY: Called once during single-core early boot before multitasking or interrupts.
    let regions_slice: &'static [MemoryRegion] = unsafe {
        let buf = core::ptr::addr_of_mut!(MEMORY_REGIONS_BUF);
        for (i, entry) in entries.iter().take(count).enumerate() {
            (*buf)[i] = MemoryRegion {
                base: entry.base,
                length: entry.length,
                kind: map_entry_type(entry.entry_type),
            };
        }
        core::slice::from_raw_parts(buf as *const MemoryRegion, count)
    };

    let framebuffer = FRAMEBUFFER_REQUEST
        .get_response()
        .and_then(|resp| resp.framebuffers().next())
        .map(|fb| FramebufferInfo {
            addr: fb.addr() as u64,
            width: fb.width() as u32,
            height: fb.height() as u32,
            pitch: fb.pitch() as u32,
            bpp: fb.bpp(),
            red_mask_shift: fb.red_mask_shift(),
            green_mask_shift: fb.green_mask_shift(),
            blue_mask_shift: fb.blue_mask_shift(),
        });

    Ok(BootInfo {
        limine_revision: 3,
        hhdm_offset,
        kernel_phys_base: exec_addr.physical_base(),
        kernel_virt_base: exec_addr.virtual_base(),
        memory_regions: regions_slice,
        framebuffer,
    })
}
