use super::*;

#[test]
fn cooldown_matches_mod_pc_safe_and_turbo_with_415ms_floor() {
    assert_eq!(compute_skill_cooldown_ms(0, 300, "safe_pc"), 415);
    assert_eq!(compute_skill_cooldown_ms(1, 1000, "safe_pc"), 1200);
    assert_eq!(compute_skill_cooldown_ms(7, 5000, "safe_pc"), 5500);
    assert_eq!(compute_skill_cooldown_ms(0, 300, "turbo"), 415);
    assert_eq!(compute_skill_cooldown_ms(17, 330, "auto"), 415);
}

#[test]
fn non_tdlt_fire_fast_attack_always_sends_single_mob_id() {
    let mut st = SessionState::default();
    st.cx = 300;
    st.cy = 336;
    st.selected_skill_tpl = 17;
    let sk = SkillMeta {
        skill_id: 10,
        template_id: 17,
        name: "Liên Hoàn".into(),
        skill_type: 1,
        mana_use_type: 0,
        mana_use: 10,
        cooldown_ms: 330,
        damage: 100,
        dx: 140,
        dy: 80,
        max_fight: 5,
    };
    let m0 = MobState { mob_id: 1, template_id: 1, hp: 1000, max_hp: 1000, x: 320, y: 336, x_first: 320, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m1 = MobState { mob_id: 2, template_id: 1, hp: 1000, max_hp: 1000, x: 340, y: 336, x_first: 340, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m2 = MobState { mob_id: 3, template_id: 1, hp: 1000, max_hp: 1000, x: 360, y: 336, x_first: 360, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let valid = [&m0, &m1, &m2];

    // Non-TĐLT -> STRICTLY 1 mob_id in cmd 54!
    let mut out = Vec::new();
    fire_fast_attack(&mut st, &sk, &m0, &valid, false, false, 5_000, &mut out);
    assert_eq!(st.last_attack_mob_ids, vec![1], "non-TDLT must send strictly 1 mobId");
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, 54);
    assert_eq!(out[0].data.len(), 2, "cmd 54 non-TDLT payload = [mobId, cdir]");

    // TĐLT ON -> AoE up to max_fight still allowed cleanly!
    out.clear();
    fire_fast_attack(&mut st, &sk, &m0, &valid, true, true, 5_500, &mut out);
    assert_eq!(st.last_attack_mob_ids, vec![1, 2, 3], "TDLT wide keeps AoE targets");
}

#[test]
fn mob_kind_filter_distinguishes_fly_and_ground() {
    assert!(is_fly_mob_type(4));
    assert!(is_fly_mob_type(5));
    assert!(!is_fly_mob_type(1));
    assert!(matches_mob_kind(4, "fly"));
    assert!(!matches_mob_kind(1, "fly"));
    assert!(matches_mob_kind(1, "ground"));
    assert!(!matches_mob_kind(5, "ground"));
    assert!(matches_mob_kind(4, "all"));
    assert!(matches_mob_kind(1, "all"));
}

#[test]
fn pick_best_mob_prefers_in_range_then_nearest_alive_without_skipping_close_mob() {
    let mut st = SessionState::default();
    st.cx = 100;
    st.cy = 360;
    // Case 1: Solo TĐLT Blink with two distant options at similar range -> picks denser cluster
    let m_far_solo = MobState { mob_id: 1, template_id: 1, hp: 1000, max_hp: 1000, x: 420, y: 360, x_first: 420, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m_cluster_a = MobState { mob_id: 2, template_id: 1, hp: 1000, max_hp: 1000, x: 520, y: 360, x_first: 520, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m_cluster_b = MobState { mob_id: 3, template_id: 1, hp: 1000, max_hp: 1000, x: 550, y: 360, x_first: 550, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m_cluster_c = MobState { mob_id: 4, template_id: 1, hp: 1000, max_hp: 1000, x: 580, y: 360, x_first: 580, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let list = [&m_far_solo, &m_cluster_a, &m_cluster_b, &m_cluster_c];
    let picked = pick_best_mob(&st, &list, 140, 100, true).unwrap();
    assert!(matches!(picked.mob_id, 2 | 3 | 4), "solo TDLT picks nearby denser cluster");

    // Case 2: Up Chay (non-TĐLT) MUST pick nearest alive mob (x=420) instead of running past to x=520 cluster
    let picked_chay = pick_best_mob(&st, &list, 140, 100, false).unwrap();
    assert_eq!(picked_chay.mob_id, 1, "Up Chay must hit nearest alive mob without skipping");

    // Case 3: Close alive mob at x=200 (100px away) must NEVER be skipped even in solo TĐLT for a far cluster at x=520
    let m_close = MobState { mob_id: 6, template_id: 1, hp: 1000, max_hp: 1000, x: 200, y: 360, x_first: 200, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let list_close = [&m_close, &m_cluster_a, &m_cluster_b, &m_cluster_c];
    let picked_close = pick_best_mob(&st, &list_close, 60, 60, true).unwrap();
    assert_eq!(picked_close.mob_id, 6, "must never skip close alive mob for distant cluster");

    // Case 4: With a rival player in zone, even TĐLT Blink strictly prioritizes nearest alive mob to block KS
    st.char_id = 1;
    st.others.push(crate::state::OtherCharState {
        char_id: 2, clan_id: -1, name: "Rival".into(), gender: 0, type_pk: 0, hp: 1000, max_hp: 1000, x: 300, y: 360, is_die: false,
    });
    let picked_rival = pick_best_mob(&st, &list, 140, 100, true).unwrap();
    assert_eq!(picked_rival.mob_id, 1, "with rival in zone, must claim nearest alive mob first");

    // Case 5: In-range alive mob always wins immediately (0 movement)
    let m_near = MobState { mob_id: 5, template_id: 1, hp: 500, max_hp: 1000, x: 150, y: 360, x_first: 150, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let list2 = [&m_far_solo, &m_cluster_a, &m_cluster_b, &m_cluster_c, &m_near];
    let picked2 = pick_best_mob(&st, &list2, 140, 100, true).unwrap();
    assert_eq!(picked2.mob_id, 5);
}

#[test]
fn ks_gold_hp_threshold_and_rival_gating_rules() {
    assert!(is_mob_above_ks_threshold(1000, 1000, 50));
    assert!(is_mob_above_ks_threshold(500, 1000, 50));
    assert!(!is_mob_above_ks_threshold(499, 1000, 50));
    assert!(is_mob_above_ks_threshold(1, 1000, 0));

    let mut st = SessionState::default();
    st.char_id = 123;
    st.cx = 100;
    st.cy = 360;
    let m_low = MobState { mob_id: 1, template_id: 1, hp: 400, max_hp: 1000, x: 110, y: 360, x_first: 110, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m_half = MobState { mob_id: 2, template_id: 1, hp: 520, max_hp: 1000, x: 115, y: 360, x_first: 115, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let m_fresh = MobState { mob_id: 3, template_id: 1, hp: 1000, max_hp: 1000, x: 130, y: 360, x_first: 130, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let all = [&m_low, &m_half, &m_fresh];

    st.others.push(crate::state::OtherCharState {
        char_id: 456, clan_id: -1, name: "Rival".into(), gender: 0, type_pk: 0, hp: 10_000, max_hp: 10_000, x: 200, y: 360, is_die: false,
    });
    let (p_afk, pool_afk, ks_afk) = select_combat_target(&st, &all, 100, 100, true, 50, 5000).unwrap();
    assert!(!ks_afk);
    assert_eq!(pool_afk.len(), 3);
    assert!(matches!(p_afk.mob_id, 1 | 2));

    st.rival_attack_until_ms = 5000 + RIVAL_ATTACK_WINDOW_MS;
    let (p_ks, pool_ks, ks_on) = select_combat_target(&st, &all, 100, 100, true, 50, 6000).unwrap();
    assert!(ks_on);
    assert_eq!(pool_ks.len(), 2);
    assert!(!pool_ks.iter().any(|m| m.mob_id == 1));
    assert_eq!(p_ks.mob_id, 3);

    let m_low2 = MobState { mob_id: 4, template_id: 1, hp: 200, max_hp: 1000, x: 200, y: 360, x_first: 200, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
    let only_low = [&m_low, &m_low2];
    let (p_fb, _, ks_fb) = select_combat_target(&st, &only_low, 100, 100, true, 50, 6000).unwrap();
    assert!(ks_fb);
    assert_eq!(p_fb.mob_id, 4);
}

#[test]
fn step_move_bounded_climbs_multi_tier_m10_ledge_without_y_trap() {
    use crate::world::shared::MapGrid;
    let w = 40usize;
    let h = 20usize;
    let mut tiles = vec![0i32; w * h];
    for x in 0..w {
        tiles[16 * w + x] = 2 | 4096;
        for y in 17..h {
            tiles[y * w + x] = 4096;
        }
    }
    for x in 18..35 {
        tiles[10 * w + x] = 2;
    }
    let mut st = SessionState::default();
    st.map_id = 10;
    st.cx = 200;
    st.cy = 384;
    st.map_grid = Some(Arc::new(MapGrid { tmw: w as u16, tmh: h as u16, maps: vec![0; w * h] }));
    st.tile_types = tiles;

    let mut last_move = 0i64;
    let mut out = Vec::new();
    for step in 0..12 {
        let now = 1000 + step * 110;
        step_move_bounded(&mut st, &mut last_move, 600, 240, 108, true, now, &mut out);
        if (st.cx - 600).abs() <= 48 && (st.cy - 240).abs() <= 48 {
            break;
        }
    }
    assert!(
        (st.cx - 600).abs() <= 48 && (st.cy - 240).abs() <= 48,
        "Up Chay must climb >108px ledge cleanly without Y-trap, ended at ({},{})",
        st.cx, st.cy
    );
}
