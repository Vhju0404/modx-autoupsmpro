use super::*;
use crate::bot::profile::{ITEM_PORATA_1, ITEM_PORATA_3};
use crate::proto::codec::{Packet, Writer};
use crate::proto::rx::handle_packet;
use crate::state::{ItemOption, ItemSlot, NpcState, ShopItemEntry};
use crate::world::shared::ItemTemplateMeta;
use std::path::Path;

#[test]
fn potential_upgrade_batching() {
    assert_eq!(ShopBagRunner::decide_potential("balanced", 80_000_000, 1000, 50_000, 2000, 0, 0, 0), Some((0, 100)));
    assert_eq!(ShopBagRunner::decide_potential("sd_first", 5_000_000, 50_000, 50_000, 2000, 0, 0, 0), Some((2, 10)));
    assert_eq!(ShopBagRunner::decide_potential("custom", 5_000_000, 200_000, 200_000, 10_000, 100_000, 100_000, 5000), None);
}

#[test]
fn porata_fusion_picks_highest_tier_and_guards_against_unfuse() {
    let world = SharedWorld::load(Path::new("."));
    let mut st = SessionState::default();
    st.char_id = 777;
    st.map_entered_ms = 1000;
    st.is_fused = false;
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: ITEM_PORATA_1, quantity: 1, options: vec![] }),
        Some(ItemSlot { index_ui: 1, template_id: ITEM_PORATA_3, quantity: 1, options: vec![] }),
    ];
    let mut p = TrainProfile::default();
    p.auto_fusion_porata = true;
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();

    runner.tick_passive(&mut st, &p, &world, 2000, &mut out);
    assert!(out.is_empty());

    runner.tick_passive(&mut st, &p, &world, 3000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data, vec![0, 1, 1]);

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 10_000, &mut out);
    assert!(out.is_empty());

    let mut w = Writer::with_capacity(8);
    w.write_i8(4);
    w.write_i32(777);
    let replies = handle_packet(&Packet { cmd: 125, data: w.into_bytes() }, &mut st, &world, 11_000);
    assert!(st.is_fused);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].cmd, 125);
    assert_eq!(replies[0].data, vec![4]);

    runner.tick_passive(&mut st, &p, &world, 30_000, &mut out);
    assert!(out.is_empty());

    let mut w2 = Writer::with_capacity(8);
    w2.write_i8(1);
    w2.write_i32(777);
    let _ = handle_packet(&Packet { cmd: 125, data: w2.into_bytes() }, &mut st, &world, 31_000);
    assert!(!st.is_fused);
    runner.tick_passive(&mut st, &p, &world, 32_000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);
}

#[test]
fn auto_drop_protects_valuables_and_completes_cmd_minus_43_confirm() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(0, ItemTemplateMeta { id: 0, item_type: 0, gender: 0, name: "Ao".into(), str_require: 0, icon_id: 1 });
        m.items.insert(225, ItemTemplateMeta { id: 225, item_type: 27, gender: 3, name: "Manh".into(), str_require: 0, icon_id: 2 });
    }
    let mut st = SessionState::default();
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: ITEM_GOLD_BAR, quantity: 5, options: vec![] }),
        Some(ItemSlot { index_ui: 1, template_id: 0, quantity: 1, options: vec![ItemOption { id: 127, param: 0 }] }),
        Some(ItemSlot { index_ui: 2, template_id: 225, quantity: 3, options: vec![] }),
    ];
    let mut p = TrainProfile::default();
    p.auto_drop_items = true;
    p.drop_item_ids = vec![ITEM_GOLD_BAR, 0, 225];
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();

    st.pending_drop_confirm = Some((1, 0, 2));
    runner.tick_passive(&mut st, &p, &world, 1500, &mut out);
    assert!(out.is_empty(), "must ignore unsolicited cmd=-43 where=0");
    st.pending_drop_confirm = Some((1, 1, 2));
    runner.tick_passive(&mut st, &p, &world, 1600, &mut out);
    assert!(out.is_empty(), "must ignore unsolicited cmd=-43 without pending_drop");

    runner.tick_passive(&mut st, &p, &world, 2000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data, vec![1, 1, 2]);

    let mut w = Writer::with_capacity(16);
    w.write_i8(1);
    w.write_i8(1);
    w.write_i8(2);
    w.write_utf("Ban co muon vut?");
    let _ = handle_packet(&Packet { cmd: -43, data: w.into_bytes() }, &mut st, &world, 2100);
    assert_eq!(st.pending_drop_confirm, Some((1, 1, 2)));

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 2200, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data, vec![2, 1, 2]);
}

