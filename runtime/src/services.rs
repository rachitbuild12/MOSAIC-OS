use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mosaic_abi::{IpcMessage, OsError, ServiceBus, ServiceId, ServiceStatus};

use crate::ipc::BoundedIpcQueue;
use crate::observability::{BoundedServiceLog, ServiceLogEntry};

pub const MAX_SERVICES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceLifecycle {
    Registered,
    Running,
    Stopped,
}

#[derive(Clone, Copy, Debug)]
pub struct ServiceMetadata {
    pub id: ServiceId,
    pub name: &'static str,
    pub description: &'static str,
    pub contract_version: (u16, u16),
    pub status: ServiceStatus,
    pub lifecycle: ServiceLifecycle,
}

#[derive(Clone, Debug)]
pub struct ServiceSnapshot {
    pub meta: ServiceMetadata,
    pub queued: usize,
    pub enqueued: u64,
    pub dequeued: u64,
    pub dropped: u64,
}

struct RegisteredService {
    meta: ServiceMetadata,
    ipc: BoundedIpcQueue,
}

/// Monolithic in-kernel service registry and bounded IPC bus.
/// Note: Services are native kernel-space modules, not isolated user-space processes.
pub struct ServiceRegistry {
    services: Vec<RegisteredService>,
    logs: BoundedServiceLog,
}

impl ServiceRegistry {
    pub const fn new() -> Self {
        Self {
            services: Vec::new(),
            logs: BoundedServiceLog::new(),
        }
    }

    pub fn register_with_meta(
        &mut self,
        id: ServiceId,
        name: &'static str,
        description: &'static str,
        contract_version: (u16, u16),
    ) -> Result<(), OsError> {
        if id.is_empty() || name.is_empty() {
            return Err(OsError::InvalidArgument);
        }
        if self.services.iter().any(|s| s.meta.id == id) {
            return Err(OsError::AlreadyExists);
        }
        if self.services.len() >= MAX_SERVICES {
            return Err(OsError::OutOfMemory);
        }
        self.services.push(RegisteredService {
            meta: ServiceMetadata {
                id,
                name,
                description,
                contract_version,
                status: ServiceStatus::Active,
                lifecycle: ServiceLifecycle::Running,
            },
            ipc: BoundedIpcQueue::new(),
        });
        self.logs.record(
            id,
            format!(
                "registered {} v{}.{}",
                name, contract_version.0, contract_version.1
            ),
        );
        Ok(())
    }

    pub fn discover(&self, id: ServiceId) -> Option<ServiceMetadata> {
        self.services
            .iter()
            .find(|s| s.meta.id == id)
            .map(|s| s.meta)
    }

    pub fn set_lifecycle(&mut self, id: ServiceId, lifecycle: ServiceLifecycle) -> Result<(), OsError> {
        let svc = self
            .services
            .iter_mut()
            .find(|s| s.meta.id == id)
            .ok_or(OsError::NotFound)?;
        svc.meta.lifecycle = lifecycle;
        if lifecycle == ServiceLifecycle::Stopped {
            svc.meta.status = ServiceStatus::Disabled;
        } else if lifecycle == ServiceLifecycle::Running {
            svc.meta.status = ServiceStatus::Active;
        }
        self.logs.record(id, format!("lifecycle -> {:?}", lifecycle));
        Ok(())
    }

    /// Safely unregisters a service and drains its pending IPC queue.
    pub fn unregister(&mut self, id: ServiceId) -> Result<(), OsError> {
        let pos = self
            .services
            .iter()
            .position(|s| s.meta.id == id)
            .ok_or(OsError::NotFound)?;
        let mut removed = self.services.remove(pos);
        while removed.ipc.pop().is_some() {}
        self.logs.record(id, String::from("unregistered"));
        Ok(())
    }

    pub fn snapshots(&self) -> Vec<ServiceSnapshot> {
        self.services
            .iter()
            .map(|s| ServiceSnapshot {
                meta: s.meta,
                queued: s.ipc.len(),
                enqueued: s.ipc.enqueued,
                dequeued: s.ipc.dequeued,
                dropped: s.ipc.dropped,
            })
            .collect()
    }

    pub fn recent_logs(&self) -> Vec<ServiceLogEntry> {
        self.logs.entries().iter().cloned().collect()
    }
}

impl ServiceBus for ServiceRegistry {
    fn register_service(&mut self, id: ServiceId) -> Result<(), OsError> {
        self.register_with_meta(id, id, "Native kernel service", (1, 0))
    }

    fn set_status(&mut self, id: ServiceId, status: ServiceStatus) -> Result<(), OsError> {
        let svc = self
            .services
            .iter_mut()
            .find(|s| s.meta.id == id)
            .ok_or(OsError::NotFound)?;
        svc.meta.status = status;
        self.logs.record(id, format!("status -> {:?}", status));
        Ok(())
    }

    fn send(&mut self, msg: IpcMessage) -> Result<(), OsError> {
        if msg.sender.is_empty() || msg.target.is_empty() || msg.payload_len > 256 {
            return Err(OsError::InvalidArgument);
        }
        let target_id = msg.target;
        let opcode = msg.opcode;
        let svc = self
            .services
            .iter_mut()
            .find(|s| s.meta.id == target_id)
            .ok_or(OsError::NotFound)?;

        if svc.meta.status != ServiceStatus::Active {
            return Err(OsError::PermissionDenied);
        }
        let res = svc.ipc.push(msg);
        if res.is_err() {
            self.logs
                .record(target_id, format!("ipc overflow (opcode={})", opcode));
        }
        res
    }

    fn try_recv(&mut self, target: ServiceId) -> Option<IpcMessage> {
        let svc = self.services.iter_mut().find(|s| s.meta.id == target)?;
        svc.ipc.pop()
    }
}
