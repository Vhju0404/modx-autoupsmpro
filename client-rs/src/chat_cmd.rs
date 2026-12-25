//! In-game chat command parser & executor for `nro-client.exe` (both Visible & Live `[Soi]` modes).
//! Ported 1-to-1 from C# `UpSmProPlugin.OnChatCommand` + Rust `auto-up-de` (`chat_cmd.rs`).
//! Intercepts `VK_RETURN` while `ChatTextField` is open so commands never leak to public map chat.

use cs_rt::CsStr;
use nro_game::gen::{ChatTextField, GameScr, InfoMe, TField};
use nro_game::platform::send_raw_packet;
use nro_swarm::proto::tx;

use crate::upsm_bridge::UpsmBridge;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InGameCommand {
    Zone(i8),
    GoMap(u16),
    StopGo,
    Goback,
    ResetStats,
    CyclePace,
    ToggleTdlt,
    Coords,
    Help,
}

/// Pure parser for Auto Up SM & Vàng Pro in-game chat commands:
/// `/k <khu>`, `k<khu>`, `/go <map>`, `xmap<map>`, `/stopgo`, `/goback`,
/// `/resetstats`, `/pace`, `/tdlt`, `/td`, `/help`.
pub fn parse_chat_command(raw: &str) -> Option<InGameCommand> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let low = trimmed.to_ascii_lowercase();
    match low.as_str() {
        "/help" => return Some(InGameCommand::Help),
        "/td" => return Some(InGameCommand::Coords),
        "/stopgo" | "/stop" => return Some(InGameCommand::StopGo),
        "/goback" | "/gb" => return Some(InGameCommand::Goback),
        "/resetstats" | "/rs" => return Some(InGameCommand::ResetStats),
        "/pace" => return Some(InGameCommand::CyclePace),
        "/tdlt" => return Some(InGameCommand::ToggleTdlt),
        _ => {}
    }
    if let Some(rest) = low.strip_prefix("/k").or_else(|| low.strip_prefix('k')) {
        let num_str = rest.trim();
        if !num_str.is_empty() && num_str.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(z) = num_str.parse::<i32>() {
                if (0..=127).contains(&z) {
                    return Some(InGameCommand::Zone(z as i8));
                }
            }
        }
    }
    if let Some(rest) = low.strip_prefix("/go").or_else(|| low.strip_prefix("xmap")) {
        let num_str = rest.trim();
        if !num_str.is_empty() && num_str.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(m) = num_str.parse::<u16>() {
                if m <= 250 {
                    return Some(InGameCommand::GoMap(m));
                }
            }
        }
    }
    None
}

fn push_game_notice(msg: &str) {
    let info1 = GameScr::get_info1();
    if !info1.is_null() {
        InfoMe::addInfo(&info1, CsStr::from(msg), 0);
    }
}

/// Returns `true` if `ChatTextField` held a valid command and it was consumed cleanly.
pub fn try_intercept_open_chat(bridge: &mut UpsmBridge) -> bool {
    let ctf = ChatTextField::gI();
    if ctf.is_null() || !ctf.r().isShow.get() {
        return false;
    }
    let tf = ctf.r().tfChat.get();
    if tf.is_null() {
        return false;
    }
    let raw = TField::getText(&tf);
    let Some(cmd) = parse_chat_command(raw.as_str()) else {
        return false;
    };
    ChatTextField::close(&ctf);
    execute_command(bridge, cmd);
    true
}