#[test]
fn auto_use_items_respects_buff_icon_and_interval() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(381, ItemTemplateMeta { id: 381, item_type: 29, gender: 3, name: "Cuong No".into(), str_require: 0, icon_id: 2754 });
        m.items.insert(999, ItemTemplateMeta { id: 999, item_type: 27, gender: 3, name: "NoIcon".into(), str_require: 0, icon_id: -1 });
    }
    let mut st = SessionState::default();
    st.map_entered_ms = 1000;
    st.bag = vec![
        Some(ItemSlot { index_ui: 0, template_id: ITEM_PORATA_1, quantity: 1, options: vec![] }),
        Some(ItemSlot { index_ui: 1, template_id: 381, quantity: 5, options: vec![] }),
        Some(ItemSlot { index_ui: 2, template_id: 999, quantity: 5, options: vec![] }),
    ];
    let mut p = TrainProfile::default();
    p.auto_use_items = true;
    p.use_item_ids = vec![ITEM_PORATA_1, 381, 999];
    p.use_item_interval_sec = 30;
    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();

    runner.tick_passive(&mut st, &p, &world, 3000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);

    st.item_times.insert(2754, 60_000);
    out.clear();
    runner.tick_passive(&mut st, &p, &world, 4000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 2]);

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 20_000, &mut out);
    assert!(out.is_empty());

    runner.tick_passive(&mut st, &p, &world, 34_500, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 2]);

    out.clear();
    runner.tick_passive(&mut st, &p, &world, 61_000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);

    p.use_item_interval_sec = 600;
    out.clear();
    runner.tick_passive(&mut st, &p, &world, 70_000, &mut out);
    assert!(out.is_empty());
    runner.tick_passive(&mut st, &p, &world, 76_500, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data, vec![0, 1, 1]);
}

#[test]
fn tdlt_zero_minutes_triggers_buy_even_when_bag_full_and_uses_hong_ngoc() {
    let world = SharedWorld::load(Path::new("."));
    let mut st = SessionState::default();
    st.map_id = SANTA_MAP_ID;
    st.luong = 0;
    st.luong_khoa = 15; // Hồng Ngọc only
    // Full bag containing #521 with 0 minutes left
    st.bag = vec![Some(ItemSlot {
        index_ui: 0,
        template_id: ITEM_TDLT,
        quantity: 1,
        options: vec![ItemOption { id: 9, param: 0 }],
    })];
    st.shop_items = vec![
        ShopItemEntry { tab: 0, template_id: ITEM_TDLT, buy_coin: 0, buy_gold: 1, is_buy_spec: false, icon_spec: 0, buy_spec: 0, options: vec![] },
        ShopItemEntry { tab: 1, template_id: ITEM_TDLT, buy_coin: 0, buy_gold: 0, is_buy_spec: true, icon_spec: 7743, buy_spec: 1, options: vec![] },
    ];
    let mut p = TrainProfile::default();
    p.train_mode = "tdlt".into();
    p.use_tdlt_if_have = true;
    p.auto_buy_tdlt = true;

    let mut runner = ShopBagRunner::default();
    let mut out = Vec::new();
    // 0-minute #521 MUST trigger BuyTdlt (not loop use_item) even with 0 free bag slots!
    assert_eq!(runner.detect_task(&st, &p, &world, false, 5000, &mut out), BagShopTask::BuyTdlt);
    assert!(out.is_empty());

    // Step BuyTdlt at Santa shop -> MUST send buyType=3 (Hồng Ngọc)
    st.shop_open = true;
    let mut nav = Navigator::default();
    let (done1, _) = runner.step_task(BagShopTask::BuyTdlt, &mut st, &p, &world, &mut nav, 6000, &mut out);
    assert!(!done1);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, 6);
    assert_eq!(out[0].data[0], 3, "Hồng Ngọc-only acc must buy with buyType=3");

    // Server updates #521 option from 0 -> 30 minutes -> bot uses item and completes BuyTdlt
    out.clear();
    st.bag[0] = Some(ItemSlot {
        index_ui: 0,
        template_id: ITEM_TDLT,
        quantity: 1,
        options: vec![ItemOption { id: 9, param: 30 }],
    });
    let (done2, _) = runner.step_task(BagShopTask::BuyTdlt, &mut st, &p, &world, &mut nav, 6800, &mut out);
    assert!(done2);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
}

