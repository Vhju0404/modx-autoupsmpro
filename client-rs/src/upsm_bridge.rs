//! Clean SSOT bridge connecting `nro_game::GameApp` (real 1-to-1 TeaMobi v250 Pure Rust client)
//! directly to `nro_swarm::bot::fsm::BotFsm` (Auto Up SM & Vàng Pro engine) + `ClientHubBridge`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nro_game::gen::{Char, GameCanvas, GameScr, LoginScr};
use nro_game::platform::{
    send_raw_packet, set_disconnect_tap, set_global_proxy, set_hud_painter, set_mask_credentials,
    set_packet_tap, set_service_tx_filter, GameConfig, Session_ME, Session_ME2,
};
use nro_swarm::bot::fsm::BotFsm;
use nro_swarm::bot::profile::TrainProfile;
use nro_swarm::ipc::HubCommand;
use nro_swarm::proto::codec::Packet;
use nro_swarm::proto::rx;
use nro_swarm::proxy::{random_session_id, ProxyConfig, ProxyKind};
use nro_swarm::session_conn::apply_server_cmd;
use nro_swarm::state::{ScreenPhase, SessionState};
use nro_swarm::world::graph::MapGraph;
use nro_swarm::world::shared::SharedWorld;

use crate::app::WindowCommand;
use crate::hub_bridge::ClientHubBridge;
use crate::hud::{
    apply_relay_sync_to_bridge, apply_upsm_visuals, dismiss_obstructing_popups,
    hide_zone_panel_now, paint_upsm_hud_overlay, render_upsm_hud_snapshot, reset_hud_overlay,
    sync_game_visual_for_tx, RelayHudMetrics,
};

thread_local! {
    static RX_TAP_QUEUE: RefCell<VecDeque<(bool, i8, Vec<u8>)>> = const { RefCell::new(VecDeque::new()) };
    static DISCONNECT_TAP_QUEUE: RefCell<VecDeque<bool>> = const { RefCell::new(VecDeque::new()) };
    static BOT_OWNS_PHYSICS: RefCell<bool> = const { RefCell::new(false) };
}

const MAX_TAP_QUEUE: usize = 2048;

#[derive(Clone, Debug)]
pub struct UpsmBridgeConfig {
    pub account_id: String,
    pub username: String,
    pub password: String,
    pub target_server_name: String,
    pub target_host: String,
    pub target_port: u16,
    pub lock_target_server: bool,
    pub hub_port: u16,
    pub relay_port: u16,
    pub base_proxy: ProxyConfig,
    pub privacy_mode: bool,
    pub profile: TrainProfile,
}

pub fn format_proxy_spec(p: &ProxyConfig) -> String {
    match p.kind {
        ProxyKind::Direct => String::new(),
        ProxyKind::Http => {
            if !p.username.is_empty() {
                format!("http://{}:{}@{}:{}", p.username, p.password, p.host, p.port)
            } else {
                format!("http://{}:{}", p.host, p.port)
            }
        }
        ProxyKind::Socks5 => {
            if !p.username.is_empty() {
                format!("socks5://{}:{}@{}:{}", p.username, p.password, p.host, p.port)
            } else {
                format!("socks5://{}:{}", p.host, p.port)
            }
        }
    }
}

pub struct UpsmBridge {
    pub cfg: UpsmBridgeConfig,
    pub world: Arc<SharedWorld>,
    pub graph: Arc<MapGraph>,
    pub st: SessionState,
    pub fsm: BotFsm,
    pub hub: Option<ClientHubBridge>,
    pub show_hud: bool,
    pub mask_credentials: bool,
    pub black_screen: bool,
    pub no_attack_anim: bool,
    pub measured_fps: u32,
    pub quit_requested: bool,
    pub grid_override: Option<bool>,
    pub eco_label: String,
    connect_io: bool,

    started_at: Instant,
    last_bot_tick_at: Instant,
    last_tele_at: Instant,
    last_map_id: u16,
    last_zone_id: i8,
    last_zones_updated_ms: i64,

