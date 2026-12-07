use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::oneshot;
use tokio::time::sleep;

use crate::bot::fsm::BotFsm;
use crate::bot::profile::TrainProfile;
use crate::ipc::HubBridge;
use crate::proto::{rx, tx};
use crate::session_conn::{
    adaptive_telemetry_interval, apply_server_cmd, connect_backoff_duration, wait_world_warmup,
    ActiveSessionGuard, LiveConn, SessionConfig, SessionOutcome,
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

        let proxy = cfg.base_proxy.clone();
        let mut conn = match LiveConn::connect_and_handshake(&proxy, &cfg.server, &world.info_blob).await {
            Ok(c) => {
                streak = 0;
                c
            }
            Err(_) => {
                streak += 1;
                sleep(connect_backoff_duration(streak)).await;
                continue;
            }
        };

        let mut st = SessionState::default();
        st.phase = ScreenPhase::LoggingIn;
        if conn.send(&tx::login(&cfg.cred.username, &cfg.cred.password)).await.is_err() {
            conn.shutdown().await;
            streak += 1;
            sleep(connect_backoff_duration(streak)).await;
            continue;
        }

        let mut last_tick = Instant::now();
        let mut last_tele = Instant::now();
        let mut last_map = u16::MAX;
        let mut last_zone = i8::MIN;
        let mut fatal_err: Option<String> = None;

        loop {
            if let Some(rx_s) = stop_rx.as_mut() {
                if rx_s.try_recv().is_ok() {
                    conn.shutdown().await;
                    return SessionOutcome::StoppedByControl;
                }
            }
            if cfg.farm_max_secs > 0 && started.elapsed().as_secs() >= cfg.farm_max_secs {
                conn.shutdown().await;
                return SessionOutcome::StoppedByControl;
            }

            let now_ms = started.elapsed().as_millis() as i64;

            // Nhận gói mạng nhanh (~40ms timeout) để combat mượt không trễ
            match conn.recv_timeout(Duration::from_millis(40)).await {
                Ok(Some(pkt)) => {
                    let replies = rx::handle_packet(&pkt, &mut st, &world, now_ms);
                    if !replies.is_empty() && conn.send_all(&replies).await.is_err() {
                        break;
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
                    if let Some(dlg) = st.pending_dialog_queue.pop() {
                        let f = fold_vi(&dlg);
                        if f.contains("saitaikhoan") || f.contains("saimatkhau") || f.contains("bikhoa") {
                            fatal_err = Some(dlg);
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
                    if apply_server_cmd(cmd, &mut fsm, &st, now_ms, &mut out_pkts) {
                        conn.shutdown().await;
                        return SessionOutcome::StoppedByControl;
                    }
                }
            }

            if last_tick.elapsed() >= Duration::from_millis(65) {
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
                conn.shutdown().await;
                return SessionOutcome::TargetReached(msg);
            }
        }

        conn.shutdown().await;
        if let Some(err) = fatal_err {
            return SessionOutcome::FatalAuth(err);
        }
        streak += 1;
        sleep(connect_backoff_duration(streak)).await;
    }
}
