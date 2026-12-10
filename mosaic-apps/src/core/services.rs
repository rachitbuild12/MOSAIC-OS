//! Service Registry, Capability Registry, and Application Registry for MOSAIC OS.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceState {
    Running,
    Stopped,
}

#[derive(Debug, Clone)]
pub struct ServiceInfo {
    pub name: String,
    pub description: String,
    pub state: ServiceState,
}

#[derive(Debug, Clone)]
pub struct CapabilityInfo {
    pub name: String,
    pub description: String,
    pub scope: String,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct AppInfo {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct SystemRegistry {
    pub services: Vec<ServiceInfo>,
    pub capabilities: Vec<CapabilityInfo>,
    pub apps: Vec<AppInfo>,
}

impl SystemRegistry {
    pub fn new() -> Self {
        Self {
            services: vec![
                ServiceInfo {
                    name: "vfs-service".to_string(),
                    description: "Sandboxed virtual filesystem provider".to_string(),
                    state: ServiceState::Running,
                },
                ServiceInfo {
                    name: "notification-service".to_string(),
                    description: "Bounded system notification bus".to_string(),
                    state: ServiceState::Running,
                },
                ServiceInfo {
                    name: "settings-service".to_string(),
                    description: "Persistent user and desktop configuration".to_string(),
                    state: ServiceState::Running,
                },
                ServiceInfo {
                    name: "sysmon-service".to_string(),
                    description: "Kernel telemetry and diagnostic collector".to_string(),
                    state: ServiceState::Running,
                },
                ServiceInfo {
                    name: "terminal-service".to_string(),
                    description: "Command parser and execution shell".to_string(),
                    state: ServiceState::Running,
                },
                ServiceInfo {
                    name: "slides-service".to_string(),
                    description: "Native presentation deck renderer".to_string(),
                    state: ServiceState::Running,
                },
            ],
            capabilities: vec![
                CapabilityInfo {
                    name: "vfs.read".to_string(),
                    description: "Read files and list directories inside VFS".to_string(),
                    scope: "storage".to_string(),
                    enabled: true,
                },
                CapabilityInfo {
                    name: "vfs.write".to_string(),
                    description: "Create, rename, and modify files in VFS".to_string(),
                    scope: "storage".to_string(),
                    enabled: true,
                },
                CapabilityInfo {
                    name: "vfs.delete".to_string(),
                    description: "Delete files and directories from VFS".to_string(),
                    scope: "storage".to_string(),
                    enabled: true,
                },
                CapabilityInfo {
                    name: "ui.notifications".to_string(),
                    description: "Emit and dismiss desktop notifications".to_string(),
                    scope: "ui".to_string(),
                    enabled: true,
                },
                CapabilityInfo {
                    name: "sys.diagnostics".to_string(),
                    description: "Read kernel memory frames and uptime".to_string(),
                    scope: "kernel".to_string(),
                    enabled: true,
                },
                CapabilityInfo {
                    name: "settings.persist".to_string(),
                    description: "Write persistent configuration to state store".to_string(),
                    scope: "config".to_string(),
                    enabled: true,
                },
                CapabilityInfo {
                    name: "net.ethernet".to_string(),
                    description: "Access Ethernet / network interface hardware".to_string(),
                    scope: "network".to_string(),
                    enabled: false,
                },
                CapabilityInfo {
                    name: "net.outbound".to_string(),
                    description: "Initiate outbound network connections".to_string(),
                    scope: "network".to_string(),
                    enabled: false,
                },
                CapabilityInfo {
                    name: "net.inbound".to_string(),
                    description: "Accept inbound network connections".to_string(),
                    scope: "network".to_string(),
                    enabled: false,
                },
            ],
            apps: vec![
                AppInfo {
                    id: "files".to_string(),
                    name: "Files".to_string(),
                    description: "VFS file manager & search".to_string(),
                },
                AppInfo {
                    id: "terminal".to_string(),
                    name: "Terminal".to_string(),
                    description: "Native command shell".to_string(),
                },
                AppInfo {
                    id: "settings".to_string(),
                    name: "Settings".to_string(),
                    description: "System & desktop preferences".to_string(),
                },
                AppInfo {
                    id: "sysmon".to_string(),
                    name: "System Monitor".to_string(),
                    description: "Kernel & service diagnostics".to_string(),
                },
                AppInfo {
                    id: "notifications".to_string(),
                    name: "Notifications".to_string(),
                    description: "Alert & event center".to_string(),
                },
                AppInfo {
                    id: "slides".to_string(),
                    name: "Slides".to_string(),
                    description: "Presentation viewer".to_string(),
                },
            ],
        }
    }

    pub fn is_capability_enabled(&self, name: &str) -> bool {
        self.capabilities
            .iter()
            .find(|c| c.name == name)
            .is_some_and(|c| c.enabled)
    }

    pub fn inspect_capability(&self, name: &str) -> Option<&CapabilityInfo> {
        self.capabilities.iter().find(|c| c.name == name)
    }

    pub fn set_capability(&mut self, name: &str, enabled: bool) -> Result<(), String> {
        if let Some(cap) = self.capabilities.iter_mut().find(|c| c.name == name) {
            cap.enabled = enabled;
            Ok(())
        } else {
            Err(format!("Unknown capability: {}", name))
        }
    }
}
