use mosaic_abi::{IpcMessage, OsError, ServiceBus, ServiceStatus};

use crate::initial_services::{
    self, NotificationStore, RuntimeSystemState, OP_NOTIFY_PUSH, SVC_APPREG, SVC_CLOCK, SVC_NOTIFY,
    SVC_STORAGE, SVC_SYSINFO,
};
use crate::ipc::{self, IPC_QUEUE_CAPACITY};
use crate::services::{ServiceLifecycle, ServiceRegistry};

pub fn run_service_ipc_verification() {
    let mut reg = ServiceRegistry::new();

    // 1. Register & discover service with contract version
    reg.register_with_meta("test.echo", "Echo Service", "Test IPC target", (1, 2))
        .expect("register test.echo");
    let meta = reg.discover("test.echo").expect("discover test.echo");
    assert_eq!(meta.contract_version, (1, 2));
    assert_eq!(meta.status, ServiceStatus::Active);
    assert_eq!(meta.lifecycle, ServiceLifecycle::Running);

    // Duplicate registration rejected
    assert_eq!(reg.register_service("test.echo"), Err(OsError::AlreadyExists));

    // 2. Send and receive bounded IPC message
    let msg = ipc::make_message("kernel.test", "test.echo", 42, b"ping").expect("make_message");
    reg.send(msg).expect("send ping");
    let recv = reg.try_recv("test.echo").expect("recv ping");
    assert_eq!(recv.opcode, 42);
    assert_eq!(&recv.payload[..recv.payload_len], b"ping");

    // 3. Invalid destination & invalid payload length
    let bad_dst = ipc::make_message("kernel.test", "no.such.svc", 1, b"hi").unwrap();
    assert_eq!(reg.send(bad_dst), Err(OsError::NotFound));

    let bad_len = IpcMessage {
        sender: "kernel.test",
        target: "test.echo",
        opcode: 1,
        payload_len: 300,
        payload: [0; 256],
    };
    assert_eq!(reg.send(bad_len), Err(OsError::InvalidArgument));

    // 4. Queue overflow handling
    for i in 0..IPC_QUEUE_CAPACITY {
        let m = ipc::make_message("kernel.test", "test.echo", i as u32, b"x").unwrap();
        reg.send(m).expect("enqueue within bound");
    }
    let overflow = ipc::make_message("kernel.test", "test.echo", 99, b"overflow").unwrap();
    assert_eq!(reg.send(overflow), Err(OsError::QueueFull));

    // 5. Inspect status & bounded logs
    let snaps = reg.snapshots();
    let echo_snap = snaps.iter().find(|s| s.meta.id == "test.echo").unwrap();
    assert_eq!(echo_snap.queued, IPC_QUEUE_CAPACITY);
    assert_eq!(echo_snap.dropped, 1);
    assert!(!reg.recent_logs().is_empty());

    // 6. Unregister service safely
    reg.unregister("test.echo").expect("unregister test.echo");
    assert!(reg.discover("test.echo").is_none());
    let after_unreg = ipc::make_message("kernel.test", "test.echo", 1, b"hi").unwrap();
    assert_eq!(reg.send(after_unreg), Err(OsError::NotFound));

    // 7. Register & pump all 5 initial native services
    initial_services::register_initial_services(&mut reg).expect("register initial services");
    for id in [SVC_CLOCK, SVC_NOTIFY, SVC_SYSINFO, SVC_STORAGE, SVC_APPREG] {
        assert!(reg.discover(id).is_some(), "missing initial service");
    }

    let nmsg = ipc::make_message("kernel.boot", SVC_NOTIFY, OP_NOTIFY_PUSH, b"Services online").unwrap();
    reg.send(nmsg).expect("notify send");
    let mut notifs = NotificationStore::new();
    let handled = initial_services::pump_initial_services(&mut reg, &mut notifs, &RuntimeSystemState::empty());
    assert_eq!(handled, 1);
    assert_eq!(notifs.items.len(), 1);
}
