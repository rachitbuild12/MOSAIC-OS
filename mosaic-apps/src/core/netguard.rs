//! MOSAIC Network Guard: packet validation, default-deny firewall,
//! capability-integrated network policies, download trust, and signed update checks.

use std::collections::VecDeque;

use crate::core::kernel::uptime_ms;
use crate::core::services::SystemRegistry;

pub const MAX_PACKET_BYTES: usize = 1536;
pub const MAX_AUDIT_EVENTS: usize = 64;
pub const MAX_FIREWALL_RULES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetPolicy {
    Allow,
    Deny,
    AskFirst,
}

impl NetPolicy {
    pub fn as_str(&self) -> &'static str {
        match self {
            NetPolicy::Allow => "Allow",
            NetPolicy::Deny => "Deny",
            NetPolicy::AskFirst => "Ask First",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            NetPolicy::Allow => NetPolicy::AskFirst,
            NetPolicy::AskFirst => NetPolicy::Deny,
            NetPolicy::Deny => NetPolicy::Allow,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Inbound,
    Outbound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportProto {
    Tcp,
    Udp,
    Icmp,
    Other(u8),
}

#[derive(Debug, Clone)]
pub struct ParsedPacket {
    pub src_ip: [u8; 4],
    pub dst_ip: [u8; 4],
    pub proto: TransportProto,
    pub src_port: u16,
    pub dst_port: u16,
    pub payload_len: usize,
    pub is_established_ack: bool,
}

#[derive(Debug, Clone)]
pub struct FirewallRule {
    pub name: String,
    pub direction: Direction,
    pub port: Option<u16>,
    pub allow: bool,
}

#[derive(Debug, Clone)]
pub struct SecurityEvent {
    pub timestamp_ms: u64,
    pub category: String,
    pub allowed: bool,
    pub summary: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterfaceStatus {
    Unavailable(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadTrustLevel {
    UntrustedExecutable,
    ScriptOrMarkup,
    PlainText,
    UnknownBinary,
}

#[derive(Debug, Clone)]
pub struct DownloadAssessment {
    pub detected_type: &'static str,
    pub trust: DownloadTrustLevel,
    pub warning: String,
}

#[derive(Debug, Clone)]
pub struct UpdatePackage<'a> {
    pub version: &'a str,
    pub payload: &'a [u8],
    pub signature: Option<&'a [u8]>,
}

pub struct NetworkGuard {
    pub interface_status: InterfaceStatus,
    pub firewall_enabled: bool,
    pub default_deny_inbound: bool,
    pub app_policies: Vec<(String, NetPolicy)>,
    pub rules: Vec<FirewallRule>,
    pub events: VecDeque<SecurityEvent>,
    pub packets_inspected: u64,
    pub packets_blocked: u64,
}

impl NetworkGuard {
    pub fn new() -> Self {
        Self {
            interface_status: InterfaceStatus::Unavailable(
                "No kernel NIC driver attached (Ethernet/Wi-Fi: Unavailable)",
            ),
            firewall_enabled: true,
            default_deny_inbound: true,
            app_policies: vec![
                ("browser".to_string(), NetPolicy::AskFirst),
                ("terminal".to_string(), NetPolicy::Allow),
                ("updates".to_string(), NetPolicy::AskFirst),
            ],
            rules: vec![
                FirewallRule {
                    name: "Allow Established TCP".to_string(),
                    direction: Direction::Inbound,
                    port: None,
                    allow: true,
                },
                FirewallRule {
                    name: "Allow DNS Outbound (53)".to_string(),
                    direction: Direction::Outbound,
                    port: Some(53),
                    allow: true,
                },
            ],
            events: VecDeque::new(),
            packets_inspected: 0,
            packets_blocked: 0,
        }
    }

    pub fn cycle_app_policy(&mut self, app_id: &str) {
        if let Some((_, pol)) = self.app_policies.iter_mut().find(|(id, _)| id == app_id) {
            *pol = pol.next();
            let new_pol = *pol;
            self.record_event(
                "Policy",
                true,
                format!("{} network policy -> {}", app_id, new_pol.as_str()),
                "Updated via Network Guard Control Center".to_string(),
            );
        }
    }

    pub fn record_event(
        &mut self,
        category: &str,
        allowed: bool,
        summary: String,
        reason: String,
    ) {
        if self.events.len() >= MAX_AUDIT_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(SecurityEvent {
            timestamp_ms: uptime_ms(),
            category: category.to_string(),
            allowed,
            summary,
            reason,
        });
    }

    /// Safely inspect and validate a raw Ethernet + IPv4 + TCP/UDP frame.
    /// Never panics or performs unsafe pointer arithmetic.
    pub fn inspect_raw_packet(&mut self, raw: &[u8]) -> Result<ParsedPacket, String> {
        self.packets_inspected += 1;
        if raw.len() > MAX_PACKET_BYTES {
            self.packets_blocked += 1;
            let msg = format!("Packet exceeds {} byte MTU bound ({} B)", MAX_PACKET_BYTES, raw.len());
            self.record_event("Packet", false, "Dropped oversized frame".to_string(), msg.clone());
            return Err(msg);
        }
        if raw.len() < 14 + 20 {
            self.packets_blocked += 1;
            let msg = format!("Truncated frame ({} B < 34 B minimum)", raw.len());
            self.record_event("Packet", false, "Dropped truncated frame".to_string(), msg.clone());
            return Err(msg);
        }

        let ethertype = u16::from_be_bytes([raw[12], raw[13]]);
        if ethertype != 0x0800 {
            self.packets_blocked += 1;
            let msg = format!("Unsupported EtherType 0x{:04X} (only IPv4 0x0800)", ethertype);
            self.record_event("Packet", false, "Dropped non-IPv4 frame".to_string(), msg.clone());
            return Err(msg);
        }

        let ip = &raw[14..];
        let version = ip[0] >> 4;
        let ihl = ((ip[0] & 0x0F) as usize) * 4;
        if version != 4 || ihl < 20 || ip.len() < ihl {
            self.packets_blocked += 1;
            let msg = "Malformed IPv4 header or invalid IHL".to_string();
            self.record_event("Packet", false, "Dropped malformed IPv4".to_string(), msg.clone());
            return Err(msg);
        }

        let total_len = u16::from_be_bytes([ip[2], ip[3]]) as usize;
        if total_len < ihl || total_len > ip.len() {
            self.packets_blocked += 1;
            let msg = format!("IPv4 total_len ({}) out of bounds ({})", total_len, ip.len());
            self.record_event("Packet", false, "Dropped length-mismatch IPv4".to_string(), msg.clone());
            return Err(msg);
        }

        let src_ip = [ip[12], ip[13], ip[14], ip[15]];
        let dst_ip = [ip[16], ip[17], ip[18], ip[19]];
        let proto_num = ip[9];
        let l4 = &ip[ihl..total_len];

        let (proto, src_port, dst_port, hdr_len, is_ack) = match proto_num {
            6 => {
                if l4.len() < 20 {
                    self.packets_blocked += 1;
                    let msg = "Truncated TCP header".to_string();
                    self.record_event("Packet", false, "Dropped truncated TCP".to_string(), msg.clone());
                    return Err(msg);
                }
                let sp = u16::from_be_bytes([l4[0], l4[1]]);
                let dp = u16::from_be_bytes([l4[2], l4[3]]);
                let flags = l4[13];
                (TransportProto::Tcp, sp, dp, 20, (flags & 0x10) != 0)
            }
            17 => {
                if l4.len() < 8 {
                    self.packets_blocked += 1;
                    let msg = "Truncated UDP header".to_string();
                    self.record_event("Packet", false, "Dropped truncated UDP".to_string(), msg.clone());
                    return Err(msg);
                }
                let sp = u16::from_be_bytes([l4[0], l4[1]]);
                let dp = u16::from_be_bytes([l4[2], l4[3]]);
                (TransportProto::Udp, sp, dp, 8, false)
            }
            1 => (TransportProto::Icmp, 0, 0, 0, false),
            other => (TransportProto::Other(other), 0, 0, 0, false),
        };

        Ok(ParsedPacket {
            src_ip,
            dst_ip,
            proto,
            src_port,
            dst_port,
            payload_len: l4.len().saturating_sub(hdr_len),
            is_established_ack: is_ack,
        })
    }

    /// Evaluate firewall + capability permissions for a packet.
    pub fn evaluate_packet(
        &mut self,
        pkt: &ParsedPacket,
        direction: Direction,
        app_id: &str,
        reg: &SystemRegistry,
    ) -> Result<(), String> {
        // 1. Capability check via existing MOSAIC Capability Engine
        if !reg.is_capability_enabled("net.ethernet") {
            self.packets_blocked += 1;
            let reason = "Capability 'net.ethernet' is disabled".to_string();
            self.record_event("Capability", false, format!("Blocked {} {:?} port {}", app_id, direction, pkt.dst_port), reason.clone());
            return Err(reason);
        }
        let dir_cap = match direction {
            Direction::Inbound => "net.inbound",
            Direction::Outbound => "net.outbound",
        };
        if !reg.is_capability_enabled(dir_cap) {
            self.packets_blocked += 1;
            let reason = format!("Capability '{}' is disabled", dir_cap);
            self.record_event("Capability", false, format!("Blocked {:?} traffic", direction), reason.clone());
            return Err(reason);
        }

        // 2. App-level policy check (Allow / Ask First / Deny)
        if let Some((_, pol)) = self.app_policies.iter().find(|(id, _)| id == app_id) {
            match pol {
                NetPolicy::Deny => {
                    self.packets_blocked += 1;
                    let reason = format!("App '{}' network policy is Deny", app_id);
                    self.record_event("Policy", false, format!("Denied {} -> :{}", app_id, pkt.dst_port), reason.clone());
                    return Err(reason);
                }
                NetPolicy::AskFirst => {
                    self.packets_blocked += 1;
                    let reason = format!("App '{}' requires user confirmation (Ask First)", app_id);
                    self.record_event("Policy", false, format!("Prompted {} -> :{}", app_id, pkt.dst_port), reason.clone());
                    return Err(reason);
                }
                NetPolicy::Allow => {}
            }
        }

        // 3. Firewall rules + default-deny unsolicited inbound
        if !self.firewall_enabled {
            return Ok(());
        }

        if direction == Direction::Inbound {
            if pkt.is_established_ack {
                self.record_event(
                    "Firewall",
                    true,
                    format!("Allowed established inbound :{}", pkt.dst_port),
                    "Matched established TCP ACK".to_string(),
                );
                return Ok(());
            }
            for rule in &self.rules {
                if rule.direction == Direction::Inbound && rule.port == Some(pkt.dst_port) {
                    if rule.allow {
                        self.record_event(
                            "Firewall",
                            true,
                            format!("Allowed inbound :{}", pkt.dst_port),
                            format!("Matched rule '{}'", rule.name),
                        );
                        return Ok(());
                    } else {
                        self.packets_blocked += 1;
                        let reason = format!("Blocked by inbound rule '{}'", rule.name);
                        self.record_event("Firewall", false, format!("Blocked inbound :{}", pkt.dst_port), reason.clone());
                        return Err(reason);
                    }
                }
            }
            if self.default_deny_inbound {
                self.packets_blocked += 1;
                let reason = format!(
                    "Default-deny blocked unsolicited inbound connection to port {}",
                    pkt.dst_port
                );
                self.record_event("Firewall", false, format!("Blocked inbound :{}", pkt.dst_port), reason.clone());
                return Err(reason);
            }
        } else {
            for rule in &self.rules {
                if rule.direction == Direction::Outbound && rule.port == Some(pkt.dst_port) && !rule.allow {
                    self.packets_blocked += 1;
                    let reason = format!("Blocked by outbound rule '{}'", rule.name);
                    self.record_event("Firewall", false, format!("Blocked outbound :{}", pkt.dst_port), reason.clone());
                    return Err(reason);
                }
            }
        }

        self.record_event(
            "Firewall",
            true,
            format!("Allowed {:?} :{}", direction, pkt.dst_port),
            "Permitted by policy".to_string(),
        );
        Ok(())
    }

    /// Download Trust: identify file type by magic bytes and warn on untrusted executables.
    /// Never claims an unknown file is safe based on extension alone.
    pub fn assess_download(&mut self, filename: &str, bytes: &[u8]) -> DownloadAssessment {
        let assessment = if bytes.starts_with(b"MZ") {
            DownloadAssessment {
                detected_type: "Windows PE Executable (MZ)",
                trust: DownloadTrustLevel::UntrustedExecutable,
                warning: format!(
                    "WARNING: '{}' is an executable binary. Untrusted executables cannot be verified safe.",
                    filename
                ),
            }
        } else if bytes.starts_with(b"\x7FELF") {
            DownloadAssessment {
                detected_type: "ELF Executable",
                trust: DownloadTrustLevel::UntrustedExecutable,
                warning: format!(
                    "WARNING: '{}' is an ELF executable. Do not run without verified signature.",
                    filename
                ),
            }
        } else if bytes.starts_with(b"#!") || bytes.starts_with(b"<!DOCTYPE") || bytes.starts_with(b"<html") {
            DownloadAssessment {
                detected_type: "Script / HTML Document",
                trust: DownloadTrustLevel::ScriptOrMarkup,
                warning: format!(
                    "Caution: '{}' contains markup/script text. Open only in sandboxed viewer.",
                    filename
                ),
            }
        } else if bytes.iter().all(|&b| b == b'\n' || b == b'\r' || b == b'\t' || (0x20..=0x7E).contains(&b)) {
            DownloadAssessment {
                detected_type: "Plain Text",
                trust: DownloadTrustLevel::PlainText,
                warning: format!(
                    "Text file '{}' inspected (extension alone does not guarantee safety).",
                    filename
                ),
            }
        } else {
            DownloadAssessment {
                detected_type: "Unknown Binary",
                trust: DownloadTrustLevel::UnknownBinary,
                warning: format!(
                    "Untrusted: '{}' is an unknown binary format and cannot be marked safe.",
                    filename
                ),
            }
        };

        self.record_event(
            "Download",
            assessment.trust == DownloadTrustLevel::PlainText,
            format!("{} -> {}", filename, assessment.detected_type),
            assessment.warning.clone(),
        );
        assessment
    }

    /// Secure Updates: reject unsigned/empty packages; never execute unverified updates.
    /// Cryptographic signature verification requires a pinned Ed25519 key & crypto backend (Not Implemented).
    pub fn verify_update_package(&mut self, pkg: &UpdatePackage<'_>) -> Result<(), String> {
        if pkg.payload.is_empty() {
            let err = "Rejected empty update package".to_string();
            self.record_event("Update", false, format!("Update {} rejected", pkg.version), err.clone());
            return Err(err);
        }
        let Some(sig) = pkg.signature else {
            let err = format!("Rejected unsigned update package '{}'", pkg.version);
            self.record_event("Update", false, format!("Unsigned update {}", pkg.version), err.clone());
            return Err(err);
        };
        if sig.len() < 64 {
            let err = format!("Rejected malformed signature on update '{}'", pkg.version);
            self.record_event("Update", false, format!("Invalid sig {}", pkg.version), err.clone());
            return Err(err);
        }
        let err = "Signature verification backend Not Implemented (no trusted root key / Ed25519 verifier); update withheld for safety".to_string();
        self.record_event("Update", false, format!("Update {} withheld", pkg.version), err.clone());
        Err(err)
    }
}
