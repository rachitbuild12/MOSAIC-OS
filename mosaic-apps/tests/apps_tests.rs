use std::fs;
use std::path::PathBuf;

use mosaic_apps::core::kernel::{allocator_stats, disk_info, memory_info, system_info, uptime_ms};
use mosaic_apps::core::notifications::{NotificationCenter, NotificationLevel, MAX_NOTIFICATIONS};
use mosaic_apps::core::settings::{SettingsStore, Theme};
use mosaic_apps::core::vfs::Vfs;
use mosaic_apps::shell::{ActiveApp, DesktopShell};
use mosaic_apps::ui::framebuffer::Framebuffer;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mosaic_apps_test_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn copy_sample_vfs(dst: &PathBuf) {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("vfs_root");
    fs::create_dir_all(dst.join("docs")).unwrap();
    fs::copy(manifest.join("readme.txt"), dst.join("readme.txt")).unwrap();
    fs::copy(manifest.join("docs/overview.slide"), dst.join("docs/overview.slide")).unwrap();
}

#[test]
fn test_files_create_rename_search_and_delete() {
    let root = temp_dir("files");
    let vfs_dir = root.join("vfs");
    let state_dir = root.join("state");
    copy_sample_vfs(&vfs_dir);

    let vfs = Vfs::new(&vfs_dir).unwrap();
    let store = SettingsStore::new(&state_dir).unwrap();
    let mut shell = DesktopShell::new(vfs, store);

    shell
        .files_app
        .create_dir(&shell.vfs, &shell.registry, &mut shell.notifications, "notes")
        .unwrap();
    shell
        .files_app
        .create_file(
            &shell.vfs,
            &shell.registry,
            &mut shell.notifications,
            "/notes/todo.txt",
            "Build MOSAIC OS apps",
        )
        .unwrap();

    // Select and rename todo.txt -> tasks.txt
    shell.files_app.cwd = "/notes".to_string();
    shell.files_app.refresh(&shell.vfs);
    assert_eq!(shell.files_app.entries.len(), 1);
    shell.files_app.selected = Some(0);

    shell
        .files_app
        .rename_selected(&shell.vfs, &shell.registry, &mut shell.notifications, "tasks.txt")
        .unwrap();
    assert_eq!(shell.files_app.entries[0].name, "tasks.txt");

    // Advanced file search
    shell.files_app.search_input = "tasks".to_string();
    shell.files_app.run_search(&shell.vfs);
    let results = shell.files_app.search_results.as_ref().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].vfs_path, "/notes/tasks.txt");

    // Delete file
    shell.files_app.selected = Some(0);
    shell
        .files_app
        .delete_selected(&shell.vfs, &shell.registry, &mut shell.notifications)
        .unwrap();
    assert!(shell.vfs.read_file("/notes/tasks.txt").is_err());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn test_terminal_commands_and_capability_gating() {
    let root = temp_dir("term");
    let vfs_dir = root.join("vfs");
    let state_dir = root.join("state");
    copy_sample_vfs(&vfs_dir);

    let vfs = Vfs::new(&vfs_dir).unwrap();
    let store = SettingsStore::new(&state_dir).unwrap();
    let mut shell = DesktopShell::new(vfs, store);

    let cmds = [
        "help",
        "sysinfo",
        "memory",
        "uptime",
        "apps",
        "services",
        "capabilities",
        "capability inspect vfs.read",
        "pwd",
        "ls",
        "cd docs",
        "pwd",
        "cat overview.slide",
        "capability disable vfs.read",
        "cat overview.slide",
        "capability enable vfs.read",
    ];
    for c in cmds {
        shell
            .terminal_app
            .execute_line(c, &shell.vfs, &mut shell.registry, &mut shell.notifications);
    }

    let out = shell.terminal_app.output_lines.join("\n");
    assert!(out.contains("MOSAIC OS Architecture Overview"));
    assert!(out.contains("capability 'vfs.read' is disabled"));
    assert!(out.contains("vfs-service"));
    assert!(out.contains("Page Size:"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn test_settings_change_and_persistence() {
    let root = temp_dir("settings");
    let vfs_dir = root.join("vfs");
    let state_dir = root.join("state");
    copy_sample_vfs(&vfs_dir);

    {
        let vfs = Vfs::new(&vfs_dir).unwrap();
        let store = SettingsStore::new(&state_dir).unwrap();
        let mut shell = DesktopShell::new(vfs, store);

        shell.settings.theme = Theme::Ocean;
        shell.settings.font_scale = 120;
        shell.settings.scroll_speed = 60;
        shell.settings_app.save_settings(
            &shell.settings,
            &shell.settings_store,
            &shell.registry,
            &mut shell.notifications,
        );
    }

    // Restart and verify persistence
    {
        let vfs = Vfs::new(&vfs_dir).unwrap();
        let store = SettingsStore::new(&state_dir).unwrap();
        let shell = DesktopShell::new(vfs, store);
        assert_eq!(shell.settings.theme, Theme::Ocean);
        assert_eq!(shell.settings.font_scale, 120);
        assert_eq!(shell.settings.scroll_speed, 60);
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn test_sysmon_matches_real_kernel_data() {
    let root = temp_dir("sysmon");
    let vfs_dir = root.join("vfs");
    let state_dir = root.join("state");
    copy_sample_vfs(&vfs_dir);

    let vfs = Vfs::new(&vfs_dir).unwrap();
    let store = SettingsStore::new(&state_dir).unwrap();
    let mut shell = DesktopShell::new(vfs, store);

    let mem = memory_info();
    let sys = system_info();
    let up = uptime_ms();
    let disk = disk_info(shell.vfs.root());
    let _alloc = allocator_stats();

    assert!(mem.page_size_bytes >= 4096);
    assert!(mem.total_frames > 0);
    assert!(mem.total_frames >= mem.available_frames);
    assert!(sys.processor_count >= 1);
    assert!(up > 0);
    assert!(disk.total_bytes > 0);

    shell
        .sysmon_app
        .run_diagnostics(&shell.vfs, &shell.registry, &mut shell.notifications);
    assert!(shell.sysmon_app.last_diagnostic.starts_with("OK:"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn test_notifications_bounded_and_dismissible() {
    let mut nc = NotificationCenter::new();
    for i in 0..(MAX_NOTIFICATIONS + 10) {
        nc.push(
            "test-service",
            &format!("Alert {}", i),
            "Event body",
            NotificationLevel::Info,
        );
    }
    assert_eq!(nc.total_stored(), MAX_NOTIFICATIONS);
    assert_eq!(nc.active_count(), MAX_NOTIFICATIONS);

    let first_id = nc.active()[0].id;
    assert!(nc.dismiss(first_id));
    assert_eq!(nc.active_count(), MAX_NOTIFICATIONS - 1);

    nc.dismiss_all();
    assert_eq!(nc.active_count(), 0);
}

#[test]
fn test_render_all_apps_including_slides() {
    let root = temp_dir("render");
    let vfs_dir = root.join("vfs");
    let state_dir = root.join("state");
    copy_sample_vfs(&vfs_dir);

    let vfs = Vfs::new(&vfs_dir).unwrap();
    let store = SettingsStore::new(&state_dir).unwrap();
    let mut shell = DesktopShell::new(vfs, store);
    let mut fb = Framebuffer::new(1020, 680);

    for app in [
        ActiveApp::Files,
        ActiveApp::Terminal,
        ActiveApp::Settings,
        ActiveApp::SysMon,
        ActiveApp::Notifications,
        ActiveApp::Slides,
    ] {
        shell.active_app = app;
        shell.render(&mut fb);
        let unique: std::collections::HashSet<u32> = fb.pixels.iter().copied().collect();
        assert!(unique.len() > 3, "App {:?} should render visible UI", app);
    }

    assert_eq!(shell.slides_app.slides.len(), 4);
    shell.slides_app.next();
    assert_eq!(shell.slides_app.current_slide, 1);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn test_network_guard_packet_validation_and_firewall() {
    use mosaic_apps::core::netguard::{
        Direction, DownloadTrustLevel, NetPolicy, NetworkGuard, ParsedPacket, TransportProto,
        UpdatePackage, MAX_PACKET_BYTES,
    };
    use mosaic_apps::core::services::SystemRegistry;

    let mut ng = NetworkGuard::new();
    let mut reg = SystemRegistry::new();

    // 1. Malformed / truncated / oversized packets rejected safely
    assert!(ng.inspect_raw_packet(&[0x45, 0x00]).is_err());
    let oversized = vec![0u8; MAX_PACKET_BYTES + 10];
    assert!(ng.inspect_raw_packet(&oversized).is_err());

    // Valid Ethernet + IPv4 + TCP frame (54 bytes)
    let mut valid = vec![0u8; 54];
    valid[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
    valid[14] = 0x45; // IPv4, IHL=5 (20 bytes)
    valid[16..18].copy_from_slice(&40u16.to_be_bytes()); // total_len = 40
    valid[23] = 6; // TCP
    valid[36..38].copy_from_slice(&80u16.to_be_bytes()); // dst_port = 80
    let parsed = ng.inspect_raw_packet(&valid).expect("Valid IPv4/TCP packet should parse");
    assert_eq!(parsed.dst_port, 80);

    // 2. Capability denial when net.ethernet is disabled (default)
    assert!(ng.evaluate_packet(&parsed, Direction::Outbound, "terminal", &reg).is_err());

    // Enable network capabilities
    reg.set_capability("net.ethernet", true).unwrap();
    reg.set_capability("net.outbound", true).unwrap();
    reg.set_capability("net.inbound", true).unwrap();

    // Terminal has Allow policy -> outbound allowed
    assert!(ng.evaluate_packet(&parsed, Direction::Outbound, "terminal", &reg).is_ok());

    // Browser has Ask First policy -> blocked until allowed
    assert!(ng.evaluate_packet(&parsed, Direction::Outbound, "browser", &reg).is_err());
    ng.cycle_app_policy("browser"); // AskFirst -> Deny
    assert_eq!(ng.app_policies[0].1, NetPolicy::Deny);
    ng.cycle_app_policy("browser"); // Deny -> Allow
    assert!(ng.evaluate_packet(&parsed, Direction::Outbound, "browser", &reg).is_ok());

    // 3. Default-deny unsolicited inbound, allow established ACK
    let unsolicited = ParsedPacket {
        src_ip: [1, 2, 3, 4],
        dst_ip: [10, 0, 2, 15],
        proto: TransportProto::Tcp,
        src_port: 40000,
        dst_port: 22,
        payload_len: 0,
        is_established_ack: false,
    };
    assert!(ng.evaluate_packet(&unsolicited, Direction::Inbound, "terminal", &reg).is_err());

    let established = ParsedPacket {
        is_established_ack: true,
        ..unsolicited
    };
    assert!(ng.evaluate_packet(&established, Direction::Inbound, "terminal", &reg).is_ok());

    // 4. Download Trust & Update verification
    let exe = ng.assess_download("setup.exe", b"MZ\x90\x00");
    assert_eq!(exe.trust, DownloadTrustLevel::UntrustedExecutable);
    let bin = ng.assess_download("safe.txt", &[0x00, 0xFF, 0x10]);
    assert_eq!(bin.trust, DownloadTrustLevel::UnknownBinary);

    let pkg = UpdatePackage {
        version: "1.0.0",
        payload: b"data",
        signature: None,
    };
    assert!(ng.verify_update_package(&pkg).is_err());
}

#[test]
fn test_profiles_and_command_palette() {
    use mosaic_apps::apps::settings::ControlTab;
    use mosaic_apps::core::settings::UserProfile;

    let root = temp_dir("ux");
    let vfs_dir = root.join("vfs");
    let state_dir = root.join("state");
    copy_sample_vfs(&vfs_dir);

    {
        let vfs = Vfs::new(&vfs_dir).unwrap();
        let store = SettingsStore::new(&state_dir).unwrap();
        let mut shell = DesktopShell::new(vfs, store);

        shell.toggle_command_palette();
        assert!(shell.palette_open);
        shell.palette_query = "Network".to_string();
        let actions = shell.palette_actions();
        assert_eq!(actions[0].0, "open:netguard");
        shell.run_palette_action(actions[0].0);
        assert_eq!(shell.active_app, ActiveApp::Settings);
        assert_eq!(shell.settings_app.active_tab, ControlTab::NetworkGuard);

        shell.settings.profile = UserProfile::Development;
        shell.settings_app.save_settings(
            &shell.settings,
            &shell.settings_store,
            &shell.registry,
            &mut shell.notifications,
        );
    }

    {
        let vfs = Vfs::new(&vfs_dir).unwrap();
        let store = SettingsStore::new(&state_dir).unwrap();
        let shell = DesktopShell::new(vfs, store);
        assert_eq!(shell.settings.profile, UserProfile::Development);
    }

    let _ = fs::remove_dir_all(&root);
}
