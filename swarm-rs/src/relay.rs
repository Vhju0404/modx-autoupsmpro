//! Zero-disconnect loopback NRO v250 Live Relay (`nro-swarm` <-> `game\nro-client.exe`).
//! Opens full interactive 30 FPS `nro-client.exe` on an already-logged-in headless session
//! in `< 0.5s` with `0ms` TeaMobi disconnect, `0` re-login, and `0` `cmd=122` wait.
//! Closing the `[Soi]` window detaches cleanly while `nro-swarm` keeps farming nonstop.

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::bot::fsm::BotFsm;
use crate::ipc::HubBridge;
use crate::proto::codec::{is_big_rx_cmd, Packet, Reader, Writer};
pub use crate::relay_cache::SessionRelayCache;
use crate::session_conn::{LiveConn, ViewerControl};
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

/// Unused opcode across all `nro-game` `Controller` / `Controller2` handlers.
/// S->C: sync live position, target mob, attack hits, visuals, and HUD metrics to `nro-client.exe`.
/// C->S control sub-opcodes:
///   `0` = resume auto (`F3`), `1` = pause auto (`F3`),
///   `2` = reset stats (`F7` / `/resetstats`), `3` = capture goback (`F6` / `/goback`),
///   `4` + `i8 zone_id` = switch zone (`/k`), `5` + `u16 map_id` = xmap (`/go`),
///   `6` = stop xmap (`/stopgo`), `7` = toggle train mode (`/tdlt`), `8` = cycle pace (`/pace`).
pub const RELAY_SYNC_CMD: i8 = 118;

/// Unencrypted `cmd=-27` reply (`key=[0]`, identity XOR for loopback).
pub const RELAY_KEY_REPLY: [u8; 5] = [0xE5, 0x00, 0x02, 0x01, 0x00];

const MAX_RELAY_TX_BUF: usize = 8 * 1024 * 1024;
const MAX_RELAY_RX_BUF: usize = 256 * 1024;

