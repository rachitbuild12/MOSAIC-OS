#![no_std]

extern crate alloc;

pub mod initial_services;
pub mod ipc;
pub mod observability;
pub mod self_test;
pub mod services;

use initial_services::{NotificationStore, RuntimeSystemState};
use services::{ServiceRegistry, ServiceSnapshot};
use spin::Mutex;

pub static SERVICE_REGISTRY: Mutex<ServiceRegistry> = Mutex::new(ServiceRegistry::new());
pub static NOTIFICATIONS: Mutex<NotificationStore> = Mutex::new(NotificationStore::new());
pub static SYSTEM_STATE: Mutex<RuntimeSystemState> = Mutex::new(RuntimeSystemState::empty());

pub fn service_snapshots() -> alloc::vec::Vec<ServiceSnapshot> {
    SERVICE_REGISTRY.lock().snapshots()
}

pub fn system_state() -> RuntimeSystemState {
    *SYSTEM_STATE.lock()
}
