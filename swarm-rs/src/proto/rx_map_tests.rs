use super::*;

fn hex_bytes(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn decodes_live_create_char_legacy_box_and_load_point() {
    let box_raw = hex_bytes(
        "0014000c0000000100000000010e0001\
         ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    );
    let mut rd = Reader::new(&box_raw);
    assert_eq!(rd.read_i8().unwrap(), 0);
    let items = read_item_array(&mut rd).unwrap();
    assert_eq!(items.len(), 20);
    let radar = items[0].as_ref().expect("slot 0 radar");
    assert_eq!(radar.template_id, 12);
    assert_eq!(radar.quantity, 1);
    assert_eq!(radar.options.len(), 1);
    assert_eq!(radar.options[0].id, 14);
    assert_eq!(radar.options[0].param, 1);
    assert_eq!(rd.remaining(), 0);

    let pt_raw = hex_bytes(
        "00000064000000c80000000c00000078000000c800000078000000c805141401\
         0000000c0000000a0000000000000004b00064000000000000",
    );
    let mut prd = Reader::new(&pt_raw);
    let mut st = SessionState::default();
    parse_load_point(&mut prd, &mut st).unwrap();
    assert_eq!(st.hp_goc, 100);
    assert_eq!(st.mp_goc, 200);
    assert_eq!(st.dam_goc, 12);
    assert_eq!(st.hp_max, 120);
    assert_eq!(st.hp, 120);
    assert_eq!(st.mp_max, 200);
    assert_eq!(st.potential, 1200);
}

#[test]
fn mob_packet_self_heals_on_attack_and_respawns_on_minus_13() {
    let mut st = SessionState::default();
    st.mobs.push(MobState {
        mob_id: 0,
        template_id: 39,
        hp: 0,
        max_hp: 50_000,
        x: 500,
        y: 336,
        x_first: 500,
        y_first: 336,
        status: 0,
        level_boss: 0,
        is_boss: false,
        is_die: true,
    });
    let world = SharedWorld::empty();
    let mut rd10 = Reader::new(&[0u8]);
    handle_mob_packet(-10, &mut rd10, &mut st, &world, 1000).unwrap();
    assert!(!st.mobs[0].is_die);
    assert_eq!(st.mobs[0].status, 5);
    assert_eq!(st.mobs[0].hp, 50_000);

    let mut rd12 = Reader::new(&[0u8]);
    handle_mob_packet(-12, &mut rd12, &mut st, &world, 1200).unwrap();
    assert!(st.mobs[0].is_die);
    let mut live_buf = vec![0u8, 1u8, 0u8];
    live_buf.extend_from_slice(&60_000i64.to_be_bytes());
    let mut rd13 = Reader::new(&live_buf);
    handle_mob_packet(-13, &mut rd13, &mut st, &world, 2000).unwrap();
    assert!(!st.mobs[0].is_die);
    assert_eq!(st.mobs[0].hp, 60_000);
    assert_eq!(st.mobs[0].status, 5);
}

#[test]
fn cmd_minus_9_filters_regen_dmg_1_and_1hp_followup_echo_but_counts_real_miss() {
    let mut st = SessionState::default();
    st.mobs.push(MobState {
        mob_id: 0,
        template_id: 16,
        hp: 1_500,
        max_hp: 1_500,
        x: 420,
        y: 336,
        x_first: 400,
        y_first: 336,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });
    st.last_attack_sent_ms = 9_000;
    st.last_attack_mob_ids = vec![0];
    let world = SharedWorld::empty();
    let mk_hit = |hp: i64, dmg: i64| {
        let mut b = vec![0u8];
        b.extend_from_slice(&hp.to_be_bytes());
        b.extend_from_slice(&dmg.to_be_bytes());
        b
    };
    let b1 = mk_hit(1, 1_499);
    handle_mob_packet(-9, &mut Reader::new(&b1), &mut st, &world, 9_200).unwrap();
    assert_eq!(st.analytics.hit_not_dead, 1);
    assert_eq!(st.analytics.miss_hits, 0);
    assert_eq!(st.last_hit_confirm_ms, 9_200);

    let b2 = mk_hit(1, 0);
    handle_mob_packet(-9, &mut Reader::new(&b2), &mut st, &world, 9_501).unwrap();
    assert_eq!(st.analytics.miss_hits, 0);
    assert_eq!(st.last_hit_confirm_ms, 9_200);
    assert_eq!(st.mobs[0].x, 400);

    let b3 = mk_hit(151, 1);
    handle_mob_packet(-9, &mut Reader::new(&b3), &mut st, &world, 9_600).unwrap();
    assert_eq!(st.mobs[0].hp, 151);
    assert_eq!(st.analytics.hit_not_dead, 1);
    assert_eq!(st.last_hit_confirm_ms, 9_200);

    let b4 = mk_hit(151, 0);
    handle_mob_packet(-9, &mut Reader::new(&b4), &mut st, &world, 9_700).unwrap();
    assert_eq!(st.analytics.miss_hits, 1);
    assert_eq!(st.last_hit_confirm_ms, 9_700);
}

#[test]
fn decodes_cmd74_cmd_neg20_gold_delta_and_cmd122_login_wait() {
    let world = SharedWorld::empty();
    if let Ok(mut m) = world.meta.write() {
        m.items.insert(
            190,
            crate::world::shared::ItemTemplateMeta {
                id: 190,
                item_type: 9,
                gender: -1,
                icon_id: 932,
                name: "Vàng".into(),
                str_require: 0,
            },
        );
    }
    let mut st = SessionState::default();
    st.xu = 2_000;
    st.last_attack_sent_ms = 5_000;
    st.last_attack_mob_ids = vec![0];
    st.mobs.push(MobState {
        mob_id: 0,
        template_id: 10,
        hp: 1_000,
        max_hp: 1_000,
        x: 612,
        y: 168,
        x_first: 612,
        y_first: 168,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    // cmd=74 NPC_CHANGE: mob 0 dies & becomes ground item 55
    let mut buf74 = vec![0u8];
    buf74.extend_from_slice(&55i16.to_be_bytes());
    buf74.extend_from_slice(&20i16.to_be_bytes());
    buf74.extend_from_slice(&637i16.to_be_bytes());
    buf74.extend_from_slice(&360i16.to_be_bytes());
    handle_mob_change_drop(&mut Reader::new(&buf74), &mut st, &world, 5_100).unwrap();
    assert!(st.mobs[0].is_die);
    assert_eq!(st.mobs_killed, 1);
    assert_eq!(st.last_hit_confirm_ms, 5_100);
    assert_eq!(st.items.len(), 1);
    assert_eq!(st.items[0].item_map_id, 55);

    // cmd=-20 gold pickup credits st.xu and increments items_picked
    st.items.push(ItemMapState {
        item_map_id: 77,
        template_id: 190,
        x: 637,
        y: 360,
        player_id: -1,
    });
    let mut buf20 = Vec::new();
    buf20.extend_from_slice(&77i16.to_be_bytes());
    buf20.extend_from_slice(&0u16.to_be_bytes());
    buf20.extend_from_slice(&0i16.to_be_bytes());
    buf20.extend_from_slice(&250i16.to_be_bytes());
    handle_my_pick_item(&mut Reader::new(&buf20), &mut st, &world).unwrap();
    assert_eq!(st.xu, 2_250);
    assert_eq!(st.analytics.items_picked, 1);
    assert!(!st.items.iter().any(|i| i.item_map_id == 77));

    // cmd=122 login wait sets login_retry_after_ms without closing socket
    let pkt122 = Packet {
        cmd: 122,
        data: 4i16.to_be_bytes().to_vec(),
    };
    let _ = crate::proto::rx::handle_packet(&pkt122, &mut st, &world, 10_000);
    assert_eq!(st.login_retry_after_ms, 15_200);
    assert!(st.pending_dialog_queue.is_empty());
}
