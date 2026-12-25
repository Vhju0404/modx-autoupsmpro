//! Pre-world login / reconnect / KYC / CreateChar / ChooseChar & `[Soi]` instant relay handshake.

use std::time::{Duration, Instant};

use cs_rt::current_time_millis;
use nro_game::gen::{
    mResources, mScreen, Controller, GameCanvas, LoginScr, ServerListScreen, Service, SplashScr,
};
use nro_game::platform::{send_raw_packet, GameConfig, ModConfig, ModHost, Session_ME};
use nro_swarm::proto::tx;
use nro_swarm::state::ScreenPhase;
use nro_swarm::text::{
    classify_create_char_dialog, extract_first_number, fold_vi, generate_clean_char_name,
    CreateCharDialogAction, HAIR_IDS,
};

use super::UpsmBridge;
use crate::hud::sync_server_list_selection;

impl UpsmBridge {
    pub(super) fn drive_preworld(&mut self, connected: bool) {
        if self.cfg.lock_target_server {
            sync_server_list_selection(
                &self.cfg.target_server_name,
                &self.cfg.target_host,
                self.cfg.target_port,
            );
        }
        let notices: Vec<String> = self
            .st
            .pending_dialog_queue
            .drain(..)
            .chain(self.st.pending_info_queue.drain(..))
            .collect();
        for notice in notices {
            let f = fold_vi(&notice);
            if f.contains("tamkhoa") {
                let raw_n = extract_first_number(&f).unwrap_or(5);
                let wait_s = if f.contains("gio") || f.contains("tieng") {
                    (raw_n * 3600 + 30).clamp(60, 7200)
                } else if f.contains("phut") {
                    (raw_n * 60 + 15).clamp(30, 7200)
                } else {
                    (raw_n + 5).clamp(15, 600)
                } as u64;
                self.next_connect_at = Some(Instant::now() + Duration::from_secs(wait_s));
                self.fsm.fsm_state = "Cooldown".into();
                self.fsm.status_text = format!("Chờ hết tạm khóa {}s", wait_s);
                if let Some(ref h) = self.hub {
                    h.send_event_raw("error", &notice);
                }
                self.close_main_session();
                return;
            }
            if (f.contains("xincho") || f.contains("vuilongcho") || f.contains("vuilongdoi")) && f.contains("giay") {
                let wait_s = extract_first_number(&f).unwrap_or(15).clamp(5, 60) as u64;
                self.next_connect_at = Some(Instant::now() + Duration::from_secs(wait_s + 2));
                self.fsm.fsm_state = "Cooldown".into();
                self.fsm.status_text = format!("Server yêu cầu chờ {}s...", wait_s);
                self.close_main_session();
                return;
            }
            if f.contains("quatai") {
                self.next_connect_at = Some(Instant::now() + Duration::from_secs(8));
                self.fsm.fsm_state = "Reconnect".into();
                self.fsm.status_text = "Server quá tải — chờ 8s...".into();
                self.rotate_sticky_proxy();
                self.close_main_session();
                return;
            }
            match classify_create_char_dialog(&notice) {
                CreateCharDialogAction::FatalAuth => {
                    self.fsm.fsm_state = "FatalAuth".into();
                    self.fsm.status_text = notice.clone();
                    if let Some(ref h) = self.hub {
                        let eco = self.current_eco_str().to_string();
                        h.send_telemetry(&self.st, &self.fsm, &self.world, self.now_ms(), self.black_screen, &eco);
                        h.send_event_raw("error", &notice);
                    }
                    return;
                }
                CreateCharDialogAction::Maintenance => {
                    self.next_connect_at = Some(Instant::now() + Duration::from_secs(30));
                    self.fsm.fsm_state = "Maintenance".into();
                    self.fsm.status_text = notice.clone();
                    if let Some(ref h) = self.hub {
                        h.send_event_raw("server_maintenance", &notice);
                    }
                    self.close_main_session();
                    return;
                }
                CreateCharDialogAction::IpLimitReopen => {
                    self.rotate_sticky_proxy();
                    self.next_connect_at = Some(Instant::now() + Duration::from_secs(6));
                    self.close_main_session();
                    return;
                }
                CreateCharDialogAction::DataSyncReopen => {
                    self.next_connect_at = Some(Instant::now() + Duration::from_secs(16));
                    self.close_main_session();
                    return;
                }
                CreateCharDialogAction::RetryName => {
                    if self.st.phase == ScreenPhase::CreateChar {
                        self.create_sent_at = Some(Instant::now() - Duration::from_secs(33));
                    }
                }
                CreateCharDialogAction::Ignore => {}
            }
        }

        if connected
            && LoginScr::get_isUpdateAll()
            && !LoginScr::get_isUpdateData()
            && !LoginScr::get_isUpdateItem()
            && !LoginScr::get_isUpdateMap()
            && !LoginScr::get_isUpdateSkill()
        {
            LoginScr::set_isUpdateAll(false);
            Service::finishUpdate_a0(&Service::gI());
        }

        let is_relay = self.cfg.relay_port > 0;
        if is_relay && !connected && self.started_at.elapsed() >= Duration::from_secs(8) {
            self.quit_requested = true;
            return;
        }
        let has_auto = is_relay || (!self.cfg.username.is_empty() && !self.cfg.password.is_empty());
        if self.connect_io && has_auto && self.fsm.fsm_state != "FatalAuth" {
            ModConfig::set_OverrideLoginTimer(true);
            ServerListScreen::set_isAutoConect(false);
            ServerListScreen::set_isAutoLogin(false);
            GameCanvas::set_lastTimePress(current_time_millis());
            let cur = GameCanvas::get_currentScreen();
            let splash_min = if is_relay { 1 } else { 3 };
            if !cur.is_null()
                && SplashScr::is_instance(&cur)
                && SplashScr::get_splashScrStat() >= splash_min
            {
                SplashScr::set_splashScrStat(150);
            }
            if !cur.is_null() && !SplashScr::is_instance(&cur) {
                if !connected && !Session_ME::get_connecting() {
                    let ready = self.next_connect_at.map(|t| Instant::now() >= t).unwrap_or(true);
                    if ready {
                        self.next_connect_at = Some(Instant::now() + Duration::from_secs(4));
                        self.reset_session_state();
                        GameCanvas::endDlg();
                        ModHost::ApplyTargetServer();
                        sync_server_list_selection(
                            &self.cfg.target_server_name,
                            &self.cfg.target_host,
                            self.cfg.target_port,
                        );
                        Controller::set_isConnectOK(false);
                        ServerListScreen::set_loadScreen(true);
                        if GameConfig::get_Language() != (mResources::get_language() as i32) {
                            mResources::loadLanguague_a1(GameConfig::get_Language() as i8);
                        }
                        GameCanvas::connect();
                        self.fsm.fsm_state = "Connecting".into();
                        self.fsm.status_text = if is_relay {
                            "Đang kết nối phiên Soi...".into()
                        } else {
                            "Đang kết nối máy chủ...".into()
                        };
                    }
                } else if connected
                    && !self.login_sent
                    && Session_ME::get_HandshakeComplete()
                    && !Controller::get_isConnectOK()
                {
                    let hs_at = *self.handshake_ready_at.get_or_insert_with(Instant::now);
                    let info_ready = Controller::get_isGet_CLIENT_INFO() && self.st.client_info_ok;
                    let fallback = if is_relay { Duration::from_millis(120) } else { Duration::from_secs(5) };
                    if info_ready || hs_at.elapsed() >= fallback {
                        if GameCanvas::get_loginScr().is_null() {
                            GameCanvas::set_loginScr(LoginScr::new_0());
                        }
                        let ls = GameCanvas::get_loginScr();
                        if !ls.is_null() && ServerListScreen::is_instance(&cur) {
                            mScreen::switchToMe(&ls);
                        }
                        if !is_relay {
                            GameCanvas::startWaitDlg_a0();
                        }
                        self.login_sent = true;
                        self.login_sent_at = Some(Instant::now());
                        let pkt = if is_relay {
                            tx::login("__RELAY__", "")
                        } else {
                            tx::login(&self.cfg.username, &self.cfg.password)
                        };
                        send_raw_packet(true, pkt.cmd, pkt.data);
                        self.fsm.fsm_state = "Connecting".into();
                        self.fsm.status_text = if is_relay {
                            "Đang đồng bộ hình ảnh Live...".into()
                        } else {
                            "Đang đăng nhập vào game...".into()
                        };
                    }
                } else if self.login_sent
                    && self.st.phase != ScreenPhase::CreateChar
                    && self.st.phase != ScreenPhase::RegisterKyc
                    && self.st.phase != ScreenPhase::ChooseChar
                    && self.login_sent_at.map(|t| t.elapsed() >= Duration::from_secs(20)).unwrap_or(false)
                {
                    self.next_connect_at = Some(Instant::now() + Duration::from_secs(3));
                    self.close_main_session();
                }
            }
        }

        match self.st.phase {
            ScreenPhase::RegisterKyc => {
                if self.kyc_sent_at.is_none() {
                    let p = tx::kyc_char_info();
                    send_raw_packet(true, p.cmd, p.data);
                    self.kyc_sent_at = Some(Instant::now());
                } else if self.kyc_sent_at.unwrap().elapsed() >= Duration::from_secs(8) {
                    self.next_connect_at = Some(Instant::now() + Duration::from_secs(6));
                    self.close_main_session();
                }
            }
            ScreenPhase::CreateChar => {
                let due = self.create_sent_at.map(|t| t.elapsed() >= Duration::from_secs(35)).unwrap_or(true);
                if due {
                    self.create_attempts += 1;
                    let g = ((self.create_attempts as usize) % 3) as i8;
                    let hair = HAIR_IDS[g as usize][((self.create_attempts - 1) % 3) as usize];
                    let cname = generate_clean_char_name("mx", self.create_attempts);
                    let p = tx::create_char(&cname, g, hair);
                    send_raw_packet(true, p.cmd, p.data);
                    self.create_sent_at = Some(Instant::now());
                }
            }
            ScreenPhase::ChooseChar => {
                if !self.choose_sent {
                    if let Some((pid, _)) = self.st.choose_chars.first().cloned() {
                        let p = tx::finish_update_char(pid);
                        send_raw_packet(true, p.cmd, p.data);
                        self.choose_sent = true;
                    }
                }
            }
            _ => {}
        }
    }
}
