use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mosaic_abi::OsError;

use crate::interpreter::{self, CapabilityHost};
use crate::manifest::{self, CapPermission, MAX_MANIFEST_BYTES};
use crate::registry::{CapLifecycle, CapabilityRegistry};

pub const FOCUS_MODE_MANIFEST: &str = "\
id = cap.focus_mode
name = Focus Mode
version = 1.0.0
desc = Minimizes distractions and notifies the user
perm = clock.read
perm = notify.send
allow = read_clock
allow = send_notification
cfg = duration_min:25
op = read_clock
op = send_notification: Focus Mode Active (25m)
";

struct TestHost {
    ticks: u64,
    timers: Vec<u64>,
    notifications: Vec<String>,
}

impl TestHost {
    fn new() -> Self {
        Self {
            ticks: 1234,
            timers: Vec::new(),
            notifications: Vec::new(),
        }
    }
}

impl CapabilityHost for TestHost {
    fn read_clock_ticks(&mut self) -> u64 {
        self.ticks
    }

    fn start_timer(&mut self, ticks: u64) {
        self.timers.push(ticks);
    }

    fn send_notification(&mut self, message: &str) {
        self.notifications.push(String::from(message));
    }

    fn inspect_sysinfo(&mut self) -> String {
        String::from("MOSAIC-OK")
    }
}

pub fn run_capability_engine_verification() {
    let mut reg = CapabilityRegistry::new();
    let mut host = TestHost::new();

    // -----------------------------------------------------------------------
    // A. Negative Security Tests
    // -----------------------------------------------------------------------
    // 1. Malformed manifest (missing id/version, bad syntax)
    assert_eq!(manifest::parse_manifest(""), Err(OsError::InvalidArgument));
    assert_eq!(
        manifest::parse_manifest("not_a_kv_line"),
        Err(OsError::InvalidArgument)
    );
    let oversized = "a".repeat(MAX_MANIFEST_BYTES + 1);
    assert_eq!(
        manifest::parse_manifest(&oversized),
        Err(OsError::InvalidArgument)
    );

    // 2. Unknown instruction
    let bad_op = "id=x\nname=x\nversion=1\nop=exec_arbitrary_ptr\n";
    assert_eq!(manifest::parse_manifest(bad_op), Err(OsError::InvalidArgument));

    // 3. Invalid/missing dependency
    let bad_dep = "id=cap.child\nname=Child\nversion=1\ndep=cap.missing_parent\n";
    let child_m = manifest::parse_manifest(bad_dep).unwrap();
    assert_eq!(reg.install(child_m), Err(OsError::NotFound));

    // -----------------------------------------------------------------------
    // B. Focus Mode End-to-End Demo
    // -----------------------------------------------------------------------
    let focus_m = manifest::parse_manifest(FOCUS_MODE_MANIFEST).expect("parse Focus Mode");
    reg.install(focus_m).expect("install Focus Mode");

    // Inspect requested permissions
    let reqs = reg.request_permissions("cap.focus_mode").expect("request perms");
    assert_eq!(
        reqs,
        alloc::vec![CapPermission::ClockRead, CapPermission::NotifySend]
    );

    // Disabled/Installed capability cannot run
    assert_eq!(
        interpreter::execute_capability(&mut reg, "cap.focus_mode", &mut host, None).err(),
        Some(OsError::PermissionDenied)
    );

    // Configure without rebuilding kernel
    reg.configure("cap.focus_mode", "duration_min", "45")
        .expect("configure");
    assert_eq!(
        reg.inspect("cap.focus_mode")
            .unwrap()
            .manifest
            .config[0]
            .value,
        "45"
    );

    // Grant clock & notification permissions, enable, and run
    reg.grant_permission("cap.focus_mode", CapPermission::ClockRead)
        .expect("grant clock");
    reg.grant_permission("cap.focus_mode", CapPermission::NotifySend)
        .expect("grant notify");
    reg.enable("cap.focus_mode").expect("enable Focus Mode");

    let report = interpreter::execute_capability(&mut reg, "cap.focus_mode", &mut host, None)
        .expect("run Focus Mode");
    assert_eq!(report.steps_executed, 2);
    assert_eq!(host.notifications.len(), 1);

    // Execution step limit enforcement
    assert_eq!(
        interpreter::execute_capability(&mut reg, "cap.focus_mode", &mut host, Some(1)).err(),
        Some(OsError::QueueFull)
    );

    // Revoke notification permission and run again -> denied!
    reg.revoke_permission("cap.focus_mode", CapPermission::NotifySend)
        .expect("revoke notify");
    assert_eq!(
        interpreter::execute_capability(&mut reg, "cap.focus_mode", &mut host, None).err(),
        Some(OsError::PermissionDenied)
    );
    assert_eq!(host.notifications.len(), 1); // No second notification sent

    // Disable and remove capability
    reg.disable("cap.focus_mode").expect("disable Focus Mode");
    assert_eq!(
        reg.inspect("cap.focus_mode").unwrap().lifecycle,
        CapLifecycle::Disabled
    );
    reg.remove("cap.focus_mode").expect("remove Focus Mode");
    assert!(reg.inspect("cap.focus_mode").is_none());
    assert_eq!(
        interpreter::execute_capability(&mut reg, "cap.focus_mode", &mut host, None).err(),
        Some(OsError::NotFound)
    );
    let _ = format!("focus verified");
}
