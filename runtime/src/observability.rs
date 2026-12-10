use alloc::collections::VecDeque;
use alloc::string::String;
use mosaic_abi::ServiceId;

pub const MAX_SERVICE_LOGS: usize = 64;

#[derive(Clone, Debug)]
pub struct ServiceLogEntry {
    pub service_id: ServiceId,
    pub event: String,
}

/// Bounded circular log for service lifecycle and IPC observability.
pub struct BoundedServiceLog {
    entries: VecDeque<ServiceLogEntry>,
}

impl BoundedServiceLog {
    pub const fn new() -> Self {
        Self {
            entries: VecDeque::new(),
        }
    }

    pub fn record(&mut self, service_id: ServiceId, event: String) {
        if self.entries.len() >= MAX_SERVICE_LOGS {
            self.entries.pop_front();
        }
        self.entries.push_back(ServiceLogEntry { service_id, event });
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn entries(&self) -> &VecDeque<ServiceLogEntry> {
        &self.entries
    }
}
