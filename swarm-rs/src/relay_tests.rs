use super::*;
use crate::bot::profile::TrainProfile;

#[test]
fn relay_s2c_big_and_normal_frames_match_cs_rt_decoder_exact() {
    let f_norm = encode_relay_s2c_frame(-24, &[0xAB; 300]);
    assert_eq!(f_norm[0], (-24i8) as u8);
    assert_eq!(((f_norm[1] as usize) << 8) | (f_norm[2] as usize), 300);
    assert_eq!(f_norm.len(), 303);

    let f_big = encode_relay_s2c_frame(-87, &[0x5A; 70000]);
    assert_eq!(f_big[0], (-87i8) as u8);
    let n1 = (f_big[1] as i8 as i32) + 128;
    let n2 = (f_big[2] as i8 as i32) + 128;
    let n3 = (f_big[3] as i8 as i32) + 128;
    assert_eq!((n3 * 256 + n2) * 256 + n1, 70000);
    assert_eq!(f_big.len(), 70004);
}

#[test]
fn relay_sync_payload_round_trip() {
    let orig = RelaySyncFrame {
        cx: 456, cy: 312, cdir: -1, paused: true, target_mob_id: 7, total_hits: 123,
        privacy: true, visual_flags: 0b1101, fps_limit: 30, game_speed_x10: 15, char_speed: 9,
        power_per_hour: 12_500_000, gold_per_hour: 450_000, mobs_per_min_x10: 285,
        effective_cd_ms: 464, hp_potion: 8, status: "Up Chay · Đấm Demon (464ms)".into(),
    };
    let raw = encode_relay_sync_frame(&orig);
    let dec = decode_relay_sync_frame(&raw).unwrap();
    assert_eq!(dec, orig);
    assert!(dec.fast_attack_no_anim() && !dec.blackout() && dec.grid_map() && dec.tdlt_active());
}

#[test]
fn relay_handshake_replays_snapshot_and_detaches_cleanly() {
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    {
        let mut rs = world.raw_static.write().unwrap();
        rs.record_packet(-82, &[1, 0]);
        rs.record_packet(-28, &[4, 1, 2, 3, 4, 0, 0]);
        rs.record_packet(-87, &[1, 2, 3]);
    }
    let mut cache = SessionRelayCache::default();
    cache.record_rx(&Packet { cmd: -30, data: vec![0, 1, 2, 3, 4] }, 99);
    cache.record_rx(&Packet { cmd: -24, data: vec![10, 0, 1, 1] }, 99);

    let mut st = SessionState::default();
    st.cx = 320;
    st.cy = 240;
    st.cdir = 1;
    let mut fsm = BotFsm::new(TrainProfile::default());
    fsm.status_text = "Up Chay".into();

    let mut srv = LiveRelayServer::open().unwrap();
    let mut cli = TcpStream::connect(("127.0.0.1", srv.port())).unwrap();
    cli.set_read_timeout(Some(Duration::from_secs(2))).unwrap();

    cli.write_all(&[(-27i8) as u8, 0, 0]).unwrap();
    let _ = srv.poll_step(&world, &cache, &mut st, &mut fsm, 1000, false);
    let mut key_buf = [0u8; 5];
    cli.read_exact(&mut key_buf).unwrap();
    assert_eq!(key_buf, RELAY_KEY_REPLY);

    cli.write_all(&[(-29i8) as u8, 0, 1, 2]).unwrap();
    std::thread::sleep(Duration::from_millis(15));
    let _ = srv.poll_step(&world, &cache, &mut st, &mut fsm, 1100, false);
    let mut boot_buf = vec![0u8; 512];
    let n_boot = cli.read(&mut boot_buf).unwrap();
    assert!(String::from_utf8_lossy(&boot_buf[..n_boot]).contains("MODX Relay:127.0.0.1:14445"));
    assert!(srv.is_handshaking());
    assert!(is_preworld_relay_reply(-87, &[1]) && is_preworld_relay_reply(-28, &[6]) && is_preworld_relay_reply(12, &[0]));
    assert!(!is_preworld_relay_reply(-7, &[0]) && !is_preworld_relay_reply(-28, &[4]));
    let mut live_opt = Some(srv);
    on_server_rx(&Packet { cmd: -87, data: vec![7, 8] }, &world, &mut cache, &mut live_opt, 1);
    let mut srv = live_opt.unwrap();
    let mut upd_buf = [0u8; 6];
    cli.read_exact(&mut upd_buf).unwrap();
    assert_eq!(upd_buf[0] as i8, -87);

    // Click/move without F3 pause must NOT forward to server; F3 pause (sub=1) DOES pause.
    cli.write_all(&[(-29i8) as u8, 0, 1, 0]).unwrap();
    cli.write_all(&[(-38i8) as u8, 0, 0]).unwrap();
    cli.write_all(&[(-7i8) as u8, 0, 5, 0, 1, 0, 1, 0]).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    let res0 = srv.poll_step(&world, &cache, &mut st, &mut fsm, 1200, false);
    assert!(res0.forward_to_server.is_empty(), "clicks/moves while unpaused must never forward");
    assert!(!fsm.paused);

    // Explicit F5 zone switch (cmd=21) and pet info (-107) forward even when unpaused!
    cli.write_all(&[21u8, 0, 1, 7]).unwrap();
    cli.write_all(&[(-107i8) as u8, 0, 0]).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    let res_ro = srv.poll_step(&world, &cache, &mut st, &mut fsm, 1250, false);
    assert_eq!(res_ro.forward_to_server.len(), 2);
    assert_eq!(res_ro.forward_to_server[0].cmd, 21);
    assert_eq!(res_ro.forward_to_server[1].cmd, -107);

    cli.write_all(&[RELAY_SYNC_CMD as u8, 0, 1, 1]).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    let res1 = srv.poll_step(&world, &cache, &mut st, &mut fsm, 1300, false);
    assert!(!res1.client_disconnected);
    assert!(srv.is_live());
    assert!(fsm.paused && srv.paused_by_relay);

    drop(cli);
    std::thread::sleep(Duration::from_millis(20));
    let res2 = srv.poll_step(&world, &cache, &mut st, &mut fsm, 1400, false);
    assert!(res2.client_disconnected);
}