pub fn encode_relay_s2c_frame(cmd: i8, payload: &[u8]) -> Vec<u8> {
    let len = payload.len();
    if is_big_rx_cmd(cmd) {
        let n1 = ((len % 256) as i32 - 128) as i8 as u8;
        let n2 = (((len / 256) % 256) as i32 - 128) as i8 as u8;
        let n3 = (((len / 65536) % 256) as i32 - 128) as i8 as u8;
        let mut out = Vec::with_capacity(4 + len);
        out.extend_from_slice(&[cmd as u8, n1, n2, n3]);
        out.extend_from_slice(payload);
        out
    } else {
        let mut out = Vec::with_capacity(3 + len);
        out.extend_from_slice(&[cmd as u8, ((len >> 8) & 0xFF) as u8, (len & 0xFF) as u8]);
        out.extend_from_slice(payload);
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelaySyncFrame {
    pub cx: i16,
    pub cy: i16,
    pub cdir: i8,
    pub paused: bool,
    pub target_mob_id: i16,
    pub total_hits: u32,
    pub privacy: bool,
    pub visual_flags: u8, // bit0=fast_no_anim, bit1=blackout, bit2=grid, bit3=tdlt_active
    pub fps_limit: u8,
    pub game_speed_x10: u8,
    pub char_speed: u8,
    pub power_per_hour: i64,
    pub gold_per_hour: i64,
    pub mobs_per_min_x10: i32,
    pub effective_cd_ms: i32,
    pub hp_potion: i32,
    pub status: String,
}

impl RelaySyncFrame {
    pub fn from_live(st: &SessionState, fsm: &BotFsm, now_ms: i64, privacy: bool) -> Self {
        let p = &fsm.profile;
        let tdlt = fsm.is_using_tdlt(st, now_ms);
        let eco = p.eco_mode.trim().to_ascii_lowercase();
        let grid = eco == "maponly" || eco == "grid" || eco.is_empty();
        let blackout = p.black_screen || eco == "blackout";
        let mut vf = 0u8;
        if p.fast_attack_no_anim || tdlt { vf |= 1 << 0; }
        if blackout { vf |= 1 << 1; }
        if grid { vf |= 1 << 2; }
        if tdlt { vf |= 1 << 3; }

        let snap = fsm.stats.snapshot(now_ms, p.target_power, p.target_gold);
        Self {
            cx: st.cx,
            cy: st.cy,
            cdir: st.cdir,
            paused: fsm.paused,
            target_mob_id: fsm.current_target_mob_id(),
            total_hits: st.total_hits.min(u32::MAX as u64) as u32,
            privacy,
            visual_flags: vf,
            fps_limit: p.fps_limit.clamp(8, 60) as u8,
            game_speed_x10: (p.game_speed.clamp(1.0, 2.5) * 10.0).round() as u8,
            char_speed: p.char_speed.clamp(4, 15) as u8,
            power_per_hour: snap.power_per_hour as i64,
            gold_per_hour: snap.gold_per_hour as i64,
            mobs_per_min_x10: (snap.mobs_per_min * 10.0).round() as i32,
            effective_cd_ms: snap.effective_cd_ms.clamp(0, i32::MAX as i64) as i32,
            hp_potion: st.hp_potion,
            status: fsm.status_text.clone(),
        }
    }

    pub fn fast_attack_no_anim(&self) -> bool { (self.visual_flags & (1 << 0)) != 0 }
    pub fn blackout(&self) -> bool { (self.visual_flags & (1 << 1)) != 0 }
    pub fn grid_map(&self) -> bool { (self.visual_flags & (1 << 2)) != 0 }
    pub fn tdlt_active(&self) -> bool { (self.visual_flags & (1 << 3)) != 0 }
    pub fn game_speed(&self) -> f64 { (self.game_speed_x10.clamp(10, 25) as f64) / 10.0 }
}

pub fn encode_relay_sync_frame(f: &RelaySyncFrame) -> Vec<u8> {
    let mut w = Writer::with_capacity(64 + f.status.len());
    w.write_i16(f.cx);
    w.write_i16(f.cy);
    w.write_i8(f.cdir);
    w.write_u8(if f.paused { 1 } else { 0 });
    w.write_i16(f.target_mob_id);
    w.write_i32(f.total_hits as i32);
    w.write_u8(if f.privacy { 1 } else { 0 });
    w.write_u8(f.visual_flags);
    w.write_u8(f.fps_limit);
    w.write_u8(f.game_speed_x10);
    w.write_u8(f.char_speed);
    w.write_raw(&f.power_per_hour.to_be_bytes());
    w.write_raw(&f.gold_per_hour.to_be_bytes());
    w.write_i32(f.mobs_per_min_x10);
    w.write_i32(f.effective_cd_ms);
    w.write_i32(f.hp_potion);
    w.write_utf(&f.status);
    w.into_bytes()
}

pub fn decode_relay_sync_frame(data: &[u8]) -> Option<RelaySyncFrame> {
    let mut rd = Reader::new(data);
    Some(RelaySyncFrame {
        cx: rd.read_i16().ok()?,
        cy: rd.read_i16().ok()?,
        cdir: rd.read_i8().ok()?,
        paused: rd.read_u8().ok()? != 0,
        target_mob_id: rd.read_i16().ok()?,
        total_hits: rd.read_i32().ok()? as u32,
        privacy: rd.read_u8().ok()? != 0,
        visual_flags: rd.read_u8().ok()?,
        fps_limit: rd.read_u8().ok()?,
        game_speed_x10: rd.read_u8().ok()?,
        char_speed: rd.read_u8().ok()?,
        power_per_hour: rd.read_i64().ok()?,
        gold_per_hour: rd.read_i64().ok()?,
        mobs_per_min_x10: rd.read_i32().ok()?,
        effective_cd_ms: rd.read_i32().ok()?,
        hp_potion: rd.read_i32().ok()?,
        status: rd.read_utf().unwrap_or_default(),
    })
}

pub struct RelayPollResult {
    pub client_disconnected: bool,
    pub forward_to_server: Vec<Packet>,
}

pub struct LiveRelayServer {
    listener: TcpListener,
    port: u16,
    opened_at: Instant,
    client: Option<TcpStream>,
    ever_connected: bool,
    key_sent: bool,
    live: bool,
    pending_post_map_entities: bool,
    pub paused_by_relay: bool,
    rx_buf: Vec<u8>,
    rx_pos: usize,
    tx_buf: Vec<u8>,
    tx_pos: usize,
    last_sync_at: Instant,
    last_synced_frame: Option<RelaySyncFrame>,
}

impl LiveRelayServer {
    pub fn open() -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        Ok(Self {
            listener,
            port,
            opened_at: Instant::now(),
            client: None,
            ever_connected: false,
            key_sent: false,
            live: false,
            pending_post_map_entities: false,
            paused_by_relay: false,
            rx_buf: Vec::with_capacity(4096),
            rx_pos: 0,
            tx_buf: Vec::with_capacity(16384),
            tx_pos: 0,
            last_sync_at: Instant::now(),
            last_synced_frame: None,
        })
    }

    pub fn port(&self) -> u16 { self.port }
    pub fn is_live(&self) -> bool { self.live && self.client.is_some() }
    pub fn is_handshaking(&self) -> bool { self.client.is_some() && self.key_sent && !self.live }

    pub fn is_timed_out_unattached(&self) -> bool {
        !self.ever_connected && self.opened_at.elapsed() >= Duration::from_secs(15)
    }

    pub fn queue_raw(&mut self, bytes: &[u8]) {
        if self.client.is_none() { return; }
        if self.tx_buf.len().saturating_sub(self.tx_pos) + bytes.len() > MAX_RELAY_TX_BUF {
            self.drop_client();
            return;
        }
        self.tx_buf.extend_from_slice(bytes);
    }

    pub fn queue_packet(&mut self, cmd: i8, payload: &[u8]) {
        if self.client.is_none() { return; }
        let frame = encode_relay_s2c_frame(cmd, payload);
        self.queue_raw(&frame);
    }

    pub fn send_sync(&mut self, st: &SessionState, fsm: &BotFsm, now_ms: i64, privacy: bool, force: bool) {
        if !self.is_live() { return; }
        let frame = RelaySyncFrame::from_live(st, fsm, now_ms, privacy);
        let changed = self.last_synced_frame.as_ref() != Some(&frame);
        if !force && !changed && self.last_sync_at.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.last_sync_at = Instant::now();
        let payload = encode_relay_sync_frame(&frame);
        self.last_synced_frame = Some(frame);
        self.queue_packet(RELAY_SYNC_CMD, &payload);
        let _ = self.flush_tx();
    }

    fn drop_client(&mut self) {
        self.client = None;
        self.key_sent = false;
        self.live = false;
        self.pending_post_map_entities = false;
        self.rx_buf.clear();
        self.rx_pos = 0;
        self.tx_buf.clear();
        self.tx_pos = 0;
    }

    pub fn flush_tx(&mut self) -> bool {
        let Some(ref mut stream) = self.client else { return false; };
        while self.tx_pos < self.tx_buf.len() {
            match stream.write(&self.tx_buf[self.tx_pos..]) {
                Ok(0) => { self.drop_client(); return false; }
                Ok(n) => self.tx_pos += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => { self.drop_client(); return false; }
            }
        }
        if self.tx_pos >= self.tx_buf.len() {
            self.tx_buf.clear();
            self.tx_pos = 0;
        } else if self.tx_pos >= 65536 {
            self.tx_buf.drain(..self.tx_pos);
            self.tx_pos = 0;
        }
        true
    }

    fn replay_boot(&mut self, world: &Arc<SharedWorld>) {
        let raw = world.raw_static.read().ok().map(|g| g.clone()).unwrap_or_default();
        if let Some(ref d) = raw.small_ver_pkt { self.queue_packet(-111, d); }
        let mut ci = Writer::with_capacity(64);
        ci.write_i8(2);
        ci.write_utf("MODX Relay:127.0.0.1:14445:0:0:0,0,0");
        ci.write_i8(0);
        self.queue_packet(-29, &ci.into_bytes());
        if let Some(ref d) = raw.img_src_pkt { self.queue_packet(-77, d); }
        if let Some(ref d) = raw.bg_ver_pkt { self.queue_packet(-93, d); }
        if let Some(ref d) = raw.bg_item_pkt { self.queue_packet(-31, d); }
        if let Some(ref d) = raw.tile_set_pkt { self.queue_packet(-82, d); }
    }

    fn replay_version_header(&mut self, world: &Arc<SharedWorld>) {
        if let Some(ver) = world.raw_static.read().ok().and_then(|g| g.version_pkt.clone()) {
            self.queue_packet(-28, &ver);
            return;
        }
        if let Ok(m) = world.meta.read() {
            let synth = vec![4, m.vs_data as u8, m.vs_map as u8, m.vs_skill as u8, m.vs_item as u8, 0, 0];
            self.queue_packet(-28, &synth);
        }
    }

    fn replay_world_snapshot(
        &mut self,
        cache: &SessionRelayCache,
        st: &SessionState,
        fsm: &BotFsm,
        now_ms: i64,
        privacy: bool,
    ) {
        if let Some(ref d) = cache.me_load_all { self.queue_packet(-30, d); }
        if let Some(ref d) = cache.me_load_point { self.queue_packet(-42, d); }
        if let Some(ref d) = cache.me_load_info { self.queue_packet(-30, d); }
        if let Some(ref d) = cache.me_load_hp { self.queue_packet(-30, d); }
        if let Some(ref d) = cache.me_load_mp { self.queue_packet(-30, d); }
        if let Some(ref d) = cache.gold_pkt { self.queue_packet(6, d); }
        if let Some(ref d) = cache.body_pkt { self.queue_packet(-37, d); }
        if let Some(ref d) = cache.bag_pkt { self.queue_packet(-36, d); }
        for d in &cache.bag_updates { self.queue_packet(-36, d); }
        if let Some(ref d) = cache.box_pkt { self.queue_packet(-35, d); }
        if let Some(ref d) = cache.skills_pkt { self.queue_packet(-30, d); }
        for d in &cache.added_skills { self.queue_packet(-30, d); }
        if let Some(ref d) = cache.on_skill_pkt { self.queue_packet(-113, d); }
        if let Some(ref d) = cache.caption_pkt { self.queue_packet(-41, d); }
        if let Some(ref d) = cache.task_pkt { self.queue_packet(40, d); }
        for (c, d) in &cache.task_tail { self.queue_packet(*c, d); }
        if let Some(ref d) = cache.clan_pkt { self.queue_packet(-53, d); }
        if let Some(ref d) = cache.can_auto_play_pkt { self.queue_packet(-116, d); }
        for d in cache.flag_image_pkts.values() { self.queue_packet(-103, d); }
        if let Some(ref d) = cache.c_flag_pkt { self.queue_packet(-103, d); }
        if let Some(ref d) = cache.max_stamina_pkt { self.queue_packet(-69, d); }
        if let Some(ref d) = cache.stamina_pkt { self.queue_packet(-68, d); }
        if let Some(ref d) = cache.pet_have_pkt { self.queue_packet(-107, d); }
        if let Some(ref d) = cache.pet_info_pkt { self.queue_packet(-107, d); }
        for d in cache.replay_item_time_packets() { self.queue_packet(-106, &d); }
        if let Some(ref d) = cache.map_info_pkt {
            self.queue_packet(-24, d);
            self.pending_post_map_entities = true;
        }
        self.live = true;
        self.send_sync(st, fsm, now_ms, privacy, true);
    }

    fn replay_post_map_entities(
        &mut self,
        cache: &SessionRelayCache,
        st: &SessionState,
        fsm: &BotFsm,
        now_ms: i64,
        privacy: bool,
    ) {
        self.pending_post_map_entities = false;
        for (c, d) in crate::relay_cache::build_live_mob_sync_packets(st) { self.queue_packet(c, &d); }
        if let Some(ref d) = cache.magic_tree_pkt { self.queue_packet(-34, d); }
        for (c, d) in cache.other_chars.values() { self.queue_packet(*c, d); }
        for d in cache.ground_items.values() { self.queue_packet(68, d); }
        self.send_sync(st, fsm, now_ms, privacy, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_client_frame(
        &mut self,
        cmd: i8,
        data: Vec<u8>,
        world: &Arc<SharedWorld>,
        cache: &SessionRelayCache,
        st: &mut SessionState,
        fsm: &mut BotFsm,
        now_ms: i64,
        privacy: bool,
        forward: &mut Vec<Packet>,
    ) {
        match cmd {
            -27 => {
                if !self.key_sent {
                    self.queue_raw(&RELAY_KEY_REPLY);
                    self.key_sent = true;
                }
            }
            -29 => match data.first().copied() {
                Some(2) => self.replay_boot(world),
                Some(0) => self.replay_version_header(world),
                _ => {}
            },
            -87 => {
                if let Some(d) = world.raw_static.read().ok().and_then(|g| g.update_data_pkt.clone()) {
                    self.queue_packet(-87, &d);
                } else {
                    forward.push(Packet { cmd, data });
                }
            }
            -28 => match data.first().copied() {
                Some(6) => {
                    if let Some(d) = world.raw_static.read().ok().and_then(|g| g.update_map_pkt.clone()) {
                        self.queue_packet(-28, &d);
                    } else {
                        forward.push(Packet { cmd, data });
                    }
                }
                Some(7) => {
                    if let Some(d) = world.raw_static.read().ok().and_then(|g| g.update_skill_pkt.clone()) {
                        self.queue_packet(-28, &d);
                    } else {
                        forward.push(Packet { cmd, data });
                    }
                }
                Some(8) => {
                    let pkts = world.raw_static.read().ok().map(|g| g.item_sync_pkts.clone()).unwrap_or_default();
                    if !pkts.is_empty() {
                        for (c, d) in pkts { self.queue_packet(c, &d); }
                    } else {
                        forward.push(Packet { cmd, data });
                    }
                }
                Some(10) => {
                    if let Some(grid) = st.map_grid.as_ref() {
                        let mut out = Vec::with_capacity(3 + grid.maps.len());
                        out.push(10u8);
                        out.push(grid.tmw as u8);
                        out.push(grid.tmh as u8);
                        out.extend_from_slice(&grid.maps);
                        self.queue_packet(-28, &out);
                    } else {
                        forward.push(Packet { cmd, data });
                    }
                }
                Some(13) => {}
                _ => {
                    if fsm.paused { forward.push(Packet { cmd, data }); }
                }
            },
            -38 => self.replay_world_snapshot(cache, st, fsm, now_ms, privacy),
            -39 => {
                if self.pending_post_map_entities {
                    self.replay_post_map_entities(cache, st, fsm, now_ms, privacy);
                } else if fsm.paused {
                    forward.push(Packet { cmd, data });
                }
            }
            126 | -101 => {}
            RELAY_SYNC_CMD => {
                match data.first().copied() {
                    Some(0) => {
                        fsm.paused = false;
                        self.paused_by_relay = false;
                        self.send_sync(st, fsm, now_ms, privacy, true);
                    }
                    Some(1) => {
                        fsm.paused = true;
                        self.paused_by_relay = true;
                        self.send_sync(st, fsm, now_ms, privacy, true);
                    }
                    Some(2) => {
                        fsm.reset_stats(st, now_ms);
                        self.send_sync(st, fsm, now_ms, privacy, true);
                    }
                    Some(3) => {
                        fsm.capture_goback(st);
                        self.send_sync(st, fsm, now_ms, privacy, true);
                    }
                    Some(4) if data.len() >= 2 => {
                        let zid = data[1] as i8;
                        fsm.request_switch_zone(Some(zid), &[], st, now_ms, forward);
                    }
                    Some(5) if data.len() >= 3 => {
                        let mid = u16::from_be_bytes([data[1], data[2]]);
                        fsm.profile.farm_map_id = mid;
                        fsm.nav.goto(mid, st.map_id);
                    }
                    Some(6) => {
                        fsm.nav.cancel();
                    }
                    Some(7) => {
                        fsm.profile.train_mode = if fsm.profile.train_mode == "tdlt" {
                            "chay".into()
                        } else {
                            "tdlt".into()
                        };
                        self.send_sync(st, fsm, now_ms, privacy, true);
                    }
                    Some(8) => {
                        fsm.profile.attack_pace_mode = match fsm.profile.attack_pace_mode.as_str() {
                            "auto" => "safe_pc".into(),
                            "safe_pc" => "turbo".into(),
                            _ => "auto".into(),
                        };
                        self.send_sync(st, fsm, now_ms, privacy, true);
                    }
                    _ => {}
                }
            }
            -41 => {
                if let Some(ref d) = cache.caption_pkt { self.queue_packet(-41, d); }
                else { forward.push(Packet { cmd, data }); }
            }
            // Read-only visual asset, pet info & explicit F5 zone list/switch queries: always forward live!
            -67 | 11 | -66 | -32 | -74 | 66 | 29 | 21 | -107 => {
                forward.push(Packet { cmd, data });
            }
            // All gameplay TX packets: forward ONLY when user explicitly paused auto with F3!
            _ => {
                if fsm.paused {
                    if cmd == -7 {
                        let mut rd = Reader::new(&data);
                        if rd.read_u8().is_ok() {
                            if let Ok(x) = rd.read_i16() {
                                st.cdir = if x >= st.cx { 1 } else { -1 };
                                st.cx = x;
                                st.cx_send = x;
                                if let Ok(y) = rd.read_i16() {
                                    st.cy = y;
                                    st.cy_send = y;
                                }
                            }
                        }
                    }
                    forward.push(Packet { cmd, data });
                }
            }
        }
    }

    pub fn poll_step(
        &mut self,
        world: &Arc<SharedWorld>,
        cache: &SessionRelayCache,
        st: &mut SessionState,
        fsm: &mut BotFsm,
        now_ms: i64,
        privacy: bool,
    ) -> RelayPollResult {
        let mut forward = Vec::new();
        if let Ok((stream, _)) = self.listener.accept() {
            let _ = stream.set_nonblocking(true);
            let _ = stream.set_nodelay(true);
            self.drop_client();
            self.client = Some(stream);
            self.ever_connected = true;
        }

        if let Some(ref mut stream) = self.client {
            let mut tmp = [0u8; 4096];
            loop {
                match stream.read(&mut tmp) {
                    Ok(0) => {
                        self.drop_client();
                        return RelayPollResult { client_disconnected: true, forward_to_server: forward };
                    }
                    Ok(n) => {
                        if self.rx_buf.len().saturating_sub(self.rx_pos) + n > MAX_RELAY_RX_BUF {
                            self.drop_client();
                            return RelayPollResult { client_disconnected: true, forward_to_server: forward };
                        }
                        self.rx_buf.extend_from_slice(&tmp[..n]);
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        self.drop_client();
                        return RelayPollResult { client_disconnected: true, forward_to_server: forward };
                    }
                }
            }
        } else {
            return RelayPollResult { client_disconnected: self.ever_connected, forward_to_server: forward };
        }

        let mut frames = Vec::new();
        loop {
            let avail = self.rx_buf.len().saturating_sub(self.rx_pos);
            if avail < 3 { break; }
            let cmd = self.rx_buf[self.rx_pos] as i8;
            let len = if !self.key_sent {
                (self.rx_buf[self.rx_pos + 1] as usize) | ((self.rx_buf[self.rx_pos + 2] as usize) << 8)
            } else {
                ((self.rx_buf[self.rx_pos + 1] as usize) << 8) | (self.rx_buf[self.rx_pos + 2] as usize)
            };
            if avail < 3 + len { break; }
            let payload = self.rx_buf[self.rx_pos + 3..self.rx_pos + 3 + len].to_vec();
            self.rx_pos += 3 + len;
            frames.push((cmd, payload));
            if cmd == -27 && !self.key_sent { break; }
        }
        if self.rx_pos >= self.rx_buf.len() {
            self.rx_buf.clear();
            self.rx_pos = 0;
        } else if self.rx_pos >= 4096 {
            self.rx_buf.drain(..self.rx_pos);
            self.rx_pos = 0;
        }

        for (cmd, payload) in frames {
            self.handle_client_frame(cmd, payload, world, cache, st, fsm, now_ms, privacy, &mut forward);
        }

        let alive = self.flush_tx();
        RelayPollResult {
            client_disconnected: !alive && self.ever_connected,
            forward_to_server: forward,
        }
    }
}

fn is_preworld_relay_reply(cmd: i8, data: &[u8]) -> bool {
    match cmd {
        -87 | -67 | 11 | -66 | -32 | -74 | 66 | -111 | -77 | -93 | -31 | -82 | -41 => true,
        -28 => matches!(data.first().copied(), Some(6 | 7 | 8 | 10)),
        12 => data.first().copied() == Some(0),
        _ => false,
    }
}

pub fn on_server_rx(
    pkt: &Packet,
    world: &Arc<SharedWorld>,
    cache: &mut SessionRelayCache,
    live_relay: &mut Option<LiveRelayServer>,
    my_char_id: i32,
) {
    if let Ok(mut rs) = world.raw_static.write() {
        rs.record_packet(pkt.cmd, &pkt.data);
    }
    cache.record_rx(pkt, my_char_id);
    if let Some(ref mut r) = live_relay {
        if r.is_live() || (r.is_handshaking() && is_preworld_relay_reply(pkt.cmd, &pkt.data)) {
            r.queue_packet(pkt.cmd, &pkt.data);
            let _ = r.flush_tx();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn drive_session_relay(
    live_relay: &mut Option<LiveRelayServer>,
    viewer: &mut ViewerControl,
    conn: &mut LiveConn,
    bridge: Option<&HubBridge>,
    world: &Arc<SharedWorld>,
    cache: &SessionRelayCache,
    st: &mut SessionState,
    fsm: &mut BotFsm,
    now_ms: i64,
) -> bool {
    if viewer.want_relay {
        viewer.want_relay = false;
        let port = if let Some(ref r) = live_relay {
            Some(r.port())
        } else {
            match LiveRelayServer::open() {
                Ok(srv) => {
                    let p = srv.port();
                    conn.set_keep_visual_cmds(true);
                    *live_relay = Some(srv);
                    Some(p)
                }
                Err(_) => None,
            }
        };
        if let (Some(p), Some(b)) = (port, bridge) {
            b.send_event("relay_ready", &p.to_string());
        }
    }

    let mut should_detach = false;
    let mut notify_detached = false;
    let mut to_forward = Vec::new();
    if let Some(ref mut r) = live_relay {
        let res = r.poll_step(world, cache, st, fsm, now_ms, viewer.privacy_mode);
        to_forward = res.forward_to_server;
        if res.client_disconnected || r.is_timed_out_unattached() {
            if r.paused_by_relay {
                fsm.paused = false;
            }
            notify_detached = res.client_disconnected;
            should_detach = true;
        } else if r.is_live() {
            r.send_sync(st, fsm, now_ms, viewer.privacy_mode, false);
        }
    }

    if should_detach {
        *live_relay = None;
        conn.set_keep_visual_cmds(false);
        if notify_detached {
            if let Some(b) = bridge {
                b.send_event("relay_detached", "closed");
            }
        }
    }
    if !to_forward.is_empty() && conn.send_all(&to_forward).await.is_err() {
        return false;
    }
    true
}

#[cfg(test)]
#[path = "relay_tests.rs"]
mod tests;
