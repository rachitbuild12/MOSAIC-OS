use alloc::collections::VecDeque;
use alloc::string::String;
use mosaic_abi::{MemoryStats, OsError, ServiceBus};

use crate::services::ServiceRegistry;

pub const SVC_CLOCK: &str = "mosaic.clock";
pub const SVC_NOTIFY: &str = "mosaic.notify";
pub const SVC_SYSINFO: &str = "mosaic.sysinfo";
pub const SVC_STORAGE: &str = "mosaic.storage";
pub const SVC_APPREG: &str = "mosaic.appreg";

pub const OP_CLOCK_GET_UPTIME: u32 = 1;
pub const OP_NOTIFY_PUSH: u32 = 2;
pub const OP_SYSINFO_QUERY: u32 = 3;
pub const OP_STORAGE_STATUS: u32 = 4;
pub const OP_APPREG_LIST: u32 = 5;

#[derive(Clone, Copy, Debug)]
pub struct RuntimeSystemState {
    pub timer_ticks: u64,
    pub memory: MemoryStats,
    pub disk_attached: bool,
    pub disk_sectors: u64,
    pub registered_apps: usize,
}

impl RuntimeSystemState {
    pub const fn empty() -> Self {
        Self {
            timer_ticks: 0,
            memory: MemoryStats {
                total_usable_bytes: 0,
                allocated_bytes: 0,
                free_bytes: 0,
                heap_used_bytes: 0,
                heap_total_bytes: 0,
            },
            disk_attached: false,
            disk_sectors: 0,
            registered_apps: 0,
        }
    }
}

pub struct NotificationStore {
    pub items: VecDeque<String>,
}

impl NotificationStore {
    pub const fn new() -> Self {
        Self {
            items: VecDeque::new(),
        }
    }

    pub fn push(&mut self, msg: String) {
        if self.items.len() >= 16 {
            self.items.pop_front();
        }
        self.items.push_back(msg);
    }
}

/// Registers the 5 initial native services in the monolithic kernel registry.
pub fn register_initial_services(reg: &mut ServiceRegistry) -> Result<(), OsError> {
    reg.register_with_meta(
        SVC_CLOCK,
        "Clock Service",
        "PIT timer ticks and system uptime",
        (1, 0),
    )?;
    reg.register_with_meta(
        SVC_NOTIFY,
        "Notification Service",
        "Bounded in-kernel notification queue",
        (1, 0),
    )?;
    reg.register_with_meta(
        SVC_SYSINFO,
        "System Info Service",
        "Physical memory, heap, and kernel metrics",
        (1, 0),
    )?;
    reg.register_with_meta(
        SVC_STORAGE,
        "Storage Service",
        "ATA PIO & FAT VFS status",
        (1, 0),
    )?;
    reg.register_with_meta(
        SVC_APPREG,
        "App Registry Service",
        "Registered native MosaicApp catalog",
        (1, 0),
    )?;
    Ok(())
}

/// Processes any pending bounded IPC messages for the 5 initial native services.
pub fn pump_initial_services(
    reg: &mut ServiceRegistry,
    notifs: &mut NotificationStore,
    state: &RuntimeSystemState,
) -> usize {
    let mut handled = 0;
    while let Some(msg) = reg.try_recv(SVC_NOTIFY) {
        if msg.opcode == OP_NOTIFY_PUSH {
            if let Ok(text) = core::str::from_utf8(&msg.payload[..msg.payload_len]) {
                notifs.push(String::from(text));
            }
        }
        handled += 1;
    }
    while let Some(_msg) = reg.try_recv(SVC_CLOCK) {
        let _ = state.timer_ticks;
        handled += 1;
    }
    while let Some(_msg) = reg.try_recv(SVC_SYSINFO) {
        let _ = state.memory;
        handled += 1;
    }
    while let Some(_msg) = reg.try_recv(SVC_STORAGE) {
        let _ = (state.disk_attached, state.disk_sectors);
        handled += 1;
    }
    while let Some(_msg) = reg.try_recv(SVC_APPREG) {
        let _ = state.registered_apps;
        handled += 1;
    }
    handled
}
