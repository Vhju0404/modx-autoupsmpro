use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::sleep;

use crate::bot::fsm::{BotFsm, OutboundEvent};
use crate::bot::profile::{TrainProfile, ITEM_GOLD_BAR};
use crate::bot::shop_bag::count_bag_item;
use crate::bot::stats::TrainStatsWire;
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

/// SHA-256 thuần tính chữ ký phiên `SHA256("modx_upsmpro_v250:" + account_id)[:8]` hex
/// khớp 100% với Go `store.ComputeSessionSig`.
pub fn compute_session_sig(account_id: &str) -> String {
    let msg = format!("modx_upsmpro_v250:{}", account_id);
    let digest = sha256(msg.as_bytes());
    let mut out = String::with_capacity(16);
    for b in &digest[..8] {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn sha256(input: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut buf = Vec::with_capacity(input.len() + 72);
    buf.extend_from_slice(input);
    buf.push(0x80);
    while (buf.len() % 64) != 56 {
        buf.push(0);
    }
    buf.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in buf.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, val) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&val.to_be_bytes());
    }
    out
}

#[derive(Debug, Clone)]
pub enum HubCommand {
    ConfigSync(TrainProfile),
    SwitchZone { zone_id: Option<i8>, avoid_zones: Vec<i8> },
    BossAlert { map_id: u16, zone_id: i8, ttl_sec: i64 },
    Pause,
    Resume,
    ResetStats,
    CaptureGoback,
    CaptchaAnswer(String),
    EcoMode { mode: String, fps: Option<i32> },
    ToggleBlackScreen,
    Resize { width: i32, height: i32 },
    SetPrivacy(bool),
    OpenRelay,
    Relog,
    Exit,
}

#[derive(Deserialize)]
struct RawServerCmd {
    cmd: String,
    #[serde(default)]
    data: serde_json::Value,
}

#[derive(Serialize)]
struct HelloMsg<'a> {
    #[serde(rename = "type")]
    msg_type: &'static str,
    account_id: &'a str,
    username: &'a str,
    pid: u32,
    sig: String,
}

#[derive(Serialize)]
struct Envelope<'a, T: Serialize> {
    #[serde(rename = "type")]
    msg_type: &'static str,
    account_id: &'a str,
    username: &'a str,
    payload: T,
}

#[derive(Serialize)]
struct SkillInfoWire {
    id: i8,
    name: String,
    slot: usize,
    point: i8,
    #[serde(rename = "type")]
    skill_type: i8,
    cooldown: i32,
}

#[derive(Serialize)]
struct TelemetryBody<'a> {
    char_id: i32,
    char_name: &'a str,
    gender: i8,
    map_id: i32,
    map_name: &'a str,
    zone_id: i8,
    cx: i16,
    cy: i16,
    hp: i64,
    hp_full: i64,
    mp: i64,
    mp_full: i64,
    stamina: i16,
    max_stamina: i16,
    power: i64,
    potential: i64,
    gold: i64,
    gold_bars: i32,
    gems: i32,
    luong: i32,
    luong_khoa: i32,
    bag_free: usize,
    bag_max: usize,
    tdlt_active: bool,
    fsm_state: &'a str,
    status_text: &'a str,
    paused: bool,
    black_screen: bool,
    eco_mode: &'a str,
    stats: TrainStatsWire,
    learned_skills: Vec<SkillInfoWire>,
}

#[derive(Serialize)]
struct EventBody<'a> {
    kind: &'a str,
    message: &'a str,
}

#[derive(Serialize)]
struct CaptchaBody<'a> {
    request_id: &'a str,
    image_b64: String,
}

pub fn build_hello_json(account_id: &str, username: &str) -> Option<String> {
    let hello = HelloMsg {
        msg_type: "hello",
        account_id,
        username,
        pid: std::process::id(),
        sig: compute_session_sig(account_id),
    };
    serde_json::to_string(&hello).ok()
}

pub fn build_event_json(account_id: &str, username: &str, kind: &str, message: &str) -> Option<String> {
    let env = Envelope {
        msg_type: "event",
        account_id,
        username,
        payload: EventBody { kind, message },
    };
    serde_json::to_string(&env).ok()
}

pub fn build_captcha_json(
    account_id: &str,
    username: &str,
    request_id: &str,
    png_bytes: &[u8],
) -> Option<String> {
    let env = Envelope {
        msg_type: "captcha",
        account_id,
        username,
        payload: CaptchaBody {
            request_id,
            image_b64: b64_encode(png_bytes),
        },
    };
    serde_json::to_string(&env).ok()
}

