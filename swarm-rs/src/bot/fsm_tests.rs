use std::path::Path;
use std::sync::Arc;

use super::*;
use crate::proto::codec::{Packet, Writer};
use crate::proto::rx::handle_packet;
use crate::state::{MobState, ScreenPhase, SessionState};
use crate::world::graph::MapGraph;
use crate::world::shared::{MapGrid, SharedWorld, SkillMeta};

fn seed_combat_world() -> (Arc<SharedWorld>, Arc<MapGraph>) {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.skills.insert(
            1,
            SkillMeta {
                skill_id: 1,
                template_id: 0,
                name: "Đấm Dragon".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 1,
                cooldown_ms: 300,
                damage: 100,
                dx: 54,
                dy: 54,
                max_fight: 1,
            },
        );
    }
    (world, Arc::new(MapGraph::nro_default()))
}

#[test]
fn chay_mode_strictly_ignores_active_tdlt_buff_in_combat_nav_and_telemetry() {
    let (world, graph) = seed_combat_world();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "TestHero".into();
    st.map_id = 10;
    st.zone_id = 2;
    st.cx = 100;
    st.cy = 384;
    st.hp = 5000;
    st.hp_max = 5000;
    st.mp = 5000;
    st.mp_max = 5000;
    st.skill_ids = vec![1];
    // Acc đang có sẵn cả 2 tín hiệu TĐLT trên server (cmd=-116 và icon 4387)
    st.can_auto_play = true;
    st.item_times.insert(4387, 999_999);
    st.mobs.push(MobState {
        mob_id: 1,
        template_id: 1,
        hp: 500,
        max_hp: 500,
        x: 620,
        y: 384,
        x_first: 620,
        y_first: 384,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    let mut prof = TrainProfile::default();
    prof.farm_map_id = 10;
    prof.train_mode = "chay".into();
    prof.tele_to_mob_tdlt = true;
    let mut fsm = BotFsm::new(prof);

    assert!(!fsm.is_using_tdlt(&st, 5000), "train_mode=chay must report is_using_tdlt=false");

    let mut out = Vec::new();
    fsm.tick(&mut st, &world, &graph, 5000, &mut out);
    // Phải bước bounded <= 108px, tuyệt đối KHÔNG blink 1 phát 520px sang x=620!
    assert!(
        (st.cx - 100).abs() <= 108,
        "train_mode=chay must NOT TDLT-blink (st.cx jumped to {})",
        st.cx
    );
    assert_eq!(fsm.fsm_state, "MoveMob");
    assert!(!fsm.status_text.contains("Blink"), "status must not say Blink in chay mode");
}

#[test]
fn cmd_minus_116_activates_tdlt_mode_and_goback_blocks_external_zone_split() {
    let (world, graph) = seed_combat_world();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "TestHero".into();
    st.map_id = 5; // Đang ở Đảo Kamê (shop/transit), mục tiêu là M10
    st.zone_id = 2;
    st.cx = 300;
    st.cy = 336;
    st.hp = 5000;
    st.hp_max = 5000;
    st.mp = 5000;
    st.mp_max = 5000;

    // Gói cmd=-116 (byte 1) bật can_auto_play -> is_tdlt_active == true
    let mut w = Writer::with_capacity(2);
    w.write_i8(1);
    let _ = handle_packet(&Packet { cmd: -116, data: w.into_bytes() }, &mut st, &world, 1000);
    assert!(st.can_auto_play);
    assert!(st.is_tdlt_active(1500));

    let mut prof = TrainProfile::default();
    prof.farm_map_id = 10;
    prof.train_mode = "tdlt".into();
    let mut fsm = BotFsm::new(prof);
    assert!(fsm.is_using_tdlt(&st, 1500));

    // Lệnh auto switch_zone (zone_id = None) từ QLTK ở map Đảo Kamê M5 PHẢI bị từ chối!
    let mut out = Vec::new();
    fsm.request_switch_zone(None, &[2], &st, 2000, &mut out);
    assert!(out.is_empty(), "must NOT split/switch zone while on transit/shop map M5 != target M10");

    // Tick bình thường tại M5 -> bắt đầu Goback về M10
    fsm.tick(&mut st, &world, &graph, 2100, &mut out);
    assert_eq!(fsm.fsm_state, "NavigateFarm");
    assert_eq!(fsm.nav.target_map, Some(10));
}

#[test]
fn hidden_chay_climbs_m10_multi_tier_ledge_and_attacks() {
    let (world, graph) = seed_combat_world();
    let w = 40usize;
    let h = 20usize;
    let mut tiles = vec![0i32; w * h];
    for x in 0..w {
        tiles[16 * w + x] = 2 | 4096; // y=384 ground
        for y in 17..h {
            tiles[y * w + x] = 4096;
        }
    }
    for x in 18..35 {
        tiles[10 * w + x] = 2; // y=240 upper ledge (>108px above ground)
    }

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "TestHero".into();
    st.map_id = 10;
    st.zone_id = 1;
    st.cx = 160;
    st.cy = 384;
    st.hp = 5000;
    st.hp_max = 5000;
    st.mp = 5000;
    st.mp_max = 5000;
    st.skill_ids = vec![1];
    st.map_grid = Some(Arc::new(MapGrid { tmw: w as u16, tmh: h as u16, maps: vec![0; w * h] }));
    st.tile_types = tiles;
    st.mobs.push(MobState {
        mob_id: 7,
        template_id: 1,
        hp: 1000,
        max_hp: 1000,
        x: 600,
        y: 240,
        x_first: 600,
        y_first: 240,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    let mut prof = TrainProfile::default();
    prof.farm_map_id = 10;
    prof.train_mode = "chay".into();
    let mut fsm = BotFsm::new(prof);

    let mut attacked = false;
    for step in 0..20 {
        let now = 2000 + step * 120;
        let mut out = Vec::new();
        fsm.tick(&mut st, &world, &graph, now, &mut out);
        if out.iter().any(|p| p.cmd == 54) {
            attacked = true;
            break;
        }
    }
    assert!(attacked, "Hidden Chay must climb M10 upper ledge and send cmd=54 attack");
    assert_eq!(fsm.fsm_state, "TrainCombat");
    assert!(fsm.status_text.contains("Up Chay"));
}

#[test]
fn loading_map_clears_back_to_navigate_farm_while_xmap_busy() {
    let (world, graph) = seed_combat_world();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "TestHero".into();
    st.map_id = 9;
    st.zone_id = 0;
    st.cx = 500;
    st.cy = 384;
    st.hp = 5000;
    st.hp_max = 5000;
    st.mp = 5000;
    st.mp_max = 5000;

    let mut prof = TrainProfile::default();
    prof.farm_map_id = 10;
    prof.train_mode = "chay".into();
    let mut fsm = BotFsm::new(prof);

    // 1. Start navigating M9 -> M10
    let mut out = Vec::new();
    fsm.tick(&mut st, &world, &graph, 1000, &mut out);
    assert_eq!(fsm.fsm_state, "NavigateFarm");
    assert!(fsm.nav.is_busy());

    // 2. Map transition to M11 starts -> brief LoadingMap state
    st.is_loading_map = true;
    fsm.tick(&mut st, &world, &graph, 1100, &mut out);
    assert_eq!(fsm.fsm_state, "LoadingMap");

    // 3. M11 finishes loading while nav is still busy (M11 -> M12 -> M13 -> M10)
    st.map_id = 11;
    st.is_loading_map = false;
    st.map_entered_ms = 1200;
    fsm.on_map_loaded(11, 2, 1200);
    fsm.tick(&mut st, &world, &graph, 1600, &mut out);
    assert_eq!(
        fsm.fsm_state, "NavigateFarm",
        "fsm_state must NEVER stay stuck on LoadingMap after map finishes loading"
    );
    assert_eq!(fsm.status_text, "Đi tới Map 10");
}

#[test]
fn reset_point_sliding_window_and_pacer_shield_prevent_long_session_decay() {
    let mut st = SessionState::default();
    st.record_reset_point(10_000);
    assert_eq!(st.reset_point_count, 1);
    assert_eq!(st.recent_reset_point_count, 1);
    assert!(!crate::bot::combat::is_tdlt_blink_paused(st.recent_reset_point_count, st.last_reset_point_ms, 10_500));
    assert!(crate::bot::combat::is_reset_point_settling(st.last_reset_point_ms, 10_200));
    assert!(!crate::bot::combat::is_reset_point_settling(st.last_reset_point_ms, 10_400));

    // Cách nhau 3 phút (>15s): không được tích lũy thành blink_paused!
    st.record_reset_point(190_000);
    assert_eq!(st.reset_point_count, 2);
    assert_eq!(st.recent_reset_point_count, 1);
    assert!(!crate::bot::combat::is_tdlt_blink_paused(st.recent_reset_point_count, st.last_reset_point_ms, 190_500));

    // Dính 2 lần liên tiếp trong <=15s: khóa blink đúng 8s rồi tự nhả
    st.record_reset_point(195_000);
    assert_eq!(st.recent_reset_point_count, 2);
    assert!(crate::bot::combat::is_tdlt_blink_paused(st.recent_reset_point_count, st.last_reset_point_ms, 200_000));
    assert!(!crate::bot::combat::is_tdlt_blink_paused(st.recent_reset_point_count, st.last_reset_point_ms, 203_500));
}

#[test]
fn tdlt_flying_mob_uses_beside_offset_zero_chase_and_hover_keep() {
    let (world, graph) = seed_combat_world();
    {
        let mut m = world.meta.write().unwrap();
        m.mobs.insert(
            9,
            crate::world::shared::MobTemplateMeta {
                id: 9,
                mob_type: 4, // TYPE_BAY (Thằn lằn mẹ / Phi long)
                name: "Thằn lằn mẹ".into(),
                hp: 2000,
            },
        );
    }

    let w = 60usize;
    let h = 20usize;
    let mut tiles = vec![0i32; w * h];
    for x in 0..w {
        tiles[14 * w + x] = 2 | 4096; // floor at y = 336
    }

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "FlyTester".into();
    st.map_id = 27;
    st.zone_id = 2;
    st.map_entered_ms = 1_000;
    st.cx = 300;
    st.cy = 336;
    st.hp = 50_000;
    st.hp_max = 50_000;
    st.mp = 50_000;
    st.mp_max = 50_000;
    st.skill_ids = vec![1];
    st.can_auto_play = true;
    st.map_grid = Some(Arc::new(MapGrid { tmw: w as u16, tmh: h as u16, maps: vec![0; w * h] }));
    st.tile_types = tiles;
    st.mobs.push(MobState {
        mob_id: 7,
        template_id: 9,
        hp: 2000,
        max_hp: 2000,
        x: 900,
        y: 192,
        x_first: 900,
        y_first: 192,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    let mut prof = TrainProfile::default();
    prof.farm_map_id = 27;
    prof.train_mode = "tdlt".into();
    prof.tele_to_mob_tdlt = true;
    prof.attack_pace_mode = "auto".into();
    let mut fsm = BotFsm::new(prof);

    // 1. Khi chiêu đang hồi (last_use = 4900, now = 5000, cd = 328): pre-blink sẵn tới đúng tâm (900, 192) để server ổn định tọa độ trước đòn!
    st.skill_last_use_ms.insert(1, 4900);
    let mut out = Vec::new();
    fsm.tick(&mut st, &world, &graph, 5000, &mut out);
    assert_eq!(st.cx, 900, "Pre-blink must center on flying mob x_first for symmetric patrol reach");
    assert_eq!(st.cy, 192);
    assert!(out.iter().any(|p| p.cmd == -7), "must pre-position via char_move during cooldown");
    assert!(!out.iter().any(|p| p.cmd == 54), "must NOT fire before skill cooldown is ready");

    // 2. Đủ hồi chiêu (now = 5400): đã đứng đúng tâm nên bắn thẳng cmd=54 không cần gửi char_move chung tick!
    out.clear();
    fsm.tick(&mut st, &world, &graph, 5400, &mut out);
    assert_eq!(st.cx, 900);
    assert_eq!(st.cy, 192);
    assert!(!out.iter().any(|p| p.cmd == -7), "no redundant char_move on attack tick");
    assert!(out.iter().any(|p| p.cmd == 54), "must fire attack immediately when ready");

    // 3. Treo lơ lửng tại (900, 192) quá 2.5s (khi quái chưa kịp hồi) -> hoverKeep tự nhích ±4px chống RESET_POINT
    st.mobs[0].is_die = true;
    st.mobs[0].hp = 0;
    st.mobs[0].status = 0;
    out.clear();
    fsm.tick(&mut st, &world, &graph, 5500, &mut out);
    assert_eq!(st.cx, 900);
    out.clear();
    fsm.tick(&mut st, &world, &graph, 8100, &mut out);
    assert_eq!((st.cx - 900).abs(), 4, "hoverKeep must nudge ±4px after 2.5s airborne");
    assert!(out.iter().any(|p| p.cmd == -7));
}

#[test]
fn safe_zone_and_empty_hop_avoid_default_k0_when_other_empty_zones_exist() {
    let mut radar = crate::bot::boss_radar::BossRadar::default();
    let mut st = SessionState::default();
    st.map_id = 27;
    st.zone_id = 3;
    st.zones = vec![
        crate::state::ZoneEntry { zone_id: 0, num_players: 0, max_players: 15 },
        crate::state::ZoneEntry { zone_id: 1, num_players: 0, max_players: 15 },
        crate::state::ZoneEntry { zone_id: 2, num_players: 2, max_players: 15 },
        crate::state::ZoneEntry { zone_id: 3, num_players: 1, max_players: 15 },
    ];
    // K0 và K1 cùng 0 người -> BẮT BUỘC chọn K1, cấm rơi nhầm K0!
    assert_eq!(radar.pick_safe_zone(&st, 1, &[], 10_000), Some(1));
    assert_eq!(
        crate::bot::kilis_zone::pick_empty_hop_zone(&st.zones, 3, &mut radar, 27, &[], 1, 10_000, 0),
        Some(1)
    );

    // Nếu K0 là khu DUY NHẤT 0 người (K1..K3 đều có người) -> vẫn chọn K0 làm fallback hợp lệ
    st.zones[1].num_players = 2;
    assert_eq!(radar.pick_safe_zone(&st, 1, &[], 10_000), Some(0));
}

#[test]
fn wait_mob_never_fabricates_alive_state_and_stuck_mob_blacklists_without_pacer_runaway() {
    let (world, graph) = seed_combat_world();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "WatchdogHero".into();
    st.char_id = 100;
    st.map_id = 27;
    st.zone_id = 2;
    st.map_entered_ms = 1_000;
    st.cx = 804;
    st.cy = 336;
    st.hp = 50_000;
    st.hp_max = 50_000;
    st.mp = 50_000;
    st.mp_max = 50_000;
    st.skill_ids = vec![1];
    st.can_auto_play = true;

    // 1. Đệ tử người khác ($Đệ tử, cid=-55555) phải được tính vào count_other_players, còn NPC sự kiện (-1B) thì bỏ qua
    st.others.push(crate::state::OtherCharState {
        char_id: -1_000_000_152, clan_id: -1, name: "Ông già Nôen 0".into(), gender: 0, type_pk: 0,
        hp: 500_000, max_hp: 500_000, x: 200, y: 336, is_die: false,
    });
    assert_eq!(st.count_other_players(), 0);
    st.others.push(crate::state::OtherCharState {
        char_id: -55_555, clan_id: -1, name: "$Đệ tử".into(), gender: 0, type_pk: 0,
        hp: 50_000, max_hp: 50_000, x: 300, y: 336, is_die: false,
    });
    assert_eq!(st.count_other_players(), 1);
    st.others.clear();

    // 2. Quái chết >16s -> CẤM tự bịa is_die = false!
    st.mobs.push(MobState {
        mob_id: 3, template_id: 1, hp: 0, max_hp: 1500, x: 804, y: 336, x_first: 804, y_first: 336,
        status: 0, level_boss: 0, is_boss: false, is_die: true,
    });
    let mut prof = TrainProfile::default();
    prof.farm_map_id = 27;
    prof.farm_zone_id = 2;
    prof.lock_zone = true;
    prof.train_mode = "tdlt".into();
    prof.tele_to_mob_tdlt = true;
    prof.attack_pace_mode = "auto".into();
    let mut fsm = BotFsm::new(prof);
    let mut out = Vec::new();
    fsm.tick(&mut st, &world, &graph, 5_000, &mut out);
    fsm.tick(&mut st, &world, &graph, 25_000, &mut out);
    assert!(st.mobs[0].is_die, "WaitMob must NEVER fabricate is_die=false on dead mobs");

    // 3. Quái lỗi (mob 3) trượt 3 phát liên tiếp -> blacklist mob 3 trong 10s, chuyển đánh mob 4 ngay & không bơm pacer vượt +20ms!
    st.mobs[0].is_die = false;
    st.mobs[0].hp = 1500;
    st.mobs[0].status = 5;
    st.mobs.push(MobState {
        mob_id: 4, template_id: 1, hp: 1500, max_hp: 1500, x: 636, y: 336, x_first: 636, y_first: 336,
        status: 5, level_boss: 0, is_boss: false, is_die: false,
    });
    let mut t = 30_000i64;
    for _ in 0..8 {
        out.clear();
        fsm.tick(&mut st, &world, &graph, t, &mut out);
        t += 600;
        if fsm.mob_blacklist.contains_key(&3) {
            break;
        }
    }
    assert!(fsm.mob_blacklist.contains_key(&3), "stuck mob 3 must be blacklisted after 3 expired unack shots");
    // Tick ngay sau blacklist phải chuyển đánh mob 4!
    out.clear();
    fsm.tick(&mut st, &world, &graph, t + 10, &mut out);
    assert!(
        st.last_attack_mob_ids.contains(&4),
        "must pivot immediately to mob 4 after blacklisting stuck mob 3, got {:?}",
        st.last_attack_mob_ids
    );
}

#[test]
fn non_tdlt_separates_move_select_skill_and_trips_zero_hit_circuit_breaker() {
    let (world, graph) = seed_combat_world();
    {
        let mut m = world.meta.write().unwrap();
        m.skills.insert(
            2,
            SkillMeta {
                skill_id: 2,
                template_id: 17,
                name: "Liên Hoàn".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 5,
                cooldown_ms: 330,
                damage: 200,
                dx: 140,
                dy: 80,
                max_fight: 5,
            },
        );
    }
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "ChayHero".into();
    st.map_id = 10;
    st.zone_id = 2;
    st.map_entered_ms = 1_000;
    st.cx = 200;
    st.cy = 384;
    st.hp = 50_000;
    st.hp_max = 50_000;
    st.mp = 50_000;
    st.mp_max = 50_000;
    st.skill_ids = vec![2];
    st.mobs = vec![
        MobState { mob_id: 1, template_id: 1, hp: 1000, max_hp: 1000, x: 240, y: 384, x_first: 240, y_first: 384, status: 5, level_boss: 0, is_boss: false, is_die: false },
        MobState { mob_id: 2, template_id: 1, hp: 1000, max_hp: 1000, x: 260, y: 384, x_first: 260, y_first: 384, status: 5, level_boss: 0, is_boss: false, is_die: false },
        MobState { mob_id: 3, template_id: 1, hp: 1000, max_hp: 1000, x: 280, y: 384, x_first: 280, y_first: 384, status: 5, level_boss: 0, is_boss: false, is_die: false },
    ];

    let mut prof = TrainProfile::default();
    prof.farm_map_id = 10;
    prof.farm_zone_id = 2;
    prof.lock_zone = true;
    prof.train_mode = "chay".into();
    prof.attack_skill_mode = "all".into();
    prof.attack_pace_mode = "auto".into();
    let mut fsm = BotFsm::new(prof);

    // Tick 1: select_skill ONLY (no cmd=54 in same tick!)
    let mut out = Vec::new();
    fsm.tick(&mut st, &world, &graph, 5_000, &mut out);
    assert!(out.iter().any(|p| p.cmd == 34), "first tick must send select_skill (cmd=34)");
    assert!(!out.iter().any(|p| p.cmd == 54), "must NOT pack cmd=54 in same tick as select_skill in Up Chay");

    // Tick 2 (+150ms): cmd=54 with strictly 1 mob_id even though Liên Hoàn max_fight=5 and 3 mobs stand nearby!
    out.clear();
    fsm.tick(&mut st, &world, &graph, 5_150, &mut out);
    let atk = out.iter().find(|p| p.cmd == 54).expect("must send cmd=54 after select_skill settle");
    assert_eq!(atk.data.len(), 2, "Up Chay cmd=54 must carry strictly 1 mobId + cdir");
    assert_eq!(st.last_attack_mob_ids.len(), 1);

    // Simulate 0-ACK server across 3 consecutive mobs -> must trip CombatBackoff circuit breaker instead of endless mob-hopping!
    let mut t = 5_600i64;
    let mut tripped = false;
    for _ in 0..45 {
        out.clear();
        fsm.tick(&mut st, &world, &graph, t, &mut out);
        if fsm.fsm_state == "CombatBackoff" {
            tripped = true;
            break;
        }
        t += 500;
    }
    assert!(tripped, "3 consecutive zero-hit mobs MUST trip CombatBackoff circuit breaker");
    assert!(fsm.pacer.dynamic_floor_ms > crate::bot::tuner::INITIAL_SERVER_FLOOR_MS, "breaker must raise dynamic floor");
}

#[test]
fn respawn_clears_mob_blacklist_immediately_and_ttl_is_3500ms() {
    assert_eq!(combat_step::MOB_BLACKLIST_MS, 3_500);
    let (world, graph) = seed_combat_world();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "TestHero".into();
    st.map_id = 10;
    st.zone_id = 2;
    st.cx = 300;
    st.cy = 336;
    st.hp = 5000;
    st.hp_max = 5000;
    st.mp = 5000;
    st.mp_max = 5000;
    st.skill_ids = vec![1];
    st.selected_skill_tpl = 0;
    st.mobs.push(MobState { mob_id: 1, template_id: 1, hp: 1000, max_hp: 1000, x: 310, y: 336, x_first: 310, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false });
    st.mobs.push(MobState { mob_id: 2, template_id: 1, hp: 1000, max_hp: 1000, x: 700, y: 336, x_first: 700, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false });

    let mut prof = TrainProfile::default();
    prof.farm_map_id = 10;
    prof.farm_zone_id = 2;
    prof.lock_zone = true;
    prof.train_mode = "chay".into();
    let mut fsm = BotFsm::new(prof);
    fsm.mob_blacklist.insert(1, 10_000);
    // Simulate cmd=-13 MOB_LIVE respawn on mob 1 -> must immediately unban mob 1 and attack it instead of running to mob 2 at x=700!
    st.respawned_mob_ids.push(1);

    let mut out = Vec::new();
    fsm.tick(&mut st, &world, &graph, 5_000, &mut out);
    assert!(!fsm.mob_blacklist.contains_key(&1), "respawned mob must be removed from blacklist at 0ms");
    assert_eq!(st.last_attack_mob_ids, vec![1], "must immediately target respawned nearby mob 1");
}