    login_sent: bool,
    login_sent_at: Option<Instant>,
    handshake_ready_at: Option<Instant>,
    next_connect_at: Option<Instant>,
    kyc_sent_at: Option<Instant>,
    create_sent_at: Option<Instant>,
    create_attempts: u32,
    choose_sent: bool,
    manual_zone_ui_until: Option<Instant>,
    ever_connected_relay: bool,
    last_relay_hits: u32,
    relay_metrics: Option<RelayHudMetrics>,
    next_sec_reconnect_at: Option<Instant>,
}

impl UpsmBridge {
    pub fn new(world: Arc<SharedWorld>, cfg: UpsmBridgeConfig, connect_ipc: bool) -> Self {
        let eco_label = if cfg.profile.eco_mode.is_empty() {
            "maponly".to_string()
        } else {
            cfg.profile.eco_mode.clone()
        };
        let fsm = BotFsm::new(cfg.profile.clone());

        let hub = if connect_ipc && cfg.hub_port > 0 && !cfg.account_id.is_empty() && cfg.relay_port == 0 {
            Some(ClientHubBridge::connect(
                cfg.hub_port,
                cfg.account_id.clone(),
                cfg.username.clone(),
            ))
        } else {
            None
        };

        RX_TAP_QUEUE.with(|q| q.borrow_mut().clear());
        DISCONNECT_TAP_QUEUE.with(|q| q.borrow_mut().clear());
        reset_hud_overlay();

        set_packet_tap(Some(Box::new(|is_main, cmd, data| {
            RX_TAP_QUEUE.with(|q| {
                let mut dq = q.borrow_mut();
                if dq.len() >= MAX_TAP_QUEUE {
                    dq.pop_front();
                }
                dq.push_back((is_main, cmd, data.to_vec()));
            });
        })));

        set_disconnect_tap(Some(Box::new(|is_main| {
            DISCONNECT_TAP_QUEUE.with(|q| {
                let mut dq = q.borrow_mut();
                if dq.len() >= 32 {
                    dq.pop_front();
                }
                dq.push_back(is_main);
            });
        })));

        set_hud_painter(Some(Box::new(paint_upsm_hud_overlay)));
        BOT_OWNS_PHYSICS.with(|f| *f.borrow_mut() = false);
        // Chặn androidPack (126) và chặn mọi gói di chuyển/nhảy cổng/đánh tự phát từ nro-game khi auto đang bật
        // (bot gửi qua send_raw_packet không đi qua filter; F5 khu=29/21, hành trang=-43, chat=44, loadMap=-39 vẫn mở).
        set_service_tx_filter(Some(Box::new(|cmd| {
            if cmd == 126 {
                return false;
            }
            if matches!(cmd, -7 | -45 | -23 | -33 | 54 | -60) && BOT_OWNS_PHYSICS.with(|f| *f.borrow()) {
                return false;
            }
            true
        })));

        let mask_credentials = cfg.privacy_mode;
        let no_attack_anim = cfg.profile.fast_attack_no_anim;
        Self {
            cfg,
            world,
            graph: Arc::new(MapGraph::nro_default()),
            st: SessionState::default(),
            fsm,
            hub,
            show_hud: true,
            mask_credentials,
            black_screen: false,
            no_attack_anim,
            measured_fps: 20,
            quit_requested: false,
            grid_override: None,
            eco_label,
            connect_io: connect_ipc,
            started_at: Instant::now(),
            last_bot_tick_at: Instant::now(),
            last_tele_at: Instant::now(),
            last_map_id: u16::MAX,
            last_zone_id: i8::MIN,
            last_zones_updated_ms: 0,
            login_sent: false,
            login_sent_at: None,
            handshake_ready_at: None,
            next_connect_at: None,
            kyc_sent_at: None,
            create_sent_at: None,
            create_attempts: 0,
            choose_sent: false,
            manual_zone_ui_until: None,
            ever_connected_relay: false,
            last_relay_hits: 0,
            relay_metrics: None,
            next_sec_reconnect_at: None,
        }
    }

