use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rand::Rng;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};

use crate::accounts::AccountCred;
use crate::bot::fsm::BotFsm;
use crate::ipc::HubCommand;
use crate::proto::codec::{parse_key_exchange, write_frame, FrameDecoder, NroCipher, Packet};
use crate::proto::tx;
use crate::proxy::{connect_tcp, ProxyConfig};
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

static ACTIVE_SESSIONS: AtomicUsize = AtomicUsize::new(0);

pub struct ActiveSessionGuard;
impl ActiveSessionGuard {
    pub fn acquire() -> (Self, usize) {
        let n = ACTIVE_SESSIONS.fetch_add(1, Ordering::Relaxed) + 1;
        (Self, n)
    }
}
impl Drop for ActiveSessionGuard {
    fn drop(&mut self) {
        ACTIVE_SESSIONS.fetch_sub(1, Ordering::Relaxed);
    }
}

pub fn adaptive_telemetry_interval() -> Duration {
    let n = ACTIVE_SESSIONS.load(Ordering::Relaxed);
    if n > 200 {
        Duration::from_millis(2500)
    } else if n > 50 {
        Duration::from_millis(1500)
    } else {
        Duration::from_millis(900)
    }
}

pub fn connect_backoff_duration(streak: u32) -> Duration {
    const BASE_SECS: [u64; 5] = [2, 4, 8, 14, 22];
    let base = BASE_SECS[(streak as usize).min(BASE_SECS.len() - 1)];
    let jitter_ms = rand::thread_rng().gen_range(0..2000u64);
    Duration::from_secs(base) + Duration::from_millis(jitter_ms)
}

pub async fn wait_world_warmup(world: &Arc<SharedWorld>, stop_rx: &mut Option<oneshot::Receiver<()>>) -> bool {
    let warm_until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < warm_until {
        let warm_meta = world
            .meta
            .read()
            .map(|m| m.has_data && m.has_map && m.has_skill && m.has_item)
            .unwrap_or(false);
        let warm_tiles = world
            .tile_sets
            .read()
            .map(|ts| !ts.sets.is_empty())
            .unwrap_or(false);
        if warm_meta && warm_tiles {
            return true;
        }
        if let Some(rx_s) = stop_rx.as_mut() {
            if rx_s.try_recv().is_ok() {
                return false;
            }
        }
        sleep(Duration::from_millis(150)).await;
    }
    true
}

#[derive(Clone, Debug)]
pub struct ServerEndpoint {
    pub host: String,
    pub port: u16,
}

