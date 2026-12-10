use alloc::string::String;
use alloc::vec::Vec;
use mosaic_abi::OsError;

pub const MAX_MANIFEST_BYTES: usize = 2048;
pub const MAX_INSTRUCTIONS: usize = 32;
pub const MAX_EXECUTION_STEPS: usize = 64;
pub const MAX_PAYLOAD_LEN: usize = 128;
pub const MAX_DEPENDENCIES: usize = 8;
pub const MAX_CONFIG_ENTRIES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapPermission {
    ClockRead,
    TimerStart,
    NotifySend,
    SysInfoRead,
}

impl CapPermission {
    pub fn parse(s: &str) -> Result<Self, OsError> {
        match s.trim() {
            "clock.read" => Ok(Self::ClockRead),
            "timer.start" => Ok(Self::TimerStart),
            "notify.send" => Ok(Self::NotifySend),
            "sysinfo.read" => Ok(Self::SysInfoRead),
            _ => Err(OsError::InvalidArgument),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClockRead => "clock.read",
            Self::TimerStart => "timer.start",
            Self::NotifySend => "notify.send",
            Self::SysInfoRead => "sysinfo.read",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllowedOp {
    ReadClock,
    StartTimer,
    SendNotification,
    InspectSysInfo,
}

impl AllowedOp {
    pub fn parse(s: &str) -> Result<Self, OsError> {
        match s.trim() {
            "read_clock" => Ok(Self::ReadClock),
            "start_timer" => Ok(Self::StartTimer),
            "send_notification" => Ok(Self::SendNotification),
            "inspect_sysinfo" => Ok(Self::InspectSysInfo),
            _ => Err(OsError::InvalidArgument),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CapInstruction {
    ReadClock,
    StartTimer { ticks: u64 },
    SendNotification(String),
    InspectSysInfo,
}

impl CapInstruction {
    pub fn op_kind(&self) -> AllowedOp {
        match self {
            Self::ReadClock => AllowedOp::ReadClock,
            Self::StartTimer { .. } => AllowedOp::StartTimer,
            Self::SendNotification(_) => AllowedOp::SendNotification,
            Self::InspectSysInfo => AllowedOp::InspectSysInfo,
        }
    }

    pub fn required_permission(&self) -> CapPermission {
        match self {
            Self::ReadClock => CapPermission::ClockRead,
            Self::StartTimer { .. } => CapPermission::TimerStart,
            Self::SendNotification(_) => CapPermission::NotifySend,
            Self::InspectSysInfo => CapPermission::SysInfoRead,
        }
    }

    pub fn parse(s: &str) -> Result<Self, OsError> {
        let trimmed = s.trim();
        if trimmed == "read_clock" {
            return Ok(Self::ReadClock);
        }
        if trimmed == "inspect_sysinfo" {
            return Ok(Self::InspectSysInfo);
        }
        if let Some(arg) = trimmed.strip_prefix("start_timer:") {
            let ticks: u64 = arg.trim().parse().map_err(|_| OsError::InvalidArgument)?;
            return Ok(Self::StartTimer { ticks });
        }
        if let Some(msg) = trimmed.strip_prefix("send_notification:") {
            let msg = msg.trim();
            if msg.is_empty() || msg.len() > MAX_PAYLOAD_LEN {
                return Err(OsError::InvalidArgument);
            }
            return Ok(Self::SendNotification(String::from(msg)));
        }
        Err(OsError::InvalidArgument)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigEntry {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclarativeManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub required_permissions: Vec<CapPermission>,
    pub allowed_operations: Vec<AllowedOp>,
    pub dependencies: Vec<String>,
    pub config: Vec<ConfigEntry>,
    pub program: Vec<CapInstruction>,
}

/// Parses and validates a declarative capability manifest under strict security limits.
pub fn parse_manifest(src: &str) -> Result<DeclarativeManifest, OsError> {
    if src.is_empty() || src.len() > MAX_MANIFEST_BYTES {
        return Err(OsError::InvalidArgument);
    }

    let mut id = String::new();
    let mut name = String::new();
    let mut version = String::new();
    let mut description = String::new();
    let mut required_permissions = Vec::new();
    let mut allowed_operations = Vec::new();
    let mut dependencies = Vec::new();
    let mut config = Vec::new();
    let mut program = Vec::new();

    for raw_line in src.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            return Err(OsError::InvalidArgument);
        };
        let key = key.trim();
        let val = val.trim();
        if val.len() > MAX_PAYLOAD_LEN {
            return Err(OsError::InvalidArgument);
        }

        match key {
            "id" => id = String::from(val),
            "name" => name = String::from(val),
            "version" => version = String::from(val),
            "desc" => description = String::from(val),
            "perm" => {
                let p = CapPermission::parse(val)?;
                if !required_permissions.contains(&p) {
                    required_permissions.push(p);
                }
            }
            "allow" => {
                let op = AllowedOp::parse(val)?;
                if !allowed_operations.contains(&op) {
                    allowed_operations.push(op);
                }
            }
            "dep" => {
                if dependencies.len() >= MAX_DEPENDENCIES || val.is_empty() {
                    return Err(OsError::InvalidArgument);
                }
                dependencies.push(String::from(val));
            }
            "cfg" => {
                if config.len() >= MAX_CONFIG_ENTRIES {
                    return Err(OsError::InvalidArgument);
                }
                let Some((ck, cv)) = val.split_once(':') else {
                    return Err(OsError::InvalidArgument);
                };
                config.push(ConfigEntry {
                    key: String::from(ck.trim()),
                    value: String::from(cv.trim()),
                });
            }
            "op" => {
                if program.len() >= MAX_INSTRUCTIONS {
                    return Err(OsError::InvalidArgument);
                }
                program.push(CapInstruction::parse(val)?);
            }
            _ => return Err(OsError::InvalidArgument),
        }
    }

    if id.is_empty() || name.is_empty() || version.is_empty() {
        return Err(OsError::InvalidArgument);
    }

    Ok(DeclarativeManifest {
        id,
        name,
        version,
        description,
        required_permissions,
        allowed_operations,
        dependencies,
        config,
        program,
    })
}
