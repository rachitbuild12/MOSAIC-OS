//! Native Control Center (Settings, Profiles, Capabilities & Network Guard) for MOSAIC OS.

use crate::core::netguard::{Direction, InterfaceStatus, NetworkGuard, ParsedPacket, TransportProto, UpdatePackage};
use crate::core::notifications::{NotificationCenter, NotificationLevel};
use crate::core::services::SystemRegistry;
use crate::core::settings::{Settings, SettingsStore};
use crate::core::vfs::Vfs;
use crate::ui::framebuffer::{Framebuffer, Rect};
use crate::ui::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlTab {
    General,
    Capabilities,
    NetworkGuard,
}

pub struct SettingsApp {
    pub active_tab: ControlTab,
    pub status: String,
}

impl SettingsApp {
    pub fn new() -> Self {
        Self {
            active_tab: ControlTab::General,
            status: "Control Center ready".to_string(),
        }
    }

    pub fn save_settings(
        &mut self,
        settings: &Settings,
        store: &SettingsStore,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
    ) {
        if !reg.is_capability_enabled("settings.persist") {
            self.status = "Blocked: capability 'settings.persist' is disabled".to_string();
            return;
        }
        match store.save(settings) {
            Ok(()) => {
                self.status = "Saved settings to state/settings.db".to_string();
                notifs.push(
                    "settings-service",
                    "Settings Saved",
                    &format!(
                        "Profile: {}, Theme: {}, Font: {}%",
                        settings.profile.as_str(),
                        settings.theme.as_str(),
                        settings.font_scale
                    ),
                    NotificationLevel::Success,
                );
            }
            Err(e) => self.status = e,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_click(
        &mut self,
        x: i32,
        y: i32,
        area: Rect,
        settings: &mut Settings,
        store: &SettingsStore,
        reg: &mut SystemRegistry,
        notifs: &mut NotificationCenter,
        netguard: &mut NetworkGuard,
    ) {
        let tabs = tab_rects(area);
        if tabs.general.contains(x, y) {
            self.active_tab = ControlTab::General;
            return;
        }
        if tabs.capabilities.contains(x, y) {
            self.active_tab = ControlTab::Capabilities;
            return;
        }
        if tabs.netguard.contains(x, y) {
            self.active_tab = ControlTab::NetworkGuard;
            return;
        }

        match self.active_tab {
            ControlTab::General => {
                self.click_general(x, y, area, settings, store, reg, notifs);
            }
            ControlTab::Capabilities => {
                for (i, cap) in reg.capabilities.iter_mut().enumerate() {
                    let btn = cap_btn_rect(area, i);
                    if btn.contains(x, y) {
                        cap.enabled = !cap.enabled;
                        let msg = format!(
                            "{} -> {}",
                            cap.name,
                            if cap.enabled { "ACTIVE" } else { "DISABLED" }
                        );
                        self.status = msg.clone();
                        notifs.push(
                            "settings-service",
                            "Capability Updated",
                            &msg,
                            NotificationLevel::Warning,
                        );
                        return;
                    }
                }
            }
            ControlTab::NetworkGuard => {
                self.click_netguard(x, y, area, reg, notifs, netguard);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn click_general(
        &mut self,
        x: i32,
        y: i32,
        area: Rect,
        settings: &mut Settings,
        store: &SettingsStore,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
    ) {
        let l = general_layout(area);
        let mut changed = false;

        if l.profile_btn.contains(x, y) {
            settings.profile = settings.profile.next();
            changed = true;
        } else if l.theme_btn.contains(x, y) {
            settings.theme = settings.theme.next();
            changed = true;
        } else if l.font_dec.contains(x, y) {
            settings.font_scale = (settings.font_scale - 10).max(80);
            changed = true;
        } else if l.font_inc.contains(x, y) {
            settings.font_scale = (settings.font_scale + 10).min(150);
            changed = true;
        } else if l.status_bar_btn.contains(x, y) {
            settings.show_status_bar = !settings.show_status_bar;
            changed = true;
        } else if l.scroll_dec.contains(x, y) {
            settings.scroll_speed = (settings.scroll_speed - 6).max(12);
            changed = true;
        } else if l.scroll_inc.contains(x, y) {
            settings.scroll_speed = (settings.scroll_speed + 6).min(120);
            changed = true;
        } else if l.clock_btn.contains(x, y) {
            settings.show_desktop_clock = !settings.show_desktop_clock;
            changed = true;
        } else if l.save_btn.contains(x, y) {
            self.save_settings(settings, store, reg, notifs);
            return;
        }

        if changed && settings.auto_save {
            self.save_settings(settings, store, reg, notifs);
        }
    }

    fn click_netguard(
        &mut self,
        x: i32,
        y: i32,
        area: Rect,
        reg: &SystemRegistry,
        notifs: &mut NotificationCenter,
        netguard: &mut NetworkGuard,
    ) {
        let nl = netguard_layout(area);
        if nl.fw_toggle.contains(x, y) {
            netguard.firewall_enabled = !netguard.firewall_enabled;
            self.status = format!(
                "Firewall {}",
                if netguard.firewall_enabled { "Enabled (Default-Deny)" } else { "Disabled" }
            );
            return;
        }
        if nl.test_malformed.contains(x, y) {
            let err = netguard.inspect_raw_packet(&[0x45, 0x00, 0x00]).unwrap_err();
            self.status = format!("Packet rejected: {}", err);
            return;
        }
        if nl.test_inbound.contains(x, y) {
            let pkt = ParsedPacket {
                src_ip: [192, 168, 1, 50],
                dst_ip: [10, 0, 2, 15],
                proto: TransportProto::Tcp,
                src_port: 51234,
                dst_port: 22,
                payload_len: 0,
                is_established_ack: false,
            };
            let res = netguard.evaluate_packet(&pkt, Direction::Inbound, "browser", reg);
            self.status = res.err().unwrap_or_else(|| "Allowed".to_string());
            return;
        }
        if nl.test_download.contains(x, y) {
            let assess = netguard.assess_download("installer.exe", b"MZ\x90\x00");
            self.status = assess.warning.clone();
            notifs.push(
                "netguard-service",
                "Download Trust Warning",
                &assess.warning,
                NotificationLevel::Warning,
            );
            return;
        }
        if nl.test_update.contains(x, y) {
            let pkg = UpdatePackage {
                version: "0.2.0",
                payload: b"kernel-update",
                signature: None,
            };
            let err = netguard.verify_update_package(&pkg).unwrap_err();
            self.status = err;
            return;
        }

        let app_ids: Vec<String> = netguard.app_policies.iter().map(|(id, _)| id.clone()).collect();
        for (i, id) in app_ids.into_iter().enumerate() {
            if policy_btn_rect(area, i).contains(x, y) {
                netguard.cycle_app_policy(&id);
                self.status = format!("Updated network policy for {}", id);
                return;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        fb: &mut Framebuffer,
        area: Rect,
        pal: &Palette,
        settings: &Settings,
        vfs: &Vfs,
        reg: &SystemRegistry,
        netguard: &NetworkGuard,
    ) {
        fb.fill_rect(area, pal.bg);

        let tabs = tab_rects(area);
        fb.draw_button(tabs.general, "General & Profiles", pal, self.active_tab == ControlTab::General);
        fb.draw_button(tabs.capabilities, "Capabilities", pal, self.active_tab == ControlTab::Capabilities);
        fb.draw_button(tabs.netguard, "Network Guard", pal, self.active_tab == ControlTab::NetworkGuard);

        match self.active_tab {
            ControlTab::General => self.render_general(fb, area, pal, settings, vfs),
            ControlTab::Capabilities => self.render_capabilities(fb, area, pal, reg),
            ControlTab::NetworkGuard => self.render_netguard(fb, area, pal, reg, netguard),
        }

        fb.draw_text(area.x + 12, area.y + area.height - 22, &self.status, pal.muted_text, 12, false);
    }

    fn render_general(&self, fb: &mut Framebuffer, area: Rect, pal: &Palette, settings: &Settings, vfs: &Vfs) {
        let l = general_layout(area);
        fb.fill_rect(l.panel, pal.panel_bg);
        fb.stroke_rect(l.panel, pal.border, 1);

        let lx = l.panel.x + 14;
        let mut ly = l.panel.y + 14;
        fb.draw_text(lx, ly, "System Preferences & User Profile", pal.accent, 15, true);
        ly += 30;

        fb.draw_text(lx, ly + 5, &format!("Active Profile: {}", settings.profile.as_str()), pal.text, 13, true);
        fb.draw_button(l.profile_btn, "Switch Profile", pal, false);
        ly += 36;

        fb.draw_text(lx, ly + 5, &format!("Theme: {}", settings.theme.as_str()), pal.text, 13, false);
        fb.draw_button(l.theme_btn, "Switch Theme", pal, false);
        ly += 36;

        fb.draw_text(lx, ly + 5, &format!("Font Scale: {}%", settings.font_scale), pal.text, 13, false);
        fb.draw_button(l.font_dec, "-", pal, false);
        fb.draw_button(l.font_inc, "+", pal, false);
        ly += 36;

        fb.draw_text(
            lx,
            ly + 5,
            &format!("Status Bar: {}", if settings.show_status_bar { "Visible" } else { "Hidden" }),
            pal.text,
            13,
            false,
        );
        fb.draw_button(l.status_bar_btn, "Toggle", pal, settings.show_status_bar);
        ly += 36;

        fb.draw_text(lx, ly + 5, &format!("Scroll Speed: {} px", settings.scroll_speed), pal.text, 13, false);
        fb.draw_button(l.scroll_dec, "-", pal, false);
        fb.draw_button(l.scroll_inc, "+", pal, false);
        ly += 36;

        fb.draw_text(
            lx,
            ly + 5,
            &format!("Desktop Clock: {}", if settings.show_desktop_clock { "On" } else { "Off" }),
            pal.text,
            13,
            false,
        );
        fb.draw_button(l.clock_btn, "Toggle", pal, settings.show_desktop_clock);
        ly += 40;

        let st = vfs.storage_stats();
        fb.draw_text(
            lx,
            ly,
            &format!(
                "Storage: VFS {} B ({} files) | Host Disk {} GB free / {} GB total",
                st.vfs_used_bytes,
                st.file_count,
                st.disk_free_bytes / (1024 * 1024 * 1024),
                st.disk_total_bytes / (1024 * 1024 * 1024)
            ),
            pal.muted_text,
            12,
            false,
        );

        fb.draw_button(l.save_btn, "Save & Persist", pal, true);
    }

    fn render_capabilities(&self, fb: &mut Framebuffer, area: Rect, pal: &Palette, reg: &SystemRegistry) {
        let panel = Rect {
            x: area.x + 12,
            y: area.y + 46,
            width: area.width - 24,
            height: area.height - 80,
        };
        fb.fill_rect(panel, pal.panel_bg);
        fb.stroke_rect(panel, pal.border, 1);

        fb.draw_text(
            panel.x + 14,
            panel.y + 12,
            "Capability Permissions (Active vs Disabled)",
            pal.accent,
            15,
            true,
        );

        for (i, cap) in reg.capabilities.iter().enumerate() {
            let cy = panel.y + 42 + (i as i32) * 44;
            if cy + 36 > panel.y + panel.height {
                break;
            }
            fb.draw_text(panel.x + 14, cy, &format!("{} [{}]", cap.name, cap.scope), pal.text, 13, true);
            fb.draw_text(panel.x + 14, cy + 17, &cap.description, pal.muted_text, 11, false);
            fb.draw_button(
                cap_btn_rect(area, i),
                if cap.enabled { "Active" } else { "Disabled" },
                pal,
                cap.enabled,
            );
        }
    }

    fn render_netguard(
        &self,
        fb: &mut Framebuffer,
        area: Rect,
        pal: &Palette,
        reg: &SystemRegistry,
        netguard: &NetworkGuard,
    ) {
        let nl = netguard_layout(area);
        fb.fill_rect(nl.left, pal.panel_bg);
        fb.stroke_rect(nl.left, pal.border, 1);
        fb.fill_rect(nl.right, pal.panel_bg);
        fb.stroke_rect(nl.right, pal.border, 1);

        let lx = nl.left.x + 12;
        let mut ly = nl.left.y + 12;
        fb.draw_text_in(lx, ly, "MOSAIC Network Guard", pal.accent, 15, true, nl.left);
        ly += 24;

        let InterfaceStatus::Unavailable(iface_msg) = netguard.interface_status;
        fb.draw_text_in(lx, ly, &format!("Interface: {}", iface_msg), pal.danger, 12, false, nl.left);
        ly += 20;
        fb.draw_text_in(
            lx,
            ly,
            &format!(
                "Firewall: {} | Default-Deny Inbound: {}",
                if netguard.firewall_enabled { "Active" } else { "Disabled" },
                if netguard.default_deny_inbound { "Yes" } else { "No" }
            ),
            pal.text,
            12,
            false,
            nl.left,
        );
        ly += 20;
        fb.draw_text_in(
            lx,
            ly,
            &format!(
                "Inspected: {} pkts | Blocked: {} pkts | Net Cap: {}",
                netguard.packets_inspected,
                netguard.packets_blocked,
                if reg.is_capability_enabled("net.ethernet") { "Active" } else { "Disabled" }
            ),
            pal.muted_text,
            12,
            false,
            nl.left,
        );
        ly += 28;

        fb.draw_button(nl.fw_toggle, if netguard.firewall_enabled { "Disable FW" } else { "Enable FW" }, pal, netguard.firewall_enabled);
        fb.draw_button(nl.test_malformed, "Test Malformed Pkt", pal, false);
        fb.draw_button(nl.test_inbound, "Test Inbound Block", pal, false);
        fb.draw_button(nl.test_download, "Test Download Trust", pal, false);
        fb.draw_button(nl.test_update, "Test Update Sig", pal, false);

        ly += 74;
        fb.draw_text_in(lx, ly, "App Network Policies (Allow / Ask First / Deny)", pal.text, 13, true, nl.left);
        for (i, (app_id, pol)) in netguard.app_policies.iter().enumerate() {
            let py = ly + 24 + (i as i32) * 32;
            fb.draw_text_in(lx, py + 6, app_id, pal.text, 13, false, nl.left);
            fb.draw_button(policy_btn_rect(area, i), pol.as_str(), pal, false);
        }

        // Right panel: Security Audit Log & Unavailable features
        let rx = nl.right.x + 12;
        let mut ry = nl.right.y + 12;
        fb.draw_text_in(rx, ry, "Security Audit Log & Explanations", pal.accent, 14, true, nl.right);
        ry += 22;
        fb.draw_text_in(
            rx,
            ry,
            "Active Connections: Unavailable (no NIC driver)",
            pal.muted_text,
            11,
            false,
            nl.right,
        );
        ry += 16;
        fb.draw_text_in(
            rx,
            ry,
            "Signed Update Crypto: Not Implemented (withheld)",
            pal.muted_text,
            11,
            false,
            nl.right,
        );
        ry += 24;

        for ev in netguard.events.iter().rev().take(9) {
            if ry + 34 > nl.right.y + nl.right.height {
                break;
            }
            let col = if ev.allowed { pal.success } else { pal.danger };
            fb.draw_text_in(
                rx,
                ry,
                &format!("[{}] {}", ev.category, ev.summary),
                col,
                12,
                true,
                nl.right,
            );
            fb.draw_text_in(rx, ry + 15, &ev.reason, pal.muted_text, 11, false, nl.right);
            ry += 34;
        }
    }
}

struct TabRects {
    general: Rect,
    capabilities: Rect,
    netguard: Rect,
}

fn tab_rects(area: Rect) -> TabRects {
    let y = area.y + 10;
    TabRects {
        general: Rect { x: area.x + 12, y, width: 156, height: 28 },
        capabilities: Rect { x: area.x + 174, y, width: 120, height: 28 },
        netguard: Rect { x: area.x + 300, y, width: 136, height: 28 },
    }
}

struct GeneralLayout {
    panel: Rect,
    profile_btn: Rect,
    theme_btn: Rect,
    font_dec: Rect,
    font_inc: Rect,
    status_bar_btn: Rect,
    scroll_dec: Rect,
    scroll_inc: Rect,
    clock_btn: Rect,
    save_btn: Rect,
}

fn general_layout(area: Rect) -> GeneralLayout {
    let panel = Rect {
        x: area.x + 12,
        y: area.y + 46,
        width: area.width - 24,
        height: area.height - 80,
    };
    let bx = panel.x + panel.width - 150;
    let y0 = panel.y + 42;
    GeneralLayout {
        panel,
        profile_btn: Rect { x: bx, y: y0, width: 130, height: 26 },
        theme_btn: Rect { x: bx, y: y0 + 36, width: 130, height: 26 },
        font_dec: Rect { x: bx, y: y0 + 72, width: 60, height: 26 },
        font_inc: Rect { x: bx + 70, y: y0 + 72, width: 60, height: 26 },
        status_bar_btn: Rect { x: bx, y: y0 + 108, width: 130, height: 26 },
        scroll_dec: Rect { x: bx, y: y0 + 144, width: 60, height: 26 },
        scroll_inc: Rect { x: bx + 70, y: y0 + 144, width: 60, height: 26 },
        clock_btn: Rect { x: bx, y: y0 + 180, width: 130, height: 26 },
        save_btn: Rect {
            x: panel.x + 14,
            y: panel.y + panel.height - 40,
            width: 160,
            height: 28,
        },
    }
}

fn cap_btn_rect(area: Rect, idx: usize) -> Rect {
    Rect {
        x: area.x + area.width - 116,
        y: area.y + 88 + (idx as i32) * 44,
        width: 88,
        height: 26,
    }
}

struct NetGuardLayout {
    left: Rect,
    right: Rect,
    fw_toggle: Rect,
    test_malformed: Rect,
    test_inbound: Rect,
    test_download: Rect,
    test_update: Rect,
}

fn netguard_layout(area: Rect) -> NetGuardLayout {
    let x = area.x + 12;
    let y = area.y + 46;
    let w = area.width - 24;
    let half = (w - 10) / 2;
    let left = Rect { x, y, width: half, height: area.height - 80 };
    let right = Rect { x: x + half + 10, y, width: w - half - 10, height: area.height - 80 };
    let bx = left.x + 12;
    let by = left.y + 104;
    NetGuardLayout {
        left,
        right,
        fw_toggle: Rect { x: bx, y: by, width: 106, height: 26 },
        test_malformed: Rect { x: bx + 112, y: by, width: 152, height: 26 },
        test_inbound: Rect { x: bx + 270, y: by, width: 150, height: 26 },
        test_download: Rect { x: bx, y: by + 32, width: 156, height: 26 },
        test_update: Rect { x: bx + 162, y: by + 32, width: 140, height: 26 },
    }
}

fn policy_btn_rect(area: Rect, idx: usize) -> Rect {
    let nl = netguard_layout(area);
    Rect {
        x: nl.left.x + nl.left.width - 118,
        y: nl.left.y + 198 + (idx as i32) * 32,
        width: 102,
        height: 26,
    }
}
