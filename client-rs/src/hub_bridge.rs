//! Pure-std background TCP NDJSON bridge connecting `nro-client.exe` to Auto Up SM & Vàng Pro Go QLTK Hub
//! (`127.0.0.1:<hub_port>`), reusing 100% SSOT serializers from `nro_swarm::ipc`.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use nro_swarm::bot::fsm::{BotFsm, OutboundEvent};
use nro_swarm::ipc::{
    build_captcha_json, build_event_json, build_hello_json, build_outbound_json,
    build_telemetry_json, parse_server_cmd, HubCommand,
};
use nro_swarm::state::SessionState;
use nro_swarm::world::shared::SharedWorld;

pub struct ClientHubBridge {
    account_id: String,
    username: String,
    out_tx: mpsc::SyncSender<String>,
    pub in_rx: mpsc::Receiver<HubCommand>,
    stop_flag: Arc<AtomicBool>,
}

impl ClientHubBridge {
    pub fn connect(port: u16, account_id: String, username: String) -> Self {
        let (out_tx, out_rx) = mpsc::sync_channel::<String>(128);
        let (in_tx, in_rx) = mpsc::sync_channel::<HubCommand>(128);
        let stop_flag = Arc::new(AtomicBool::new(false));

        let acc = account_id.clone();
        let usr = username.clone();
        let stop_bg = Arc::clone(&stop_flag);

        let _ = std::thread::Builder::new()
            .name("upsm-hub-ipc".into())
            .spawn(move || {
                hub_io_loop(port, acc, usr, out_rx, in_tx, stop_bg);
            });

        Self { account_id, username, out_tx, in_rx, stop_flag }
    }

    pub fn send_telemetry(
        &self,
        st: &SessionState,
        fsm: &BotFsm,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        black_screen: bool,
        eco_mode: &str,
    ) {
        if let Some(line) = build_telemetry_json(
            &self.account_id,
            &self.username,
            st,
            fsm,
            world,
            now_ms,
            black_screen,
            eco_mode,
        ) {
            let _ = self.out_tx.try_send(line);
        }
    }

    pub fn send_outbound(&self, ev: &OutboundEvent) {
        if let Some(line) = build_outbound_json(&self.account_id, &self.username, ev) {
            let _ = self.out_tx.try_send(line);
        }
    }

    pub fn send_event_raw(&self, kind: &str, message: &str) {
        if let Some(line) = build_event_json(&self.account_id, &self.username, kind, message) {
            let _ = self.out_tx.try_send(line);
        }
    }

    #[allow(dead_code)]
    pub fn send_captcha(&self, request_id: &str, png: &[u8]) {
        if let Some(line) = build_captcha_json(&self.account_id, &self.username, request_id, png) {
            let _ = self.out_tx.try_send(line);
        }
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

impl Drop for ClientHubBridge {
    fn drop(&mut self) {
        self.stop();
    }
}

fn hub_io_loop(
    port: u16,
    account_id: String,
    username: String,
    out_rx: mpsc::Receiver<String>,
    in_tx: mpsc::SyncSender<HubCommand>,
    stop_flag: Arc<AtomicBool>,
) {
    let addr = format!("127.0.0.1:{}", port);
    while !stop_flag.load(Ordering::Relaxed) {
        let stream = match TcpStream::connect(&addr) {
            Ok(s) => s,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(800));
                continue;
            }
        };
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(60)));
        let mut writer = match stream.try_clone() {
            Ok(w) => w,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
        };

        let hello = build_hello_json(&account_id, &username).unwrap_or_default();
        if writeln!(writer, "{}", hello).is_err() || writer.flush().is_err() {
            std::thread::sleep(Duration::from_millis(700));
            continue;
        }

        let mut reader = BufReader::with_capacity(8 * 1024, stream);
        let mut line = String::new();
        let mut last_tx = Instant::now();
        let mut disconnected = false;

        while !stop_flag.load(Ordering::Relaxed) {
            loop {
                match out_rx.try_recv() {
                    Ok(msg) => {
                        if writeln!(writer, "{}", msg).is_err() || writer.flush().is_err() {
                            disconnected = true;
                            break;
                        }
                        last_tx = Instant::now();
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            }
            if disconnected {
                break;
            }
            if last_tx.elapsed() >= Duration::from_secs(24) {
                if writeln!(writer, "{}", hello).is_err() || writer.flush().is_err() {
                    break;
                }
                last_tx = Instant::now();
            }

            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        if let Some(cmd) = parse_server_cmd(trimmed) {
                            let _ = in_tx.try_send(cmd);
                        }
                    }
                    line.clear();
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    continue;
                }
                Err(_) => break,
            }
        }

        if !stop_flag.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(800));
        }
    }
}