    pub fn send_relay_cmd(&self, payload: Vec<u8>) {
        if self.cfg.relay_port > 0 {
            send_raw_packet(true, nro_swarm::relay::RELAY_SYNC_CMD, payload);
        }
    }

    /// Chỉ dùng khi người chơi chủ động bấm F5 mở bảng khu — không bao giờ tạm dừng auto.
    pub fn notify_manual_zone_ui(&mut self) {
        if self.st.in_world() {
            self.manual_zone_ui_until = Some(Instant::now() + Duration::from_secs(10));
        }
    }

    pub fn is_manual_zone_ui_active(&self) -> bool {
        self.manual_zone_ui_until.map(|t| Instant::now() < t).unwrap_or(false)
    }

    pub fn now_ms(&self) -> i64 {
        self.started_at.elapsed().as_millis() as i64
    }

    fn current_eco_str(&self) -> &str {
        if self.black_screen {
            "blackout"
        } else if !self.eco_label.is_empty() {
            &self.eco_label
        } else {
            "maponly"
        }
    }

    fn reset_session_state(&mut self) {
        self.st = SessionState::default();
        self.fsm.nav.cancel();
        LoginScr::set_timeLogin(0);
        self.last_map_id = u16::MAX;
        self.last_zone_id = i8::MIN;
        self.last_zones_updated_ms = 0;
        self.login_sent = false;
        self.login_sent_at = None;
        self.handshake_ready_at = None;
        self.kyc_sent_at = None;
        self.create_sent_at = None;
        self.choose_sent = false;
    }

    fn close_main_session(&mut self) {
        Session_ME::close(&Session_ME::gI());
        Session_ME2::close(&Session_ME2::gI());
        self.reset_session_state();
    }

    fn rotate_sticky_proxy(&mut self) {
        if self.cfg.base_proxy.is_sticky_template() {
            let p = self.cfg.base_proxy.with_session_id(&random_session_id());
            let spec = format_proxy_spec(&p);
            if !spec.is_empty() {
                set_global_proxy(&spec);
            }
        }
    }

