use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::oneshot;
use tokio::time::sleep;

use crate::bot::fsm::BotFsm;
use crate::bot::profile::TrainProfile;
use crate::ipc::HubBridge;
use crate::proto::{rx, tx};
use crate::relay::{drive_session_relay, on_server_rx, LiveRelayServer, SessionRelayCache};
use crate::session_conn::{
    adaptive_telemetry_interval, apply_server_cmd, connect_backoff_duration, wait_world_warmup,
    ActiveSessionGuard, LiveConn, SessionConfig, SessionOutcome, ViewerControl,
};
use crate::state::{ScreenPhase, SessionState};
use crate::text::fold_vi;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;

pub async fn run_farm_session(
    cfg: &SessionConfig,
    world: Arc<SharedWorld>,
    graph: Arc<MapGraph>,
    initial_profile: TrainProfile,
    mut stop_rx: Option<oneshot::Receiver<()>>,
) -> SessionOutcome {
    let (_guard, active_idx) = ActiveSessionGuard::acquire();
    if active_idx > 1 && !wait_world_warmup(&world, &mut stop_rx).await {
        return SessionOutcome::StoppedByControl;
    }

    let mut hub = if cfg.hub_port > 0 {
        Some(HubBridge::connect(cfg.hub_port, cfg.account_id.clone(), cfg.cred.username.clone()))
    } else {
        None
    };

    let mut fsm = BotFsm::new(initial_profile);
    let mut viewer = ViewerControl {
        want_relay: false,
        privacy_mode: cfg.privacy_mode,
        force_relog: false,
    };
    let mut live_relay: Option<LiveRelayServer> = None;
    let started = Instant::now();
    let mut streak = 0u32;

    loop {
        if let Some(rx_s) = stop_rx.as_mut() {
            if rx_s.try_recv().is_ok() {
                return SessionOutcome::StoppedByControl;
            }
        }
        if cfg.farm_max_secs > 0 && started.elapsed().as_secs() >= cfg.farm_max_secs {
            return SessionOutcome::StoppedByControl;
        }

        let proxy = if cfg.base_proxy.is_sticky_template() {
            cfg.base_proxy.with_session_id(&crate::proxy::random_session_id())
        } else {
            cfg.base_proxy.clone()
        };
        let mut st = SessionState::default();
        if streak == 0 {
            fsm.fsm_state = "Connecting".into();
            fsm.status_text = "Đang kết nối máy chủ...".into();
            if let Some(h) = hub.as_ref() {
                h.send_telemetry(&st, &fsm, &world, started.elapsed().as_millis() as i64);
            }
        }
        let mut conn = match LiveConn::connect_and_handshake(&proxy, &cfg.server, &world.info_blob).await {
            Ok(c) => {
                streak = 0;
                c
            }
            Err(e) => {
                streak += 1;
                let backoff = connect_backoff_duration(streak);
                fsm.fsm_state = "Reconnect".into();
                fsm.status_text = format!("Lỗi kết nối ({}) — thử lại sau {}s", e.kind(), backoff.as_secs().max(1));
                if let Some(h) = hub.as_ref() {
                    h.send_telemetry(&st, &fsm, &world, started.elapsed().as_millis() as i64);
                }
                let wait_until = Instant::now() + backoff;
                while Instant::now() < wait_until {
                    if let Some(rx_s) = stop_rx.as_mut() {
                        if rx_s.try_recv().is_ok() {
                            return SessionOutcome::StoppedByControl;
                        }
                    }
                    sleep(Duration::from_millis(200)).await;
                }
                continue;
            }
        };

        let mut relay_cache = SessionRelayCache::default();
        st.phase = ScreenPhase::LoggingIn;
        if conn.send(&tx::login(&cfg.cred.username, &cfg.cred.password)).await.is_err() {
            conn.shutdown().await;
            streak += 1;
            let wait_until = Instant::now() + connect_backoff_duration(streak);
            while Instant::now() < wait_until {
                if let Some(rx_s) = stop_rx.as_mut() {
                    if rx_s.try_recv().is_ok() {
                        return SessionOutcome::StoppedByControl;
                    }
                }
                sleep(Duration::from_millis(200)).await;
            }
            continue;
        }

        let mut login_started = Instant::now();
        let mut loading_map_since: Option<Instant> = None;
        let mut last_tick = Instant::now();
        let mut last_tele = Instant::now();
        let mut last_map = u16::MAX;
        let mut last_zone = i8::MIN;
        let mut fatal_err: Option<String> = None;
        let mut retry_wait_secs: Option<u64> = None;

        loop {
            if let Some(rx_s) = stop_rx.as_mut() {
                if rx_s.try_recv().is_ok() {
                    drop(live_relay.take());
                    conn.shutdown().await;
                    return SessionOutcome::StoppedByControl;
                }
            }
            if cfg.farm_max_secs > 0 && started.elapsed().as_secs() >= cfg.farm_max_secs {
                drop(live_relay.take());
                conn.shutdown().await;
                return SessionOutcome::StoppedByControl;
            }

            let now_ms = started.elapsed().as_millis() as i64;

            // TeaMobi `cmd=122` login cooldown: keep TCP socket OPEN and resend `tx::login` once due
            if !st.has_entered_world() && st.login_retry_after_ms > 0 {
                if now_ms >= st.login_retry_after_ms {
                    st.login_retry_after_ms = 0;
                    login_started = Instant::now();
                    if conn.send(&tx::login(&cfg.cred.username, &cfg.cred.password)).await.is_err() {
                        break;
                    }
                } else {
                    let rem = ((st.login_retry_after_ms - now_ms + 999) / 1000).max(1);
                    fsm.fsm_state = "Cooldown".into();
                    fsm.status_text = format!("Chờ cooldown đăng nhập ({}s)...", rem);
                }
            }

            // Watchdog chống treo Connecting lúc đăng nhập (chỉ áp dụng khi CHƯA vào game;
            // khi đang chờ `cmd=122` mở rộng lên 65s; khi đang tải template map đo riêng 15s).
            if !st.has_entered_world() {
                loading_map_since = None;
                let preworld_limit = if st.login_retry_after_ms > 0 { 65 } else { 20 };
                if login_started.elapsed() >= Duration::from_secs(preworld_limit) {
                    fsm.fsm_state = "Reconnect".into();
                    fsm.status_text = "Quá thời gian vào game — kết nối lại".into();
                    if let Some(h) = hub.as_ref() {
                        h.send_telemetry(&st, &fsm, &world, now_ms);
                    }
                    break;
                }
            } else if st.is_loading_map {
                let since = *loading_map_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_secs(15) {
                    fsm.fsm_state = "Reconnect".into();
                    fsm.status_text = "Kẹt tải bản đồ quá 15s — kết nối lại".into();
                    if let Some(h) = hub.as_ref() {
                        h.send_telemetry(&st, &fsm, &world, now_ms);
                    }
                    break;
                }
            } else {
                loading_map_since = None;
            }

            // Drive zero-disconnect Live Relay (`[Soi]`) if active or requested
            if live_relay.is_some() || viewer.want_relay {
                if !drive_session_relay(
                    &mut live_relay,
                    &mut viewer,
                    &mut conn,
                    hub.as_ref(),
                    &world,
                    &relay_cache,
                    &mut st,
                    &mut fsm,
                    now_ms,
                )
                .await
                {
                    break;
                }
            }

            // Khi có `[Soi]` đang gắn: 2–3ms để đồng bộ đồ họa/sprite tức thì; chạy ẩn: 6ms trong map / 35ms lúc đăng nhập
            let in_world = st.in_world();
            let recv_ms = if let Some(ref r) = live_relay {
                if r.is_live() { 3 } else { 2 }
            } else if in_world {
                6
            } else {
                35
            };
            match conn.recv_timeout(Duration::from_millis(recv_ms)).await {
                Ok(Some(pkt)) => {
                    let replies = rx::handle_packet(&pkt, &mut st, &world, now_ms);
                    on_server_rx(&pkt, &world, &mut relay_cache, &mut live_relay, st.char_id);
                    if !replies.is_empty() && conn.send_all(&replies).await.is_err() {
                        break;
                    }
                    if live_relay.is_some() {
                        let mut burst_err = false;
                        for _ in 0..48 {
                            match conn.recv_timeout(Duration::from_millis(1)).await {
                                Ok(Some(p2)) => {
                                    let r2 = rx::handle_packet(&p2, &mut st, &world, now_ms);
                                    on_server_rx(&p2, &world, &mut relay_cache, &mut live_relay, st.char_id);
                                    if !r2.is_empty() && conn.send_all(&r2).await.is_err() {
                                        burst_err = true;
                                        break;
                                    }
                                }
                                Ok(None) => break,
                                Err(_) => {
                                    burst_err = true;
                                    break;
                                }
                            }
                        }
                        if burst_err {
                            break;
                        }
                    }
                    if st.phase == ScreenPhase::ChooseChar && !st.choose_chars.is_empty() {
                        let pid = st.choose_chars[0].0;
                        let _ = conn.send(&tx::finish_update_char(pid)).await;
                        st.phase = ScreenPhase::SyncingStatic;
                    }
                    if st.phase == ScreenPhase::RegisterKyc {
                        let _ = conn.send(&tx::kyc_char_info()).await;
                        st.phase = ScreenPhase::SyncingStatic;
                    }
                    while let Some(sys_msg) = st.pending_maint_queue.pop() {
                        fsm.report_maintenance_if_detected(&sys_msg, now_ms);
                    }
                    while let Some(info_msg) = st.pending_info_queue.pop() {
                        fsm.on_server_text(&info_msg, &st, now_ms);
                    }
                    if let Some(dlg) = st.pending_dialog_queue.pop() {
                        fsm.on_server_text(&dlg, &st, now_ms);
                        let f = fold_vi(&dlg);
                        if f.contains("saitaikhoan") || f.contains("saimatkhau") || f.contains("bikhoa") {
                            fatal_err = Some(dlg);
                            break;
                        }
                        if !st.has_entered_world()
                            && (f.contains("vuilongdoi")
                                || f.contains("vuilongcho")
                                || f.contains("dangdangnhap")
                                || f.contains("thulai")
                                || f.contains("baotri")
                                || f.contains("quatai")
                                || f.contains("khongthe"))
                        {
                            let secs = crate::text::extract_first_number(&dlg)
                                .map(|n| n.clamp(2, 60) as u64)
                                .unwrap_or(6);
                            let short: String = dlg.chars().take(80).collect();
                            fsm.fsm_state = "Cooldown".into();
                            fsm.status_text = format!("Chờ server {}s · {}", secs, short);
                            if let Some(h) = hub.as_ref() {
                                h.flush_outbound(&mut fsm);
                                h.send_telemetry(&st, &fsm, &world, now_ms);
                            }
                            retry_wait_secs = Some(secs + 1);
                            break;
                        }
                    }
                    if st.in_world() && (st.map_id != last_map || st.zone_id != last_zone) {
                        last_map = st.map_id;
                        last_zone = st.zone_id;
                        fsm.on_map_loaded(st.map_id, st.zone_id, now_ms);
                    }
                }
                Ok(None) => {}
                Err(_) => break,
            }

            let mut out_pkts = Vec::new();
            if let Some(h) = hub.as_mut() {
                while let Some(cmd) = h.try_recv() {
                    if apply_server_cmd(cmd, &mut fsm, &mut st, now_ms, &mut out_pkts, Some(&mut viewer)) {
                        drop(live_relay.take());
                        conn.shutdown().await;
                        return SessionOutcome::StoppedByControl;
                    }
                }
            }
            if viewer.force_relog {
                viewer.force_relog = false;
                retry_wait_secs = Some(1);
                break;
            }

            let tick_ms = if st.in_world() { 8 } else { 50 };
            if last_tick.elapsed() >= Duration::from_millis(tick_ms) {
                last_tick = Instant::now();
                fsm.tick(&mut st, &world, &graph, now_ms, &mut out_pkts);
            }

            if !out_pkts.is_empty() && conn.send_all(&out_pkts).await.is_err() {
                break;
            }

            if let Some(h) = hub.as_ref() {
                h.flush_outbound(&mut fsm);
                if last_tele.elapsed() >= adaptive_telemetry_interval() {
                    last_tele = Instant::now();
                    h.send_telemetry(&st, &fsm, &world, now_ms);
                }
            }

            if fsm.target_reached && fsm.profile.stop_on_target {
                let msg = fsm.status_text.clone();
                drop(live_relay.take());
                conn.shutdown().await;
                return SessionOutcome::TargetReached(msg);
            }
        }

        drop(live_relay.take());
        conn.shutdown().await;
        if let Some(err) = fatal_err {
            return SessionOutcome::FatalAuth(err);
        }
        let wait_dur = if let Some(s) = retry_wait_secs {
            streak = 0;
            Duration::from_secs(s)
        } else {
            streak += 1;
            connect_backoff_duration(streak)
        };
        let wait_until = Instant::now() + wait_dur;
        while Instant::now() < wait_until {
            if let Some(rx_s) = stop_rx.as_mut() {
                if rx_s.try_recv().is_ok() {
                    return SessionOutcome::StoppedByControl;
                }
            }
            sleep(Duration::from_millis(250)).await;
        }
    }
}
