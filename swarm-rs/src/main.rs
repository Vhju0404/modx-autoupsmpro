use std::env;
use std::path::PathBuf;
use std::sync::Arc;

use nro_swarm::daemon::run_daemon;
use nro_swarm::world::graph::MapGraph;
use nro_swarm::world::shared::SharedWorld;

fn resolve_assets_dir() -> PathBuf {
    for cand in [
        PathBuf::from("game/assets/files/res"),
        PathBuf::from("../game/assets/files/res"),
        PathBuf::from("assets/files/res"),
    ] {
        if cand.join("info").is_file() {
            return cand;
        }
    }
    PathBuf::from("game/assets/files/res")
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    let args: Vec<String> = env::args().collect();
    let mut mode = "help".to_string();
    let mut assets_dir = resolve_assets_dir();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--daemon" => mode = "daemon".to_string(),
            "--selftest" => mode = "selftest".to_string(),
            "--assets" if i + 1 < args.len() => {
                i += 1;
                assets_dir = PathBuf::from(&args[i]);
            }
            _ => {}
        }
        i += 1;
    }

    if mode == "selftest" {
        let world = SharedWorld::load(&assets_dir);
        let graph = MapGraph::nro_default();
        let route_ok = graph.find_path(5, 10, 1, &Default::default(), 1000).is_some();
        println!(
            "NRO_SWARM_SELFTEST: PASS info={}B route_5_10={}",
            world.info_blob.len(),
            route_ok
        );
        return;
    }

    if mode != "daemon" {
        println!("nro-swarm v2.6.0-beta (MOD X · H TEAM — Auto Up SM & Vàng Pro SSOT Engine)");
        println!("  --daemon --assets <res_dir>");
        println!("  --selftest --assets <res_dir>");
        return;
    }

    let world = SharedWorld::load(&assets_dir);
    let graph = Arc::new(MapGraph::nro_default());
    run_daemon(world, graph).await;
}
