#![no_std]

//! MOSAIC OS Shared ABI & Interface Contracts.
//!
//! All cross-module boundaries must adhere to the types and traits in this crate,
//! matching `docs/API/INTERFACES.md`.

// ---------------------------------------------------------------------------
// 1. Kernel Entry & Boot Information
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryRegionKind {
    Usable,
    Reserved,
    AcpiReclaimable,
    AcpiNvs,
    BadMemory,
    BootloaderReclaimable,
    KernelAndModules,
    Framebuffer,
}

#[derive(Clone, Copy, Debug)]
pub struct MemoryRegion {
    pub base: u64,
    pub length: u64,
    pub kind: MemoryRegionKind,
}

#[derive(Clone, Copy, Debug)]
pub struct BootInfo {
    pub limine_revision: u64,
    pub hhdm_offset: u64,
    pub kernel_phys_base: u64,
    pub kernel_virt_base: u64,
    pub memory_regions: &'static [MemoryRegion],
    pub framebuffer: Option<FramebufferInfo>,
}

// ---------------------------------------------------------------------------
// 2. Physical Memory & Heap Allocation
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PhysFrame {
    pub number: u64,
}

impl PhysFrame {
    pub const SIZE: u64 = 4096;

    pub const fn from_start_address(addr: u64) -> Result<Self, OsError> {
        if addr % Self::SIZE != 0 {
            return Err(OsError::InvalidArgument);
        }
        Ok(Self {
            number: addr / Self::SIZE,
        })
    }

    pub const fn start_address(self) -> u64 {
        self.number * Self::SIZE
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MemoryStats {
    pub total_usable_bytes: u64,
    pub allocated_bytes: u64,
    pub free_bytes: u64,
    pub heap_used_bytes: u64,
    pub heap_total_bytes: u64,
}

pub trait FrameAllocator {
    fn allocate_frame(&mut self) -> Result<PhysFrame, OsError>;

    /// # Safety
    /// Caller must ensure `frame` was previously allocated by this allocator
    /// and is no longer aliased or in use.
    unsafe fn deallocate_frame(&mut self, frame: PhysFrame) -> Result<(), OsError>;

    fn stats(&self) -> MemoryStats;
}

// ---------------------------------------------------------------------------
// 3. Interrupts & Event Delivery
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterruptKind {
    TimerTick(u64),
    KeyboardScancode(u8),
    MousePacket([u8; 3]),
    Exception {
        vector: u8,
        error_code: Option<u64>,
        cr2: Option<u64>,
    },
}

pub trait InterruptObserver {
    /// Called outside raw ISR or with IRQ-safe lock-free ring buffer.
    /// Must never allocate on the heap.
    fn on_interrupt(&mut self, event: InterruptKind);
}

// ---------------------------------------------------------------------------
// 4. Framebuffer & Drawing Primitives
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct FramebufferInfo {
    pub addr: u64,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub bpp: u16,
    pub red_mask_shift: u8,
    pub green_mask_shift: u8,
    pub blue_mask_shift: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub trait Canvas {
    fn dimensions(&self) -> (u32, u32);
    fn put_pixel(&mut self, x: u32, y: u32, color: Color);
    fn fill_rect(&mut self, rect: Rect, color: Color);
    fn clear(&mut self, color: Color);
}

// ---------------------------------------------------------------------------
// 5. Keyboard & Mouse Events
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyState {
    Pressed,
    Released,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub scancode: u8,
    pub character: Option<char>,
    pub state: KeyState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseEvent {
    pub dx: i16,
    pub dy: i16,
    pub left: bool,
    pub right: bool,
    pub middle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputEvent {
    Key(KeyEvent),
    Mouse(MouseEvent),
}

// ---------------------------------------------------------------------------
// 6. UI Widgets & Window Management
// ---------------------------------------------------------------------------

pub type WindowId = u32;

#[derive(Clone, Copy, Debug)]
pub struct WindowSpec {
    pub title: &'static str,
    pub bounds: Rect,
    pub resizable: bool,
}

pub trait WindowManager {
    fn create_window(&mut self, spec: WindowSpec) -> Result<WindowId, OsError>;
    fn destroy_window(&mut self, id: WindowId) -> Result<(), OsError>;
    fn focus_window(&mut self, id: WindowId) -> Result<(), OsError>;
}

pub trait Widget {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect);
    fn handle_event(&mut self, event: InputEvent) -> bool;
}

// ---------------------------------------------------------------------------
// 7. Application Registration & Lifecycle
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppState {
    Registered,
    Running,
    Suspended,
    Stopped,
}

pub trait MosaicApp {
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn required_capabilities(&self) -> &'static [&'static str];
    fn on_start(&mut self) -> Result<(), OsError>;
    fn on_event(&mut self, event: InputEvent) -> Result<(), OsError>;
    fn on_render(&mut self, canvas: &mut dyn Canvas, bounds: Rect);
    fn on_stop(&mut self);
}

// ---------------------------------------------------------------------------
// 8. VFS & Block-Device Access
// ---------------------------------------------------------------------------

pub trait BlockDevice {
    fn block_size(&self) -> usize;
    fn block_count(&self) -> u64;
    fn read_block(&self, lba: u64, buf: &mut [u8]) -> Result<(), OsError>;
    fn write_block(&mut self, lba: u64, buf: &[u8]) -> Result<(), OsError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    File,
    Directory,
}

pub trait Vfs {
    fn read_file(&self, path: &str, out: &mut [u8]) -> Result<usize, OsError>;
    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<usize, OsError>;
    fn stat(&self, path: &str) -> Result<(NodeKind, usize), OsError>;
}

// ---------------------------------------------------------------------------
// 9. Service Registry & Bounded IPC
// ---------------------------------------------------------------------------

pub type ServiceId = &'static str;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStatus {
    Active,
    Disabled,
    Faulted,
}

pub struct IpcMessage {
    pub sender: &'static str,
    pub target: ServiceId,
    pub opcode: u32,
    pub payload_len: usize,
    pub payload: [u8; 256],
}

pub trait ServiceBus {
    fn register_service(&mut self, id: ServiceId) -> Result<(), OsError>;
    fn set_status(&mut self, id: ServiceId, status: ServiceStatus) -> Result<(), OsError>;
    fn send(&mut self, msg: IpcMessage) -> Result<(), OsError>;
    fn try_recv(&mut self, target: ServiceId) -> Option<IpcMessage>;
}

// ---------------------------------------------------------------------------
// 10. Capability Manifests & Permission Checks
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    SerialLog,
    FramebufferDraw,
    VfsRead,
    VfsWrite,
    ServiceIpc,
    SystemControl,
}

#[derive(Clone, Copy, Debug)]
pub struct CapabilityManifest {
    pub id: &'static str,
    pub version: &'static str,
    pub enabled_by_default: bool,
    pub permissions: &'static [Permission],
}

pub trait CapabilityGate {
    fn is_enabled(&self, cap_id: &str) -> bool;
    fn check_permission(&self, cap_id: &str, perm: Permission) -> Result<(), OsError>;
    fn set_enabled(&mut self, cap_id: &str, enabled: bool) -> Result<(), OsError>;
}

// ---------------------------------------------------------------------------
// 11. Error Handling & Logging
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OsError {
    InvalidArgument,
    NotFound,
    AlreadyExists,
    PermissionDenied,
    OutOfMemory,
    QueueFull,
    Unsupported,
    HardwareFault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

pub trait KernelLogger {
    fn log(&self, level: LogLevel, module: &str, message: &str);
}
