use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;

use crate::accounts::AccountCred;
use crate::bot::profile::TrainProfile;
use crate::proxy::ProxyConfig;
use crate::session::run_farm_session;
use crate::session_conn::{ServerEndpoint, SessionConfig};
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;

pub async fn run_daemon(world: Arc<SharedWorld>, graph: Arc<MapGraph>) {
    let mut stdout = tokio::io::stdout();
    let ready = format!("{{\"ev\":\"ready\",\"pid\":{}}}\n", std::process::id());
    let _ = stdout.write_all(ready.as_bytes()).await;
    let _ = stdout.flush().await;

    let stdin = tokio::io::stdin();
    let mut lines = BufReader::new(stdin).lines();
    let mut tasks: HashMap<String, oneshot::Sender<()>> = HashMap::new();

    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            eprintln!("[daemon] bad json: {}", trimmed);
            continue;
        };
        let op = v.get("op").and_then(|x| x.as_str()).unwrap_or("");
        match op {
            "start" => {
                let acc_id = v.get("account_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                if acc_id.is_empty() {
                    continue;
                }
                if let Some(old) = tasks.remove(&acc_id) {
                    let _ = old.send(());
                }
                let username = v.get("username").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let password = v.get("password").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let host = v.get("host").and_then(|x| x.as_str()).unwrap_or("dragon1.teamobi.com").to_string();
                let port = v.get("port").and_then(|x| x.as_u64()).unwrap_or(14445) as u16;
                let proxy_raw = v.get("proxy").and_then(|x| x.as_str()).unwrap_or("");
                let hub_port = v.get("hub_port").and_then(|x| x.as_u64()).unwrap_or(20308) as u16;

                let base_proxy = match ProxyConfig::parse(proxy_raw) {
                    Ok(p) => p,
                    Err(e) => {
                        let msg = format!("{{\"ev\":\"stopped\",\"account_id\":{},\"reason\":{}}}\n",
                            serde_json::to_string(&acc_id).unwrap_or_default(),
                            serde_json::to_string(&format!("proxy error: {}", e)).unwrap_or_default());
                        let _ = stdout.write_all(msg.as_bytes()).await;
                        let _ = stdout.flush().await;
                        continue;
                    }
                };

                let profile = TrainProfile::from_wrapper_value(&v);
                let privacy_mode = v
                    .get("privacy_mode")
                    .and_then(|x| x.as_bool())
                    .or_else(|| v.get("settings").and_then(|s| s.get("privacy_mode")).and_then(|x| x.as_bool()))
                    .unwrap_or(false);
                let cfg = SessionConfig {
                    account_id: acc_id.clone(),
                    cred: AccountCred { username, password },
                    server: ServerEndpoint { host, port },
                    base_proxy,
                    hub_port,
                    farm_max_secs: 0,
                    privacy_mode,
                };
                let (tx_stop, rx_stop) = oneshot::channel();
                tasks.insert(acc_id.clone(), tx_stop);

                let w = world.clone();
                let g = graph.clone();
                tokio::spawn(async move {
                    let outcome = run_farm_session(&cfg, w, g, profile, Some(rx_stop)).await;
                    let reason = format!("{:?}", outcome);
                    let mut out = tokio::io::stdout();
                    let line = format!(
                        "{{\"ev\":\"stopped\",\"account_id\":{},\"reason\":{}}}\n",
                        serde_json::to_string(&acc_id).unwrap_or_default(),
                        serde_json::to_string(&reason).unwrap_or_default()
                    );
                    let _ = out.write_all(line.as_bytes()).await;
                    let _ = out.flush().await;
                });
            }
            "stop" => {
                let acc_id = v.get("account_id").and_then(|x| x.as_str()).unwrap_or("");
                if let Some(tx) = tasks.remove(acc_id) {
                    let _ = tx.send(());
                }
            }
            "shutdown" => {
                for (_, tx) in tasks.drain() {
                    let _ = tx.send(());
                }
                tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                std::process::exit(0);
            }
            _ => {}
        }
    }
}
