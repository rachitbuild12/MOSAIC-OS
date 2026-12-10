use alloc::string::String;
use alloc::vec::Vec;
use mosaic_abi::{CapabilityGate, OsError, Permission};

use crate::manifest::{CapPermission, DeclarativeManifest, MAX_CONFIG_ENTRIES};

pub const MAX_CAPABILITIES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapLifecycle {
    Installed,
    Enabled,
    Disabled,
}

#[derive(Clone, Debug)]
pub struct InstalledCapability {
    pub manifest: DeclarativeManifest,
    pub lifecycle: CapLifecycle,
    pub granted: Vec<CapPermission>,
    pub run_count: u64,
    pub denied_count: u64,
}

#[derive(Clone, Debug)]
pub struct CapabilitySummary {
    pub id: String,
    pub name: String,
    pub version: String,
    pub lifecycle: CapLifecycle,
    pub granted_count: usize,
    pub required_count: usize,
    pub run_count: u64,
    pub denied_count: u64,
}

/// Logical capability registry and permission manager.
/// NOTE: Enforces logical permissions inside a monolithic Ring-0 kernel,
/// NOT a hardware-enforced sandbox.
pub struct CapabilityRegistry {
    items: Vec<InstalledCapability>,
}

impl CapabilityRegistry {
    pub const fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub fn install(&mut self, manifest: DeclarativeManifest) -> Result<(), OsError> {
        if self.items.iter().any(|c| c.manifest.id == manifest.id) {
            return Err(OsError::AlreadyExists);
        }
        if self.items.len() >= MAX_CAPABILITIES {
            return Err(OsError::OutOfMemory);
        }
        // Dependency validation: every dependency must be installed (and not self).
        for dep in &manifest.dependencies {
            if dep == &manifest.id {
                return Err(OsError::InvalidArgument);
            }
            if !self.items.iter().any(|c| &c.manifest.id == dep) {
                return Err(OsError::NotFound);
            }
        }
        self.items.push(InstalledCapability {
            manifest,
            lifecycle: CapLifecycle::Installed,
            granted: Vec::new(),
            run_count: 0,
            denied_count: 0,
        });
        Ok(())
    }

    pub fn inspect(&self, id: &str) -> Option<&InstalledCapability> {
        self.items.iter().find(|c| c.manifest.id == id)
    }

    pub fn inspect_mut(&mut self, id: &str) -> Option<&mut InstalledCapability> {
        self.items.iter_mut().find(|c| c.manifest.id == id)
    }

    pub fn summaries(&self) -> Vec<CapabilitySummary> {
        self.items
            .iter()
            .map(|c| CapabilitySummary {
                id: c.manifest.id.clone(),
                name: c.manifest.name.clone(),
                version: c.manifest.version.clone(),
                lifecycle: c.lifecycle,
                granted_count: c.granted.len(),
                required_count: c.manifest.required_permissions.len(),
                run_count: c.run_count,
                denied_count: c.denied_count,
            })
            .collect()
    }

    pub fn configure(&mut self, id: &str, key: &str, value: &str) -> Result<(), OsError> {
        let cap = self.inspect_mut(id).ok_or(OsError::NotFound)?;
        if let Some(entry) = cap.manifest.config.iter_mut().find(|e| e.key == key) {
            entry.value = String::from(value);
            return Ok(());
        }
        if cap.manifest.config.len() >= MAX_CONFIG_ENTRIES {
            return Err(OsError::OutOfMemory);
        }
        cap.manifest.config.push(crate::manifest::ConfigEntry {
            key: String::from(key),
            value: String::from(value),
        });
        Ok(())
    }

    pub fn enable(&mut self, id: &str) -> Result<(), OsError> {
        // Verify all dependencies are enabled (or at least installed).
        let deps = self
            .inspect(id)
            .ok_or(OsError::NotFound)?
            .manifest
            .dependencies
            .clone();
        for dep in &deps {
            if !self.items.iter().any(|c| &c.manifest.id == dep) {
                return Err(OsError::NotFound);
            }
        }
        let cap = self.inspect_mut(id).ok_or(OsError::NotFound)?;
        cap.lifecycle = CapLifecycle::Enabled;
        Ok(())
    }

    pub fn disable(&mut self, id: &str) -> Result<(), OsError> {
        let cap = self.inspect_mut(id).ok_or(OsError::NotFound)?;
        cap.lifecycle = CapLifecycle::Disabled;
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> Result<(), OsError> {
        // Refuse removal if another installed capability depends on `id`.
        if self
            .items
            .iter()
            .any(|c| c.manifest.id != id && c.manifest.dependencies.iter().any(|d| d == id))
        {
            return Err(OsError::InvalidArgument);
        }
        let pos = self
            .items
            .iter()
            .position(|c| c.manifest.id == id)
            .ok_or(OsError::NotFound)?;
        self.items.remove(pos);
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Permission Manager
    // -----------------------------------------------------------------------

    pub fn request_permissions(&self, id: &str) -> Result<Vec<CapPermission>, OsError> {
        let cap = self.inspect(id).ok_or(OsError::NotFound)?;
        Ok(cap.manifest.required_permissions.clone())
    }

    pub fn grant_permission(&mut self, id: &str, perm: CapPermission) -> Result<(), OsError> {
        let cap = self.inspect_mut(id).ok_or(OsError::NotFound)?;
        if !cap.manifest.required_permissions.contains(&perm) {
            return Err(OsError::InvalidArgument);
        }
        if !cap.granted.contains(&perm) {
            cap.granted.push(perm);
        }
        Ok(())
    }

    pub fn revoke_permission(&mut self, id: &str, perm: CapPermission) -> Result<(), OsError> {
        let cap = self.inspect_mut(id).ok_or(OsError::NotFound)?;
        cap.granted.retain(|&p| p != perm);
        Ok(())
    }

    pub fn granted_permissions(&self, id: &str) -> Result<Vec<CapPermission>, OsError> {
        let cap = self.inspect(id).ok_or(OsError::NotFound)?;
        Ok(cap.granted.clone())
    }

    pub fn check_cap_permission(&self, id: &str, perm: CapPermission) -> Result<(), OsError> {
        let cap = self.inspect(id).ok_or(OsError::NotFound)?;
        if cap.lifecycle != CapLifecycle::Enabled {
            return Err(OsError::PermissionDenied);
        }
        if !cap.granted.contains(&perm) {
            return Err(OsError::PermissionDenied);
        }
        Ok(())
    }
}

impl CapabilityGate for CapabilityRegistry {
    fn is_enabled(&self, cap_id: &str) -> bool {
        self.inspect(cap_id)
            .map(|c| c.lifecycle == CapLifecycle::Enabled)
            .unwrap_or(false)
    }

    fn check_permission(&self, cap_id: &str, perm: Permission) -> Result<(), OsError> {
        let mapped = match perm {
            Permission::SystemControl | Permission::SerialLog => CapPermission::ClockRead,
            Permission::ServiceIpc => CapPermission::NotifySend,
            _ => CapPermission::SysInfoRead,
        };
        self.check_cap_permission(cap_id, mapped)
    }

    fn set_enabled(&mut self, cap_id: &str, enabled: bool) -> Result<(), OsError> {
        if enabled {
            self.enable(cap_id)
        } else {
            self.disable(cap_id)
        }
    }
}