impl ServerEndpoint {
    pub fn from_id(id: &str) -> Self {
        let lower = id.trim().to_ascii_lowercase();
        let (host, port) = match lower.as_str() {
            "sv1" => ("dragon1.teamobi.com", 14445),
            "sv2" => ("dragon2.teamobi.com", 14445),
            "sv3" => ("dragon3.teamobi.com", 14445),
            "sv4" => ("dragon4.teamobi.com", 14445),
            "sv5" => ("dragon5.teamobi.com", 14445),
            "sv6" => ("dragon6.teamobi.com", 14445),
            "sv7" => ("dragon7.teamobi.com", 14445),
            "sv8" => ("dragon10.teamobi.com", 14446),
            "sv9" => ("dragon10.teamobi.com", 14447),
            "sv10" => ("dragon10.teamobi.com", 14445),
            "sv11" => ("dragon11.teamobi.com", 14445),
            "sv12" => ("dragon12.teamobi.com", 14445),
            "sv13" => ("dragon13.teamobi.com", 14446),
            "sv14" => ("dragon14.teamobi.com", 18001),
            "sv15" => ("dragon15.teamobi.com", 14445),
            "super1" => ("dragon11.teamobi.com", 14446),
            "super2" => ("dragonsuper.teamobi.com", 17001),
            "super3" => ("dragonsuper3.teamobi.com", 17001),
            "vip2" => ("dragon11.teamobi.com", 18001),
            "u1" => ("dragon.indonaga.com", 14445),
            "naga" => ("dragon.indonaga.com", 14446),
            _ => ("dragon1.teamobi.com", 14445),
        };
        Self { host: host.to_string(), port }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ViewerControl {
    pub want_relay: bool,
    pub privacy_mode: bool,
    pub force_relog: bool,
}

#[derive(Clone, Debug)]
pub struct SessionConfig {
    pub account_id: String,
    pub cred: AccountCred,
    pub server: ServerEndpoint,
    pub base_proxy: ProxyConfig,
    pub hub_port: u16,
    pub farm_max_secs: u64,
    pub privacy_mode: bool,
}

#[derive(Debug, Clone)]
pub enum SessionOutcome {
    StoppedByControl,
    TargetReached(String),
    FatalAuth(String),
    Error(String),
}

pub struct LiveConn {
    stream: TcpStream,
    cipher: NroCipher,
    decoder: FrameDecoder,
    read_tmp: [u8; 2048],
}

impl LiveConn {
    pub async fn connect_and_handshake(
        proxy: &ProxyConfig,
        server: &ServerEndpoint,
        info_blob: &[u8],
    ) -> std::io::Result<Self> {
        let mut stream = match connect_tcp(proxy, &server.host, server.port, Duration::from_secs(14)).await {
            Ok(s) => s,
            Err(e) => {
                crate::fresh_dns::invalidate_dns_cache(&server.host);
                return Err(e);
            }
        };
        let _ = stream.set_nodelay(true);
        let mut cipher = NroCipher::default();
        let mut decoder = FrameDecoder::new();
        let mut read_tmp = [0u8; 2048];

        let key_req = tx::get_session_key();
        if let Err(e) = write_frame(&mut stream, &mut cipher, key_req.cmd, &key_req.data).await {
            crate::fresh_dns::invalidate_dns_cache(&server.host);
            return Err(e);
        }

        let deadline = Instant::now() + Duration::from_secs(12);
        let key_pkt = loop {
            if let Some(p) = decoder.next_packet(&mut cipher)? {
                break p;
            }
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                crate::fresh_dns::invalidate_dns_cache(&server.host);
                return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "key exchange timeout"));
            }
            let n = match timeout(rem, stream.read(&mut read_tmp)).await {
                Ok(Ok(n)) => n,
                Ok(Err(e)) => {
                    crate::fresh_dns::invalidate_dns_cache(&server.host);
                    return Err(e);
                }
                Err(_) => {
                    crate::fresh_dns::invalidate_dns_cache(&server.host);
                    return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "key exchange timeout"));
                }
            };
            if n == 0 {
                crate::fresh_dns::invalidate_dns_cache(&server.host);
                return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "eof before key"));
            }
            decoder.push(&read_tmp[..n]);
        };
        if key_pkt.cmd != -27 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("expected -27, got {}", key_pkt.cmd)));
        }
        let _ = parse_key_exchange(&key_pkt.data, &mut cipher)?;

        let ct = tx::set_client_type(info_blob);
        write_frame(&mut stream, &mut cipher, ct.cmd, &ct.data).await?;
        Ok(Self { stream, cipher, decoder, read_tmp })
    }

    pub fn set_keep_visual_cmds(&mut self, keep: bool) {
        self.decoder.set_keep_visual_cmds(keep);
    }

    pub async fn send(&mut self, pkt: &Packet) -> std::io::Result<()> {
        write_frame(&mut self.stream, &mut self.cipher, pkt.cmd, &pkt.data).await
    }

    pub async fn send_all(&mut self, pkts: &[Packet]) -> std::io::Result<()> {
        for p in pkts {
            self.send(p).await?;
        }
        Ok(())
    }

    pub async fn recv_timeout(&mut self, dur: Duration) -> std::io::Result<Option<Packet>> {
        if let Some(p) = self.decoder.next_packet(&mut self.cipher)? {
            return Ok(Some(p));
        }
        let deadline = Instant::now() + dur;
        loop {
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return Ok(None);
            }
            match timeout(rem, self.stream.read(&mut self.read_tmp)).await {
                Ok(Ok(0)) => return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "server closed")),
                Ok(Ok(n)) => {
                    self.decoder.push(&self.read_tmp[..n]);
                    if let Some(p) = self.decoder.next_packet(&mut self.cipher)? {
                        return Ok(Some(p));
                    }
                }
                Ok(Err(e)) => return Err(e),
                Err(_) => return Ok(None),
            }
        }
    }

    pub async fn shutdown(mut self) {
        let _ = self.stream.shutdown().await;
    }
}

pub fn apply_server_cmd(
    cmd: HubCommand,
    fsm: &mut BotFsm,
    st: &mut SessionState,
    now_ms: i64,
    out_pkts: &mut Vec<Packet>,
    mut viewer: Option<&mut ViewerControl>,
) -> bool {
    match cmd {
        HubCommand::ConfigSync(profile) => fsm.apply_profile(profile),
        HubCommand::SwitchZone { zone_id, avoid_zones } => {
            fsm.request_switch_zone(zone_id, &avoid_zones, st, now_ms, out_pkts);
        }
        HubCommand::BossAlert { map_id, zone_id, ttl_sec } => {
            fsm.handle_boss_alert(map_id, zone_id, ttl_sec, st, now_ms, out_pkts);
        }
        HubCommand::Pause => fsm.paused = true,
        HubCommand::Resume => fsm.paused = false,
        HubCommand::ResetStats => fsm.reset_stats(st, now_ms),
        HubCommand::CaptureGoback => fsm.capture_goback(st),
        HubCommand::CaptchaAnswer(ans) => fsm.submit_captcha_answer(ans),
        HubCommand::SetPrivacy(on) => {
            if let Some(ref mut v) = viewer {
                v.privacy_mode = on;
            }
        }
        HubCommand::OpenRelay => {
            if let Some(ref mut v) = viewer {
                v.want_relay = true;
            }
        }
        HubCommand::EcoMode { mode, fps } => {
            if !mode.is_empty() {
                fsm.profile.eco_mode = mode.clone();
                fsm.profile.black_screen = mode.eq_ignore_ascii_case("blackout");
            }
            if let Some(f) = fps {
                fsm.profile.fps_limit = f.clamp(8, 60);
            }
        }
        HubCommand::ToggleBlackScreen => {
            fsm.profile.black_screen = !fsm.profile.black_screen;
        }
        HubCommand::Relog => {
            if let Some(ref mut v) = viewer {
                v.force_relog = true;
            }
        }
        HubCommand::Resize { .. } => {}
        HubCommand::Exit => return true,
    }
    false
}