#[test]
fn tdlt_buy_retries_alternate_currency_on_insufficient_gems_and_approaches_santa_bounded() {
    let world = SharedWorld::load(Path::new("."));
    let mut st = SessionState::default();
    st.map_id = SANTA_MAP_ID;
    st.cx = 80;
    st.cy = 336;
    st.luong = 2;
    st.luong_khoa = 20;
    st.bag = vec![None, None];
    st.npcs.push(NpcState { template_id: SANTA_NPC_ID, status: 1, x: 520, y: 336 });
    let mut p = TrainProfile::default();
    p.train_mode = "tdlt".into();
    p.auto_buy_tdlt = true;

    let mut runner = ShopBagRunner::default();
    let mut nav = Navigator::default();
    let mut out = Vec::new();
    // Approach Santa must step <= 96px (no raw 440px teleport causing RESET_POINT)
    let (done0, _) = runner.step_task(BagShopTask::BuyTdlt, &mut st, &p, &world, &mut nav, 1000, &mut out);
    assert!(!done0);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -7);
    assert!((st.cx - 80).abs() <= 96, "Santa approach must be bounded <= 96px, got cx={}", st.cx);

    // Open shop with gold-first entry -> first buys buyType=1; server says "Không đủ ngọc" -> retries buyType=3
    st.shop_open = true;
    st.shop_items = vec![
        ShopItemEntry { tab: 0, template_id: ITEM_TDLT, buy_coin: 0, buy_gold: 1, is_buy_spec: false, icon_spec: 0, buy_spec: 0, options: vec![] },
    ];
    out.clear();
    let (done1, _) = runner.step_task(BagShopTask::BuyTdlt, &mut st, &p, &world, &mut nav, 2000, &mut out);
    assert!(!done1);
    assert_eq!(out[0].data[0], 1);

    runner.on_server_text("Bạn không đủ ngọc để mua vật phẩm này", &st, 2200);
    out.clear();
    let (done2, _) = runner.step_task(BagShopTask::BuyTdlt, &mut st, &p, &world, &mut nav, 3000, &mut out);
    assert!(!done2);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, 6);
    assert_eq!(out[0].data[0], 3, "must retry alternate buyType=3 before 30m backoff");
}

#[test]
fn stuck_trash_and_full_chest_timeout_releases_goback() {
    let world = SharedWorld::load(Path::new("."));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(10, ItemTemplateMeta { id: 10, item_type: 0, gender: 0, name: "Ao Vai".into(), str_require: 0, icon_id: 1 });
    }
    let mut st = SessionState::default();
    st.map_id = SANTA_MAP_ID;
    st.shop_open = true;
    st.bag = vec![Some(ItemSlot { index_ui: 0, template_id: 10, quantity: 1, options: vec![] })];
    let mut p = TrainProfile::default();
    p.auto_sell_trash = true;
    let mut runner = ShopBagRunner::default();
    let mut nav = Navigator::default();
    let mut out = Vec::new();

    // 3 failed sell attempts on unchanged slot 0 -> blacklists slot 0 -> releases SellTrash cleanly
    for i in 0..4 {
        let _ = runner.step_task(BagShopTask::SellTrash, &mut st, &p, &world, &mut nav, 1000 + i * 700, &mut out);
    }
    let (done, _) = runner.step_task(BagShopTask::SellTrash, &mut st, &p, &world, &mut nav, 5000, &mut out);
    assert!(done, "unsellable trash slot must blacklist and release task so acc can goback");
}
