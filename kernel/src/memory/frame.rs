use mosaic_abi::{FrameAllocator, MemoryRegion, MemoryRegionKind, MemoryStats, OsError, PhysFrame};
use x86_64::structures::paging::{
    FrameAllocator as X86FrameAllocator, PhysFrame as X86PhysFrame, Size4KiB,
};
use x86_64::PhysAddr;

const PAGE_SIZE: u64 = 4096;
/// Track up to 1 GiB of physical address space (262,144 frames = 32 KiB bitmap).
const MAX_TRACKED_FRAMES: usize = 262_144;
const BITMAP_WORDS: usize = MAX_TRACKED_FRAMES / 64;
const MIN_USABLE_PHYS_ADDR: u64 = 0x10_0000; // Exclude low 1 MiB

pub struct BitmapFrameAllocator {
    /// Bit = 1 means in-use or unavailable; Bit = 0 means free.
    bitmap: [u64; BITMAP_WORDS],
    max_frame: usize,
    total_usable_frames: u64,
    allocated_frames: u64,
    next_hint: usize,
}

impl BitmapFrameAllocator {
    pub const fn new_empty() -> Self {
        Self {
            bitmap: [u64::MAX; BITMAP_WORDS],
            max_frame: 0,
            total_usable_frames: 0,
            allocated_frames: 0,
            next_hint: (MIN_USABLE_PHYS_ADDR / PAGE_SIZE) as usize,
        }
    }

    /// Initializes the allocator in-place from the validated Limine memory map,
    /// avoiding placing the 32 KiB bitmap on the kernel stack.
    /// Strictly excludes all non-Usable regions and memory below 1 MiB.
    pub fn init_from_memory_map(&mut self, regions: &[MemoryRegion]) {
        self.bitmap.fill(u64::MAX);
        self.max_frame = 0;
        self.total_usable_frames = 0;
        self.allocated_frames = 0;
        self.next_hint = (MIN_USABLE_PHYS_ADDR / PAGE_SIZE) as usize;

        // First pass: mark Usable regions above 1 MiB as free (bit = 0).
        for region in regions {
            if region.kind != MemoryRegionKind::Usable || region.length == 0 {
                continue;
            }
            let start = align_up(region.base.max(MIN_USABLE_PHYS_ADDR), PAGE_SIZE);
            let end = align_down(region.base.saturating_add(region.length), PAGE_SIZE);
            if end <= start {
                continue;
            }
            let start_frame = (start / PAGE_SIZE) as usize;
            let end_frame = ((end / PAGE_SIZE) as usize).min(MAX_TRACKED_FRAMES);
            for frame in start_frame..end_frame {
                self.clear_bit(frame);
                self.total_usable_frames += 1;
                if frame + 1 > self.max_frame {
                    self.max_frame = frame + 1;
                }
            }
        }

        // Second pass: defensively re-mark any non-Usable overlapping region as used (bit = 1).
        for region in regions {
            if region.kind == MemoryRegionKind::Usable || region.length == 0 {
                continue;
            }
            let start = align_down(region.base, PAGE_SIZE);
            let end = align_up(region.base.saturating_add(region.length), PAGE_SIZE);
            let start_frame = (start / PAGE_SIZE) as usize;
            let end_frame = ((end / PAGE_SIZE) as usize).min(MAX_TRACKED_FRAMES);
            for frame in start_frame..end_frame {
                if !self.is_set(frame) {
                    self.set_bit(frame);
                    self.total_usable_frames = self.total_usable_frames.saturating_sub(1);
                }
            }
        }
    }

    #[inline]
    fn is_set(&self, frame: usize) -> bool {
        let word = frame / 64;
        let bit = frame % 64;
        (self.bitmap[word] & (1u64 << bit)) != 0
    }

    #[inline]
    fn set_bit(&mut self, frame: usize) {
        let word = frame / 64;
        let bit = frame % 64;
        self.bitmap[word] |= 1u64 << bit;
    }

    #[inline]
    fn clear_bit(&mut self, frame: usize) {
        let word = frame / 64;
        let bit = frame % 64;
        self.bitmap[word] &= !(1u64 << bit);
    }

    fn alloc_frame_index(&mut self) -> Option<usize> {
        let start_word = self.next_hint / 64;
        let max_words = (self.max_frame + 63) / 64;

        for offset in 0..max_words {
            let word_idx = (start_word + offset) % max_words;
            let word = self.bitmap[word_idx];
            if word != u64::MAX {
                let bit = (!word).trailing_zeros() as usize;
                let frame = word_idx * 64 + bit;
                if frame < self.max_frame {
                    self.set_bit(frame);
                    self.allocated_frames += 1;
                    self.next_hint = frame + 1;
                    return Some(frame);
                }
            }
        }
        None
    }
}

impl FrameAllocator for BitmapFrameAllocator {
    fn allocate_frame(&mut self) -> Result<PhysFrame, OsError> {
        let idx = self.alloc_frame_index().ok_or(OsError::OutOfMemory)?;
        Ok(PhysFrame { number: idx as u64 })
    }

    unsafe fn deallocate_frame(&mut self, frame: PhysFrame) -> Result<(), OsError> {
        let idx = frame.number as usize;
        if idx >= self.max_frame || idx < (MIN_USABLE_PHYS_ADDR / PAGE_SIZE) as usize {
            return Err(OsError::InvalidArgument);
        }
        if !self.is_set(idx) {
            return Err(OsError::InvalidArgument);
        }
        self.clear_bit(idx);
        self.allocated_frames = self.allocated_frames.saturating_sub(1);
        if idx < self.next_hint {
            self.next_hint = idx;
        }
        Ok(())
    }

    fn stats(&self) -> MemoryStats {
        let total = self.total_usable_frames * PAGE_SIZE;
        let allocated = self.allocated_frames * PAGE_SIZE;
        MemoryStats {
            total_usable_bytes: total,
            allocated_bytes: allocated,
            free_bytes: total.saturating_sub(allocated),
            heap_used_bytes: 0,
            heap_total_bytes: 0,
        }
    }
}

// SAFETY: `alloc_frame_index` only returns unique, previously-free Usable 4 KiB frames.
unsafe impl X86FrameAllocator<Size4KiB> for BitmapFrameAllocator {
    fn allocate_frame(&mut self) -> Option<X86PhysFrame<Size4KiB>> {
        let idx = self.alloc_frame_index()?;
        let addr = PhysAddr::new((idx as u64) * PAGE_SIZE);
        Some(X86PhysFrame::containing_address(addr))
    }
}

#[inline]
const fn align_up(val: u64, align: u64) -> u64 {
    (val + align - 1) & !(align - 1)
}

#[inline]
const fn align_down(val: u64, align: u64) -> u64 {
    val & !(align - 1)
}