fn execute_command(bridge: &mut UpsmBridge, cmd: InGameCommand) {
    let is_relay = bridge.cfg.relay_port > 0;
    let now_ms = bridge.now_ms();
    match cmd {
        InGameCommand::Zone(z) => {
            if is_relay {
                bridge.send_relay_cmd(vec![4, z as u8]);
            } else {
                let mut pkts = Vec::new();
                bridge.fsm.request_switch_zone(Some(z), &[], &bridge.st, now_ms, &mut pkts);
                if pkts.is_empty() {
                    pkts.push(tx::request_change_zone(z));
                }
                for p in pkts {
                    send_raw_packet(true, p.cmd, p.data);
                }
            }
            push_game_notice(&format!("Đổi sang khu {}", z));
        }
        InGameCommand::GoMap(m) => {
            if is_relay {
                let b = m.to_be_bytes();
                bridge.send_relay_cmd(vec![5, b[0], b[1]]);
            } else {
                bridge.fsm.profile.farm_map_id = m;
                bridge.fsm.nav.goto(m, bridge.st.map_id);
            }
            push_game_notice(&format!("Xmap tới Map {}", m));
        }
        InGameCommand::StopGo => {
            if is_relay {
                bridge.send_relay_cmd(vec![6]);
            } else {
                bridge.fsm.nav.cancel();
            }
            push_game_notice("Đã hủy Xmap");
        }
        InGameCommand::Goback => {
            if is_relay {
                bridge.send_relay_cmd(vec![3]);
            } else {
                bridge.fsm.capture_goback(&bridge.st);
            }
            push_game_notice(&format!(
                "Đã lưu Goback M{} K{} ({},{})",
                bridge.st.map_id, bridge.st.zone_id, bridge.st.cx, bridge.st.cy
            ));
        }
        InGameCommand::ResetStats => {
            if is_relay {
                bridge.send_relay_cmd(vec![2]);
            } else {
                bridge.fsm.reset_stats(&mut bridge.st, now_ms);
            }
            push_game_notice("Đã reset đồng hồ đo Up SM/Vàng");
        }
        InGameCommand::CyclePace => {
            if is_relay {
                bridge.send_relay_cmd(vec![8]);
                push_game_notice("Đã chuyển nhịp đánh trên phiên ẩn");
            } else {
                bridge.fsm.profile.attack_pace_mode = match bridge.fsm.profile.attack_pace_mode.as_str() {
                    "auto" => "safe_pc".into(),
                    "safe_pc" => "turbo".into(),
                    _ => "auto".into(),
                };
                push_game_notice(&format!("Nhịp đánh: {}", bridge.fsm.profile.attack_pace_mode));
            }
        }
        InGameCommand::ToggleTdlt => {
            if is_relay {
                bridge.send_relay_cmd(vec![7]);
                push_game_notice("Đã đảo chế độ TĐLT / Chay trên phiên ẩn");
            } else {
                bridge.fsm.profile.train_mode = if bridge.fsm.profile.train_mode == "tdlt" {
                    "chay".into()
                } else {
                    "tdlt".into()
                };
                push_game_notice(&format!("Chế độ train: {}", bridge.fsm.profile.train_mode));
            }
        }
        InGameCommand::Coords => {
            push_game_notice(&format!(
                "Map {} K{} ({}, {})",
                bridge.st.map_id, bridge.st.zone_id, bridge.st.cx, bridge.st.cy
            ));
        }
        InGameCommand::Help => {
            push_game_notice("Lệnh: /k5 /go10 /stopgo /goback /resetstats /pace /tdlt /td | F2-F7");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_upsm_chat_commands() {
        assert_eq!(parse_chat_command("/k 5"), Some(InGameCommand::Zone(5)));
        assert_eq!(parse_chat_command("k12"), Some(InGameCommand::Zone(12)));
        assert_eq!(parse_chat_command("/go 10"), Some(InGameCommand::GoMap(10)));
        assert_eq!(parse_chat_command("xmap181"), Some(InGameCommand::GoMap(181)));
        assert_eq!(parse_chat_command("/stopgo"), Some(InGameCommand::StopGo));
        assert_eq!(parse_chat_command("/goback"), Some(InGameCommand::Goback));
        assert_eq!(parse_chat_command("/resetstats"), Some(InGameCommand::ResetStats));
        assert_eq!(parse_chat_command("/pace"), Some(InGameCommand::CyclePace));
        assert_eq!(parse_chat_command("/tdlt"), Some(InGameCommand::ToggleTdlt));
        assert_eq!(parse_chat_command("/td"), Some(InGameCommand::Coords));
        assert_eq!(parse_chat_command("/help"), Some(InGameCommand::Help));
        assert_eq!(parse_chat_command("hello ae"), None);
        assert_eq!(parse_chat_command("k999"), None);
    }
}
