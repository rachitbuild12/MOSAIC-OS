#![no_std]

extern crate alloc;

pub mod interpreter;
pub mod manifest;
pub mod registry;
pub mod self_test;

use alloc::format;
use alloc::string::String;
use mosaic_abi::ServiceBus;
use mosaic_runtime::initial_services::{OP_NOTIFY_PUSH, SVC_NOTIFY};
use mosaic_runtime::ipc;
use registry::CapabilityRegistry;
use spin::Mutex;

pub static CAPABILITY_REGISTRY: Mutex<CapabilityRegistry> = Mutex::new(CapabilityRegistry::new());

/// Connects the restricted capability interpreter to the live `mosaic_runtime` services.
pub struct RuntimeCapHost;

impl interpreter::CapabilityHost for RuntimeCapHost {
    fn read_clock_ticks(&mut self) -> u64 {
        mosaic_runtime::system_state().timer_ticks
    }

    fn start_timer(&mut self, _ticks: u64) {
        // Timer requests are bounded and observed through PIT uptime ticks.
    }

    fn send_notification(&mut self, message: &str) {
        if let Ok(msg) = ipc::make_message("cap.interpreter", SVC_NOTIFY, OP_NOTIFY_PUSH, message.as_bytes()) {
            let _ = mosaic_runtime::SERVICE_REGISTRY.lock().send(msg);
        }
    }

    fn inspect_sysinfo(&mut self) -> String {
        let st = mosaic_runtime::system_state();
        format!(
            "ram_mib={}, ticks={}",
            st.memory.total_usable_bytes / (1024 * 1024),
            st.timer_ticks
        )
    }
}

/// Installs default inspectable declarative capabilities into `CAPABILITY_REGISTRY`.
pub fn install_default_capabilities() {
    let mut reg = CAPABILITY_REGISTRY.lock();
    if reg.inspect("cap.focus_mode").is_none() {
        if let Ok(m) = manifest::parse_manifest(self_test::FOCUS_MODE_MANIFEST) {
            let _ = reg.install(m);
            let _ = reg.grant_permission("cap.focus_mode", manifest::CapPermission::ClockRead);
            let _ = reg.grant_permission("cap.focus_mode", manifest::CapPermission::NotifySend);
            let _ = reg.enable("cap.focus_mode");
        }
    }
}