    pub fn tick(&mut self, connected: bool) -> (Vec<WindowCommand>, bool) {
        let now_ms = self.now_ms();
        let is_relay = self.cfg.relay_port > 0;
        if is_relay && connected {
            self.ever_connected_relay = true;
        }
        let mut main_disconnected = false;
        let mut win_cmds = Vec::new();

        // 1. Drain tapped RX packets -> update SessionState mirror 1-to-1 (plus RELAY_SYNC_CMD in [Soi])
        let mut drained = 0usize;
        while drained < 256 {
            let Some((_is_main, cmd, data)) = RX_TAP_QUEUE.with(|q| q.borrow_mut().pop_front()) else {
                break;
            };
            drained += 1;
            if cmd == nro_swarm::relay::RELAY_SYNC_CMD {
                if let Some(frame) = nro_swarm::relay::decode_relay_sync_frame(&data) {
                    apply_relay_sync_to_bridge(
                        &frame,
                        &mut self.st,
                        &mut self.fsm,
                        &mut self.mask_credentials,
                        &mut self.black_screen,
                        self.grid_override,
                        &mut self.no_attack_anim,
                        &mut self.last_relay_hits,
                        &mut self.relay_metrics,
                    );
                }
                continue;
            }
            let pkt = Packet { cmd, data };
            let _ = rx::handle_packet(&pkt, &mut self.st, &self.world, now_ms);
        }

        // 2. Drain disconnects
        while let Some(is_main) = DISCONNECT_TAP_QUEUE.with(|q| q.borrow_mut().pop_front()) {
            if is_main {
                main_disconnected = true;
                if is_relay {
                    if self.ever_connected_relay || self.started_at.elapsed() >= Duration::from_secs(6) {
                        self.quit_requested = true;
                    }
                    self.reset_session_state();
                    continue;
                }
                self.rotate_sticky_proxy();
                let dlgs = std::mem::take(&mut self.st.pending_dialog_queue);
                let infos = std::mem::take(&mut self.st.pending_info_queue);
                self.reset_session_state();
                self.st.pending_dialog_queue = dlgs;
                self.st.pending_info_queue = infos;
            } else if !is_relay {
                self.next_sec_reconnect_at = Some(Instant::now() + Duration::from_secs(4));
            }
        }

        // Auto-reconnect secondary asset socket (`Session_ME2`) if server supports it and it dropped mid-session.
        if !is_relay
            && connected
            && self.st.in_world()
            && GameConfig::get_ConnectSecondary()
            && !GameConfig::get_SecondaryServerIp().as_str().is_empty()
            && GameConfig::get_SecondaryServerPort() > 0
            && !Session_ME2::isConnected(&Session_ME2::gI())
            && !Session_ME2::get_connecting()
        {
            let ready = self
                .next_sec_reconnect_at
                .map(|t| Instant::now() >= t)
                .unwrap_or(true);
            if ready {
                self.next_sec_reconnect_at = Some(Instant::now() + Duration::from_secs(8));
                GameCanvas::connect2();
            }
        }

        // 3. Drain Hub IPC commands (SSOT apply_server_cmd + client-only visual/resize/relog cmds)
        let incoming_cmds: Vec<HubCommand> = if let Some(ref hub) = self.hub {
            let mut v = Vec::new();
            while let Ok(cmd) = hub.in_rx.try_recv() {
                v.push(cmd);
            }
            v
        } else {
            Vec::new()
        };
        if !incoming_cmds.is_empty() {
            let mut cmd_pkts = Vec::new();
            for cmd in incoming_cmds {
                match cmd {
                    HubCommand::ToggleBlackScreen => {
                        self.black_screen = !self.black_screen;
                        apply_upsm_visuals(
                            &self.fsm.profile,
                            self.black_screen,
                            self.grid_override,
                            self.no_attack_anim,
                        );
                        continue;
                    }
                    HubCommand::EcoMode { mode, fps } => {
                        let m = if mode.is_empty() { "maponly".to_string() } else { mode };
                        self.eco_label = m.clone();
                        self.fsm.profile.eco_mode = m.clone();
                        if let Some(f) = fps {
                            self.fsm.profile.fps_limit = f.clamp(8, 60);
                        }
                        self.black_screen = m == "blackout";
                        self.grid_override = Some(matches!(m.as_str(), "maponly" | "grid" | "lite"));
                        apply_upsm_visuals(
                            &self.fsm.profile,
                            self.black_screen,
                            self.grid_override,
                            self.no_attack_anim,
                        );
                        continue;
                    }
                    HubCommand::Resize { width, height } => {
                        win_cmds.push(WindowCommand::Resize(width, height));
                        continue;
                    }
                    HubCommand::SetPrivacy(on) => {
                        self.mask_credentials = on;
                        set_mask_credentials(on);
                        continue;
                    }
                    HubCommand::Relog => {
                        self.next_connect_at = Some(Instant::now() + Duration::from_millis(400));
                        self.rotate_sticky_proxy();
                        self.close_main_session();
                        main_disconnected = true;
                        continue;
                    }
                    other => {
                        let is_cfg = matches!(&other, HubCommand::ConfigSync(_));
                        let prev_cfg_black = self.fsm.profile.black_screen
                            || self.fsm.profile.eco_mode.eq_ignore_ascii_case("blackout");
                        if apply_server_cmd(other, &mut self.fsm, &mut self.st, now_ms, &mut cmd_pkts, None) {
                            self.quit_requested = true;
                        }
                        if is_cfg {
                            let next_cfg_black = self.fsm.profile.black_screen
                                || self.fsm.profile.eco_mode.eq_ignore_ascii_case("blackout");
                            if next_cfg_black != prev_cfg_black {
                                self.black_screen = next_cfg_black;
                            }
                            self.eco_label = self.fsm.profile.eco_mode.clone();
                            self.no_attack_anim = self.fsm.profile.fast_attack_no_anim
                                || self.fsm.is_using_tdlt(&self.st, now_ms);
                            apply_upsm_visuals(
                                &self.fsm.profile,
                                self.black_screen,
                                self.grid_override,
                                self.no_attack_anim,
                            );
                        }
                    }
                }
            }
            for p in cmd_pkts {
                sync_game_visual_for_tx(p.cmd, &p.data, self.no_attack_anim);
                send_raw_packet(true, p.cmd, p.data);
            }
        }

        // 4. Pre-world login/KYC/CreateChar/ChooseChar vs InWorld (`[Soi]` Relay or Direct BotFsm)
        if self.st.phase != ScreenPhase::InWorld {
            BOT_OWNS_PHYSICS.with(|f| *f.borrow_mut() = false);
            self.drive_preworld(connected);
        } else if is_relay {
            GameScr::set_isAutoPlay(false);
            let manual_now = self.fsm.paused;
            BOT_OWNS_PHYSICS.with(|f| *f.borrow_mut() = !manual_now);
            let me = Char::myCharz();
            if !me.is_null() {
                if self.fsm.profile.char_speed > 0 {
                    let spd = self.fsm.profile.char_speed.clamp(4, 15);
                    if me.r().cspeed.get() != spd { me.r().cspeed.set(spd); }
                }
                if !manual_now {
                    me.r().currentMovePoint.set(cs_rt::CsRef::null());
                    if (me.r().cx.get() - self.st.cx as i32).abs() > 2
                        || (me.r().cy.get() - self.st.cy as i32).abs() > 2
                    {
                        me.r().cx.set(self.st.cx as i32);
                        me.r().cy.set(self.st.cy as i32);
                        me.r().cxSend.set(self.st.cx as i32);
                        me.r().cySend.set(self.st.cy as i32);
                        me.r().cvx.set(0);
                        me.r().cvy.set(0);
                    }
                } else {
                    self.st.cx = me.r().cx.get().clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                    self.st.cy = me.r().cy.get().clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                    self.st.cx_send = self.st.cx;
                    self.st.cy_send = self.st.cy;
                }
            }
            if !manual_now {
                dismiss_obstructing_popups(false, "TrainCombat", false, self.is_manual_zone_ui_active());
            }
        } else {
            // Tắt auto gốc của client để không đánh nhau với BotFsm
            GameScr::set_isAutoPlay(false);

            // Đồng bộ tốc độ chạy nhân vật (CharSpeed) chuẩn 1-1 với C# UpSmProEngine
            let me = Char::myCharz();
            if !me.is_null() && self.fsm.profile.char_speed > 0 {
                let target_spd = self.fsm.profile.char_speed.clamp(4, 15);
                if me.r().cspeed.get() != target_spd {
                    me.r().cspeed.set(target_spd);
                }
            }

            // Bắt sự kiện chuyển map / chuyển khu
            if self.st.in_world()
                && (self.st.map_id != self.last_map_id || self.st.zone_id != self.last_zone_id)
            {
                self.last_map_id = self.st.map_id;
                self.last_zone_id = self.st.zone_id;
                self.fsm.on_map_loaded(self.st.map_id, self.st.zone_id, now_ms);
            }

            // Đóng ngay bảng chọn khu nếu bot vừa quét khu ngầm (tránh bảng khu đè kín màn hình)
            if self.st.zones_updated_ms != self.last_zones_updated_ms {
                self.last_zones_updated_ms = self.st.zones_updated_ms;
                if self.fsm.has_pending_silent_zone_scan() && !self.is_manual_zone_ui_active() {
                    hide_zone_panel_now();
                }
            }

            // Xử lý thông báo hệ thống / dialog in-world cho bảo trì, hết ngọc, cooldown đổi khu, không vứt được
            while let Some(sys_msg) = self.st.pending_maint_queue.pop() {
                self.fsm.report_maintenance_if_detected(&sys_msg, now_ms);
            }
            while let Some(info_msg) = self.st.pending_info_queue.pop() {
                self.fsm.report_maintenance_if_detected(&info_msg, now_ms);
                self.fsm.on_server_text(&info_msg, &self.st, now_ms);
            }
            while let Some(dlg) = self.st.pending_dialog_queue.pop() {
                self.fsm.report_maintenance_if_detected(&dlg, now_ms);
                self.fsm.on_server_text(&dlg, &self.st, now_ms);
            }

            // Khóa chặt quyền vật lý 100% thời gian auto bật (kể cả WaitMob/Cooldown), chỉ nhả khi bấm F3 / Pause!
            let manual_now = self.fsm.paused;
            let bot_owns = !manual_now;
            BOT_OWNS_PHYSICS.with(|f| *f.borrow_mut() = bot_owns);
            if bot_owns && !me.is_null() {
                me.r().currentMovePoint.set(cs_rt::CsRef::null());
                if (me.r().cx.get() - self.st.cx as i32).abs() > 2
                    || (me.r().cy.get() - self.st.cy as i32).abs() > 2
                {
                    me.r().cx.set(self.st.cx as i32);
                    me.r().cy.set(self.st.cy as i32);
                    me.r().cxSend.set(self.st.cx as i32);
                    me.r().cySend.set(self.st.cy as i32);
                    me.r().cvx.set(0);
                    me.r().cvy.set(0);
                }
            }

            let want_no_anim = self.fsm.profile.fast_attack_no_anim
                || self.fsm.is_using_tdlt(&self.st, now_ms);
            if want_no_anim != self.no_attack_anim {
                self.no_attack_anim = want_no_anim;
                apply_upsm_visuals(
                    &self.fsm.profile,
                    self.black_screen,
                    self.grid_override,
                    self.no_attack_anim,
                );
            }

            if !manual_now {
                dismiss_obstructing_popups(
                    self.fsm.is_active_shop_or_nav(),
                    &self.fsm.fsm_state,
                    self.fsm.has_pending_silent_zone_scan(),
                    self.is_manual_zone_ui_active(),
                );
            } else if !me.is_null() {
                self.st.cx = me.r().cx.get().clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                self.st.cy = me.r().cy.get().clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                self.st.cx_send = self.st.cx;
                self.st.cy_send = self.st.cy;
            }

            if self.last_bot_tick_at.elapsed() >= Duration::from_millis(16) {
                self.last_bot_tick_at = Instant::now();
                let mut pkts = Vec::new();
                self.fsm.tick(&mut self.st, &self.world, &self.graph, now_ms, &mut pkts);
                for p in pkts {
                    sync_game_visual_for_tx(p.cmd, &p.data, self.no_attack_anim);
                    send_raw_packet(true, p.cmd, p.data);
                }
                if let Some(ref hub) = self.hub {
                    for ev in self.fsm.outbound.drain(..) {
                        hub.send_outbound(&ev);
                    }
                } else {
                    self.fsm.outbound.clear();
                }
                if self.fsm.target_reached && self.fsm.profile.stop_on_target {
                    self.quit_requested = true;
                }
            }
        }

        if self.last_tele_at.elapsed() >= Duration::from_millis(650) {
            self.last_tele_at = Instant::now();
            if let Some(ref hub) = self.hub {
                let eco = self.current_eco_str().to_string();
                hub.send_telemetry(&self.st, &self.fsm, &self.world, now_ms, self.black_screen, &eco);
            }
        }

        // 5. Update in-world Up SM & Vàng Pro HUD overlay
        render_upsm_hud_snapshot(
            self.show_hud,
            self.mask_credentials,
            self.measured_fps,
            is_relay,
            self.fsm.paused,
            &self.fsm,
            &self.st,
            self.relay_metrics,
            now_ms,
        );

        if self.quit_requested {
            win_cmds.push(WindowCommand::Quit);
        }
        (win_cmds, main_disconnected)
    }

    pub fn shutdown(&mut self) {
        if let Some(ref h) = self.hub {
            h.stop();
        }
        set_packet_tap(None);
        set_disconnect_tap(None);
        set_hud_painter(None);
        set_service_tx_filter(None);
        set_mask_credentials(false);
        reset_hud_overlay();
    }
}

#[path = "preworld.rs"]
mod preworld;