pub fn build_outbound_json(account_id: &str, username: &str, ev: &OutboundEvent) -> Option<String> {
    match ev {
        OutboundEvent::Event { kind, message } => build_event_json(account_id, username, kind, message),
        OutboundEvent::Captcha { request_id, png_bytes } => {
            build_captcha_json(account_id, username, request_id, png_bytes)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_telemetry_json(
    account_id: &str,
    username: &str,
    st: &SessionState,
    fsm: &BotFsm,
    world: &Arc<SharedWorld>,
    now_ms: i64,
    black_screen: bool,
    eco_mode: &str,
) -> Option<String> {
    let mut learned = Vec::new();
    if let Ok(meta) = world.meta.read() {
        for (idx, sid) in st.skill_ids.iter().enumerate() {
            if let Some(sk) = meta.skills.get(sid) {
                learned.push(SkillInfoWire {
                    id: sk.template_id,
                    name: sk.name.clone(),
                    slot: idx + 1,
                    point: 1,
                    skill_type: sk.skill_type,
                    cooldown: sk.cooldown_ms,
                });
            }
        }
    }
    let body = TelemetryBody {
        char_id: st.char_id,
        char_name: &st.char_name,
        gender: st.gender,
        map_id: if st.in_world() { st.map_id as i32 } else { -1 },
        map_name: &st.map_name,
        zone_id: if st.in_world() { st.zone_id } else { -1 },
        cx: st.cx,
        cy: st.cy,
        hp: st.hp,
        hp_full: st.hp_max,
        mp: st.mp,
        mp_full: st.mp_max,
        stamina: st.stamina,
        max_stamina: st.max_stamina,
        power: st.power,
        potential: st.potential,
        gold: st.xu,
        gold_bars: count_bag_item(st, ITEM_GOLD_BAR),
        gems: st.luong + st.luong_khoa,
        luong: st.luong,
        luong_khoa: st.luong_khoa,
        bag_free: st.free_bag_slots(),
        bag_max: st.bag.len(),
        tdlt_active: fsm.is_using_tdlt(st, now_ms),
        fsm_state: &fsm.fsm_state,
        status_text: &fsm.status_text,
        paused: fsm.paused,
        black_screen,
        eco_mode,
        stats: fsm.stats.snapshot_detailed(
            now_ms,
            fsm.profile.target_power,
            fsm.profile.target_gold,
            Some(&st.analytics),
            &fsm.profile.attack_pace_mode,
        ),
        learned_skills: learned,
    };
    let env = Envelope {
        msg_type: "telemetry",
        account_id,
        username,
        payload: body,
    };
    serde_json::to_string(&env).ok()
}

pub struct HubBridge {
    account_id: String,
    username: String,
    tx_out: mpsc::UnboundedSender<String>,
    rx_in: mpsc::UnboundedReceiver<HubCommand>,
}

impl HubBridge {
    pub fn connect(port: u16, account_id: String, username: String) -> Self {
        let (tx_out, mut rx_out) = mpsc::unbounded_channel::<String>();
        let (tx_in, rx_in) = mpsc::unbounded_channel::<HubCommand>();
        let aid = account_id.clone();
        let usr = username.clone();

        tokio::spawn(async move {
            loop {
                let addr = format!("127.0.0.1:{}", port);
                let Ok(stream) = TcpStream::connect(&addr).await else {
                    sleep(Duration::from_secs(2)).await;
                    continue;
                };
                let _ = stream.set_nodelay(true);
                let (r_half, mut w_half) = stream.into_split();

                if let Some(mut line) = build_hello_json(&aid, &usr) {
                    line.push('\n');
                    if w_half.write_all(line.as_bytes()).await.is_err() {
                        sleep(Duration::from_secs(2)).await;
                        continue;
                    }
                }

                let mut lines = BufReader::new(r_half).lines();
                loop {
                    tokio::select! {
                        out_opt = rx_out.recv() => {
                            let Some(mut msg) = out_opt else { return; };
                            msg.push('\n');
                            if w_half.write_all(msg.as_bytes()).await.is_err() { break; }
                        }
                        in_res = lines.next_line() => {
                            match in_res {
                                Ok(Some(line)) => {
                                    if let Some(cmd) = parse_server_cmd(&line) {
                                        let _ = tx_in.send(cmd);
                                    }
                                }
                                _ => break,
                            }
                        }
                    }
                }
                sleep(Duration::from_secs(2)).await;
            }
        });

        Self { account_id, username, tx_out, rx_in }
    }

    pub fn try_recv(&mut self) -> Option<HubCommand> {
        self.rx_in.try_recv().ok()
    }

    pub fn send_telemetry(&self, st: &SessionState, fsm: &BotFsm, world: &Arc<SharedWorld>, now_ms: i64) {
        if let Some(s) = build_telemetry_json(
            &self.account_id,
            &self.username,
            st,
            fsm,
            world,
            now_ms,
            true,
            "headless",
        ) {
            let _ = self.tx_out.send(s);
        }
    }

    pub fn flush_outbound(&self, fsm: &mut BotFsm) {
        for ev in fsm.outbound.drain(..) {
            if let Some(s) = build_outbound_json(&self.account_id, &self.username, &ev) {
                let _ = self.tx_out.send(s);
            }
        }
    }

    pub fn send_event(&self, kind: &str, message: &str) {
        if let Some(s) = build_event_json(&self.account_id, &self.username, kind, message) {
            let _ = self.tx_out.send(s);
        }
    }
}

pub fn parse_server_cmd(line: &str) -> Option<HubCommand> {
    let raw: RawServerCmd = serde_json::from_str(line).ok()?;
    match raw.cmd.as_str() {
        "config_sync" => Some(HubCommand::ConfigSync(TrainProfile::from_wrapper_value(&raw.data))),
        "switch_zone" => {
            let zone_id = raw.data.get("zone_id").and_then(|v| v.as_i64()).filter(|&z| z >= 0).map(|z| z as i8);
            let avoid = raw.data.get("avoid_zones").and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_i64()).map(|x| x as i8).collect())
                .unwrap_or_default();
            Some(HubCommand::SwitchZone { zone_id, avoid_zones: avoid })
        }
        "boss_alert" => Some(HubCommand::BossAlert {
            map_id: raw.data.get("map_id").and_then(|v| v.as_u64()).unwrap_or(0) as u16,
            zone_id: raw.data.get("zone_id").and_then(|v| v.as_i64()).unwrap_or(-1) as i8,
            ttl_sec: raw.data.get("ttl_sec").and_then(|v| v.as_i64()).unwrap_or(600),
        }),
        "captcha_answer" => {
            let ans = raw.data.get("answer").and_then(|v| v.as_str()).unwrap_or("").trim();
            if ans.is_empty() { None } else { Some(HubCommand::CaptchaAnswer(ans.to_string())) }
        }
        "hot_cmd" => {
            let act = raw.data.get("action").and_then(|v| v.as_str()).unwrap_or("");
            match act {
                "pause" => Some(HubCommand::Pause),
                "resume" => Some(HubCommand::Resume),
                "reset_stats" => Some(HubCommand::ResetStats),
                "capture_goback" => Some(HubCommand::CaptureGoback),
                "switch_zone" => {
                    let z = raw.data.get("zone_id").and_then(|v| v.as_i64()).filter(|&x| x >= 0).map(|x| x as i8);
                    Some(HubCommand::SwitchZone { zone_id: z, avoid_zones: Vec::new() })
                }
                "eco_mode" => {
                    let mode = raw.data.get("mode").and_then(|v| v.as_str()).unwrap_or("maponly").trim().to_ascii_lowercase();
                    let fps = raw.data.get("fps").and_then(|v| v.as_i64()).filter(|&f| (8..=60).contains(&f)).map(|f| f as i32);
                    Some(HubCommand::EcoMode { mode, fps })
                }
                "toggle_black_screen" => Some(HubCommand::ToggleBlackScreen),
                "resize" => {
                    let w = raw.data.get("width").and_then(|v| v.as_i64()).unwrap_or(380).clamp(160, 2560) as i32;
                    let h = raw.data.get("height").and_then(|v| v.as_i64()).unwrap_or(240).clamp(120, 1440) as i32;
                    Some(HubCommand::Resize { width: w, height: h })
                }
                "set_privacy" => {
                    let on = raw.data.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
                    Some(HubCommand::SetPrivacy(on))
                }
                "open_relay" => Some(HubCommand::OpenRelay),
                "relog" => Some(HubCommand::Relog),
                _ => None,
            }
        }
        "exit" => Some(HubCommand::Exit),
        _ => None,
    }
}

fn b64_encode(bytes: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_empty_vector_and_sig_format() {
        let empty = sha256(b"");
        let hex: String = empty.iter().map(|b| format!("{:02x}", b)).collect();
        assert_eq!(hex, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let sig = compute_session_sig("acc_demo");
        assert_eq!(sig.len(), 16);
        assert_eq!(sig, compute_session_sig("acc_demo"));
        assert_ne!(sig, compute_session_sig("acc_other"));
    }

    #[test]
    fn parses_all_hot_cmds_for_client_and_swarm() {
        assert!(matches!(parse_server_cmd(r#"{"cmd":"hot_cmd","data":{"action":"toggle_black_screen"}}"#), Some(HubCommand::ToggleBlackScreen)));
        assert!(matches!(parse_server_cmd(r#"{"cmd":"hot_cmd","data":{"action":"resize","width":520,"height":340}}"#), Some(HubCommand::Resize { width: 520, height: 340 })));
        assert!(matches!(parse_server_cmd(r#"{"cmd":"hot_cmd","data":{"action":"set_privacy","enabled":true}}"#), Some(HubCommand::SetPrivacy(true))));
        assert!(matches!(parse_server_cmd(r#"{"cmd":"hot_cmd","data":{"action":"eco_mode","mode":"full","fps":30}}"#), Some(HubCommand::EcoMode { fps: Some(30), .. })));
        assert!(matches!(parse_server_cmd(r#"{"cmd":"hot_cmd","data":{"action":"relog"}}"#), Some(HubCommand::Relog)));
    }
}
