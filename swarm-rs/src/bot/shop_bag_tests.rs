use super::*;
use crate::proto::codec::{Packet, Writer};
use crate::proto::rx::handle_packet;
use crate::state::{ItemOption, ItemSlot};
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
    assert!(out.is_empty(), "must ignore unsolicited cmd=-43 without pending_drop_slot");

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
