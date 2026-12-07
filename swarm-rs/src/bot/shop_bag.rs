use std::collections::HashMap;
use std::sync::Arc;

use crate::bot::combat::{is_skh_slot, item_star_count};
use crate::bot::goback::GobackState;
use crate::bot::profile::{
    TrainProfile, ITEM_GOLD_BAR, ITEM_NHO_TIM, ITEM_NHO_XANH, ITEM_PORATA_1, ITEM_PORATA_2,
    ITEM_PORATA_3, ITEM_TDLT,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

pub const SANTA_MAP_ID: u16 = 5;
pub const SANTA_NPC_ID: i8 = 39;
pub const BA_HAT_MIT_NPC_ID: i8 = 21;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BagShopTask {
    None,
    BuyTdlt,
    BuyCharm,
    BuyGoldBar,
    StoreHomeChest,
    SellTrash,
}

#[derive(Default)]
pub struct ShopBagRunner {
    last_grape_ms: i64,
    last_clan_ask_ms: i64,
    last_harvest_ms: i64,
    last_potential_ms: i64,
    last_shop_act_ms: i64,
    last_charm_bought_ms: i64,
    last_tdlt_fail_ms: i64,
    last_fusion_use_ms: i64,
    last_drop_ms: i64,
    pending_drop_slot: Option<(i8, i64)>,
    last_auto_use_global_ms: i64,
    last_use_item_ms: HashMap<i16, i64>,
    known_buff_icon: HashMap<i16, bool>,
    charm_cursor: usize,
}

impl ShopBagRunner {
    pub fn ba_hat_mit_map(gender: i8) -> u16 {
        42 + (gender.clamp(0, 2) as u16)
    }

    pub fn decide_potential(
        mode: &str,
        potential: i64,
        hp_goc: i32,
        mp_goc: i32,
        dam_goc: i32,
        t_hp: i64,
        t_ki: i64,
        t_sd: i64,
    ) -> Option<(i8, i16)> {
        if potential < 50_000 {
            return None;
        }
        let stat = match mode {
            "sd_first" => 2i8,
            "hp_ki_first" => if hp_goc <= mp_goc { 0 } else { 1 },
            "custom" => {
                if t_sd > 0 && (dam_goc as i64) < t_sd { 2 }
                else if t_hp > 0 && (hp_goc as i64) < t_hp { 0 }
                else if t_ki > 0 && (mp_goc as i64) < t_ki { 1 }
                else { return None; }
            }
            _ => {
                if (hp_goc as i64) < (dam_goc as i64) * 20 { 0 }
                else if (mp_goc as i64) < (dam_goc as i64) * 20 { 1 }
                else { 2 }
            }
        };
        let batch = if potential >= 50_000_000 { 100 } else if potential >= 2_000_000 { 10 } else { 1 };
        Some((stat, batch))
    }

    pub fn tick_passive(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        if st.is_die {
            return;
        }
        // 1. Ăn Nho khi thể lực thấp
        if p.auto_eat_grape && st.max_stamina > 0 && now_ms - self.last_grape_ms >= 3000 {
            if st.stamina_percent() <= p.eat_grape_stamina_pct {
                if let Some(slot) = pick_grape_slot(st, &p.grape_preference) {
                    self.last_grape_ms = now_ms;
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                }
            }
        }
        // 2. Xin đậu bang khi cạn đậu
        if p.auto_ask_clan_bean && st.has_clan() && !st.has_bean_in_bag() && now_ms - self.last_clan_ask_ms >= 305_000 {
            self.last_clan_ask_ms = now_ms;
            out_pkts.push(tx::clan_ask_bean());
        }
        // 3. Thu hoạch cây đậu ở nhà
        if p.auto_harvest_pea
            && st.map_id == GobackState::home_map_for_gender(st.gender)
            && st.magic_tree.present
            && st.magic_tree.curr_peas > 0
            && now_ms - self.last_harvest_ms >= 2500
        {
            self.last_harvest_ms = now_ms;
            out_pkts.push(tx::magic_tree(1));
        }
        // 4. Tự cộng Tiềm Năng
        if p.auto_up_potential && now_ms - self.last_potential_ms >= 1600 {
            if let Some((stat, batch)) = Self::decide_potential(
                &p.potential_mode,
                st.potential,
                st.hp_goc,
                st.mp_goc,
                st.dam_goc,
                p.target_hp,
                p.target_ki,
                p.target_sd,
            ) {
                self.last_potential_ms = now_ms;
                out_pkts.push(tx::up_potential(stat, batch));
            }
        }
        // 5. Auto Hợp Thể Bông Tai Porata (1884 -> 921 -> 454): chỉ bấm khi !is_fused + giãn >= 13s chống tách ngược
        if p.auto_fusion_porata
            && !st.is_fused
            && st.map_entered_ms > 0
            && now_ms - st.map_entered_ms >= 1500
            && (self.last_fusion_use_ms == 0 || now_ms - self.last_fusion_use_ms >= 13_000)
        {
            if let Some(slot) = pick_porata_slot(st) {
                self.last_fusion_use_ms = now_ms;
                out_pkts.push(tx::use_item(0, 1, slot, -1));
            }
        }
        // 6. Auto Vứt Item theo ID ngay tại bãi (cmd=-43 bước 1 xin vứt -> bước 2 xác nhận có khóa slot + thời gian + kiểm lại item)
        if let Some((_, sent_ms)) = self.pending_drop_slot {
            if now_ms - sent_ms > 4000 {
                self.pending_drop_slot = None;
            }
        }
        if let Some((act, wh, idx)) = st.pending_drop_confirm.take() {
            if p.auto_drop_items && wh == 1 && (act == 0 || act == 1) {
                if let Some((exp_slot, sent_ms)) = self.pending_drop_slot {
                    if exp_slot == idx && now_ms - sent_ms <= 4000 && is_slot_allowed_to_drop(st, idx, p, world) {
                        self.pending_drop_slot = None;
                        self.last_drop_ms = now_ms;
                        let confirm_type = if act != 0 { 2 } else { 3 };
                        out_pkts.push(tx::use_item(confirm_type, wh, idx, -1));
                    }
                }
            }
        } else if p.auto_drop_items && !p.drop_item_ids.is_empty() && self.pending_drop_slot.is_none() && now_ms - self.last_drop_ms >= 750 {
            if let Some(slot) = find_droppable_slot(st, p, world) {
                self.pending_drop_slot = Some((slot, now_ms));
                self.last_drop_ms = now_ms;
                out_pkts.push(tx::use_item(1, 1, slot, -1));
            }
        }
        // 7. Auto Sử Dụng Item theo ID (nhận biết icon buff trong item_times + retry 15s nếu gói rớt + chu kỳ dự phòng)
        if p.auto_use_items
            && !p.use_item_ids.is_empty()
            && st.map_entered_ms > 0
            && now_ms - st.map_entered_ms >= 1500
            && (self.last_auto_use_global_ms == 0 || now_ms - self.last_auto_use_global_ms >= 850)
        {
            let interval_ms = (p.use_item_interval_sec.clamp(5, 7200) as i64) * 1000;
            for &tpl_id in &p.use_item_ids {
                if is_porata_id(tpl_id) {
                    continue;
                }
                let Some(slot) = find_bag_slot(st, tpl_id) else {
                    continue;
                };
                let icon_id = world.item_icon_id(tpl_id);
                let buff_active = icon_id > 0
                    && st.item_times.get(&icon_id).map(|&exp| exp > now_ms).unwrap_or(false);
                if buff_active {
                    self.known_buff_icon.insert(tpl_id, true);
                    continue;
                }
                let last_used = self.last_use_item_ms.get(&tpl_id).copied().unwrap_or(0);
                let known_buff = self.known_buff_icon.get(&tpl_id).copied().unwrap_or(false);
                let due = if last_used == 0 {
                    true
                } else if known_buff {
                    now_ms - last_used >= 15_000
                } else {
                    now_ms - last_used >= interval_ms
                };
                if due {
                    self.last_use_item_ms.insert(tpl_id, now_ms);
                    self.last_auto_use_global_ms = now_ms;
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                    break;
                }
            }
        }
    }

    pub fn detect_task(
        &mut self,
        st: &SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        tdlt_active: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> BagShopTask {
        if p.train_mode == "tdlt" && !tdlt_active {
            if let Some(slot) = find_bag_slot(st, p.tdlt_item_id) {
                out_pkts.push(tx::use_item(0, 1, slot, -1));
                return BagShopTask::None;
            }
            if p.auto_buy_tdlt && now_ms - self.last_tdlt_fail_ms >= 60_000 && (st.luong >= 1 || st.luong_khoa >= 1) {
                return BagShopTask::BuyTdlt;
            }
        }
        if p.auto_buy_gold_bar && st.xu >= p.gold_bar_threshold && st.free_bag_slots() > 0 {
            return BagShopTask::BuyGoldBar;
        }
        if p.auto_buy_charm
            && !p.charm_item_ids.is_empty()
            && (st.luong >= 2 || st.luong_khoa >= 2)
            && now_ms - self.last_charm_bought_ms >= 3_500_000
        {
            return BagShopTask::BuyCharm;
        }
        if p.auto_store_house && st.free_bag_slots() <= 2 && find_storable_slot(st, p).is_some() {
            return BagShopTask::StoreHomeChest;
        }
        if p.auto_sell_trash && st.free_bag_slots() <= 2 && find_trash_slot(st, p, world).is_some() {
            return BagShopTask::SellTrash;
        }
        BagShopTask::None
    }

    pub fn step_task(
        &mut self,
        task: BagShopTask,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        match task {
            BagShopTask::None => (true, String::new()),
            BagShopTask::BuyTdlt => self.step_santa_buy(st, nav, p.tdlt_item_id, true, now_ms, out_pkts),
            BagShopTask::BuyGoldBar => {
                if st.xu < p.gold_bar_threshold {
                    st.shop_open = false;
                    return (true, "Đã mua Thỏi Vàng".into());
                }
                self.step_santa_buy(st, nav, ITEM_GOLD_BAR, false, now_ms, out_pkts)
            }
            BagShopTask::BuyCharm => self.step_buy_charm(st, p, nav, now_ms, out_pkts),
            BagShopTask::StoreHomeChest => self.step_store_home(st, p, nav, now_ms, out_pkts),
            BagShopTask::SellTrash => self.step_sell_trash(st, p, world, nav, now_ms, out_pkts),
        }
    }

    fn step_santa_buy(
        &mut self,
        st: &mut SessionState,
        nav: &mut Navigator,
        item_id: i16,
        use_after: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = if item_id == ITEM_TDLT { "Mua TĐLT" } else { "Mua Thỏi Vàng" }.to_string();
        if st.map_id != SANTA_MAP_ID {
            st.shop_open = false;
            nav.goto(SANTA_MAP_ID, st.map_id);
            return (false, format!("Đi Santa ({})", lbl));
        }
        if now_ms - self.last_shop_act_ms < 650 {
            return (false, lbl);
        }
        if st.shop_open {
            self.last_shop_act_ms = now_ms;
            out_pkts.push(tx::buy_item(3, item_id, 1));
            if use_after {
                if let Some(slot) = find_bag_slot(st, item_id) {
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                } else {
                    self.last_tdlt_fail_ms = now_ms;
                }
                st.shop_open = false;
                return (true, lbl);
            }
            return (false, lbl);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            let idx = find_menu_idx(&menu.options, &["cua hang", "shop", "mua"]).unwrap_or(0);
            out_pkts.push(tx::confirm_menu(menu.npc_id, idx as i8));
            return (false, lbl);
        }
        if let Some(npc) = st.npcs.iter().find(|n| n.template_id == SANTA_NPC_ID) {
            if (st.cx - npc.x).abs() > 60 {
                st.cx = npc.x;
                st.cy = npc.y;
                out_pkts.push(tx::char_move(false, st.cx, Some(st.cy)));
            } else {
                self.last_shop_act_ms = now_ms;
                st.last_opened_npc_id = SANTA_NPC_ID as i16;
                out_pkts.push(tx::open_menu(SANTA_NPC_ID as i16));
            }
        }
        (false, lbl)
    }

    fn step_buy_charm(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = format!("Mua Bùa ({})", p.charm_duration);
        let map = Self::ba_hat_mit_map(st.gender);
        if st.map_id != map {
            st.shop_open = false;
            nav.goto(map, st.map_id);
            return (false, lbl);
        }
        if now_ms - self.last_shop_act_ms < 650 {
            return (false, lbl);
        }
        if st.shop_open {
            if self.charm_cursor >= p.charm_item_ids.len() {
                self.charm_cursor = 0;
                self.last_charm_bought_ms = now_ms;
                st.shop_open = false;
                return (true, lbl);
            }
            let cid = p.charm_item_ids[self.charm_cursor];
            self.charm_cursor += 1;
            self.last_shop_act_ms = now_ms;
            out_pkts.push(tx::buy_item(3, cid, 1));
            return (false, lbl);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            let dur_hint = match p.charm_duration.as_str() {
                "8h" => "8 gio",
                "1m" => "1 thang",
                _ => "1 gio",
            };
            let idx = find_menu_idx(&menu.options, &["cua hang bua", "bua", dur_hint]).unwrap_or(0);
            out_pkts.push(tx::confirm_menu(menu.npc_id, idx as i8));
            return (false, lbl);
        }
        if let Some(npc) = st.npcs.iter().find(|n| n.template_id == BA_HAT_MIT_NPC_ID) {
            if (st.cx - npc.x).abs() > 60 {
                st.cx = npc.x;
                st.cy = npc.y;
                out_pkts.push(tx::char_move(false, st.cx, Some(st.cy)));
            } else {
                self.last_shop_act_ms = now_ms;
                st.last_opened_npc_id = BA_HAT_MIT_NPC_ID as i16;
                out_pkts.push(tx::open_menu(BA_HAT_MIT_NPC_ID as i16));
            }
        }
        (false, lbl)
    }

    fn step_store_home(
        &mut self,
        st: &SessionState,
        p: &TrainProfile,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = "Cất SKH/Sao vào Rương".to_string();
        let home = GobackState::home_map_for_gender(st.gender);
        if st.map_id != home {
            nav.goto(home, st.map_id);
            return (false, lbl);
        }
        let Some(slot) = find_storable_slot(st, p) else {
            return (true, lbl);
        };
        if now_ms - self.last_shop_act_ms < 550 {
            return (false, lbl);
        }
        self.last_shop_act_ms = now_ms;
        out_pkts.push(tx::get_item(1, slot)); // BAG_BOX = 1
        (false, lbl)
    }

    fn step_sell_trash(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, String) {
        let lbl = "Bán rác hành trang".to_string();
        if st.map_id != SANTA_MAP_ID {
            st.shop_open = false;
            nav.goto(SANTA_MAP_ID, st.map_id);
            return (false, lbl);
        }
        if now_ms - self.last_shop_act_ms < 600 {
            return (false, lbl);
        }
        if let Some((stype, sid)) = st.pending_sale_confirm.take() {
            self.last_shop_act_ms = now_ms;
            out_pkts.push(tx::sale_item(1, stype, sid));
            return (false, lbl);
        }
        let Some(slot) = find_trash_slot(st, p, world) else {
            st.shop_open = false;
            return (true, lbl);
        };
        if st.shop_open {
            self.last_shop_act_ms = now_ms;
            out_pkts.push(tx::sale_item(0, 1, slot as i16));
            return (false, lbl);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            let idx = find_menu_idx(&menu.options, &["cua hang", "shop"]).unwrap_or(0);
            out_pkts.push(tx::confirm_menu(menu.npc_id, idx as i8));
            return (false, lbl);
        }
        if let Some(npc) = st.npcs.iter().find(|n| n.template_id == SANTA_NPC_ID) {
            if (st.cx - npc.x).abs() > 60 {
                st.cx = npc.x;
                st.cy = npc.y;
                out_pkts.push(tx::char_move(false, st.cx, Some(st.cy)));
            } else {
                self.last_shop_act_ms = now_ms;
                st.last_opened_npc_id = SANTA_NPC_ID as i16;
                out_pkts.push(tx::open_menu(SANTA_NPC_ID as i16));
            }
        }
        (false, lbl)
    }
}

pub fn find_bag_slot(st: &SessionState, template_id: i16) -> Option<i8> {
    st.bag
        .iter()
        .flatten()
        .find(|it| it.template_id == template_id && it.quantity > 0)
        .map(|it| it.index_ui)
}

pub fn count_bag_item(st: &SessionState, template_id: i16) -> i32 {
    st.bag
        .iter()
        .flatten()
        .filter(|it| it.template_id == template_id)
        .map(|it| it.quantity.max(1))
        .sum()
}

fn pick_grape_slot(st: &SessionState, pref: &str) -> Option<i8> {
    match pref {
        "purple" => find_bag_slot(st, ITEM_NHO_TIM).or_else(|| find_bag_slot(st, ITEM_NHO_XANH)),
        "green" => find_bag_slot(st, ITEM_NHO_XANH).or_else(|| find_bag_slot(st, ITEM_NHO_TIM)),
        _ => find_bag_slot(st, ITEM_NHO_XANH).or_else(|| find_bag_slot(st, ITEM_NHO_TIM)),
    }
}

fn find_storable_slot(st: &SessionState, p: &TrainProfile) -> Option<i8> {
    for it in st.bag.iter().flatten() {
        let skh = p.keep_all_skh && is_skh_slot(it);
        let star = p.min_keep_stars > 0 && item_star_count(it) >= p.min_keep_stars;
        if skh || star {
            return Some(it.index_ui);
        }
    }
    None
}

pub fn is_porata_id(tpl_id: i16) -> bool {
    matches!(tpl_id, ITEM_PORATA_1 | ITEM_PORATA_2 | ITEM_PORATA_3)
}

pub fn pick_porata_slot(st: &SessionState) -> Option<i8> {
    find_bag_slot(st, ITEM_PORATA_3)
        .or_else(|| find_bag_slot(st, ITEM_PORATA_2))
        .or_else(|| find_bag_slot(st, ITEM_PORATA_1))
}

pub fn is_protected_drop_item(tpl_id: i16, item_type: i8) -> bool {
    item_type == 6
        || matches!(
            tpl_id,
            ITEM_PORATA_1
                | ITEM_PORATA_2
                | ITEM_PORATA_3
                | ITEM_GOLD_BAR
                | ITEM_TDLT
                | ITEM_NHO_TIM
                | ITEM_NHO_XANH
                | 193
                | 194
        )
}

pub fn is_slot_allowed_to_drop(st: &SessionState, slot_idx: i8, p: &TrainProfile, world: &Arc<SharedWorld>) -> bool {
    let Some(it) = st.bag.iter().flatten().find(|it| it.index_ui == slot_idx) else {
        return false;
    };
    if it.quantity <= 0 || !p.drop_item_ids.contains(&it.template_id) {
        return false;
    }
    let t = world.item_type(it.template_id);
    if is_protected_drop_item(it.template_id, t) || is_skh_slot(it) {
        return false;
    }
    if (0..=4).contains(&t) && item_star_count(it) >= p.min_keep_stars {
        return false;
    }
    true
}

pub fn find_droppable_slot(st: &SessionState, p: &TrainProfile, world: &Arc<SharedWorld>) -> Option<i8> {
    for it in st.bag.iter().flatten() {
        if is_slot_allowed_to_drop(st, it.index_ui, p, world) {
            return Some(it.index_ui);
        }
    }
    None
}

fn find_trash_slot(st: &SessionState, p: &TrainProfile, world: &Arc<SharedWorld>) -> Option<i8> {
    for it in st.bag.iter().flatten() {
        let t = world.item_type(it.template_id);
        if !(0..=4).contains(&t) {
            continue;
        }
        if is_skh_slot(it) || item_star_count(it) >= p.min_keep_stars {
            continue;
        }
        return Some(it.index_ui);
    }
    None
}

fn find_menu_idx(options: &[String], hints: &[&str]) -> Option<usize> {
    for h in hints {
        let needle = fold_vi(h);
        for (i, opt) in options.iter().enumerate() {
            if fold_vi(opt).contains(&needle) {
                return Some(i);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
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

        // Trước 1.5s map settle -> chưa bấm
        runner.tick_passive(&mut st, &p, &world, 2000, &mut out);
        assert!(out.is_empty());

        // Sau 1.5s -> chọn Porata C3 (slot 1), phát cmd=-43 (0, 1, 1)
        runner.tick_passive(&mut st, &p, &world, 3000, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -43);
        assert_eq!(out[0].data, vec![0, 1, 1]);

        // Trong cooldown 13s -> tuyệt đối không bấm lần 2 gây tách ngược
        out.clear();
        runner.tick_passive(&mut st, &p, &world, 10_000, &mut out);
        assert!(out.is_empty());

        // Nhận gói cmd=125 fusion=4 -> cập nhật is_fused=true + trả lời tx::fusion(4)
        let mut w = Writer::with_capacity(8);
        w.write_i8(4);
        w.write_i32(777);
        let replies = handle_packet(&Packet { cmd: 125, data: w.into_bytes() }, &mut st, &world, 11_000);
        assert!(st.is_fused);
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].cmd, 125);
        assert_eq!(replies[0].data, vec![4]);

        // Đang hợp thể -> hết cooldown vẫn không bấm
        runner.tick_passive(&mut st, &p, &world, 30_000, &mut out);
        assert!(out.is_empty());

        // Bị tách bất ngờ (cmd=125 fusion=1) -> tự hợp thể lại ngay sau cooldown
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
            Some(ItemSlot { index_ui: 1, template_id: 0, quantity: 1, options: vec![ItemOption { id: 127, param: 0 }] }), // SKH
            Some(ItemSlot { index_ui: 2, template_id: 225, quantity: 3, options: vec![] }),
        ];
        let mut p = TrainProfile::default();
        p.auto_drop_items = true;
        p.drop_item_ids = vec![ITEM_GOLD_BAR, 0, 225];
        let mut runner = ShopBagRunner::default();
        let mut out = Vec::new();

        // Unsolicited cmd=-43 khi bot KHÔNG phát lệnh vứt (hoặc sai slot/where=0) -> tuyệt đối không bấm YES mù!
        st.pending_drop_confirm = Some((1, 0, 2));
        runner.tick_passive(&mut st, &p, &world, 1500, &mut out);
        assert!(out.is_empty(), "must ignore unsolicited cmd=-43 where=0");
        st.pending_drop_confirm = Some((1, 1, 2));
        runner.tick_passive(&mut st, &p, &world, 1600, &mut out);
        assert!(out.is_empty(), "must ignore unsolicited cmd=-43 without pending_drop_slot");

        // Chỉ được phép vứt slot 2 (ID 225), bỏ qua Thỏi vàng (457) và đồ SKH (slot 1)
        runner.tick_passive(&mut st, &p, &world, 2000, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -43);
        assert_eq!(out[0].data, vec![1, 1, 2]);

        // Server trả về cmd=-43 (itemAction=1, where=1, index=2, info="...")
        let mut w = Writer::with_capacity(16);
        w.write_i8(1);
        w.write_i8(1);
        w.write_i8(2);
        w.write_utf("Ban co muon vut?");
        let _ = handle_packet(&Packet { cmd: -43, data: w.into_bytes() }, &mut st, &world, 2100);
        assert_eq!(st.pending_drop_confirm, Some((1, 1, 2)));

        // Tick kế tiếp tự gửi xác nhận type=2 (vứt)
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

        // Lần đầu: bỏ qua Porata (454), dùng 381 (slot 1)
        runner.tick_passive(&mut st, &p, &world, 3000, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].data, vec![0, 1, 1]);

        // Server bật icon buff 2754 tới 60_000ms -> lượt sau dùng tiếp 999 (slot 2), không dùng lại 381
        st.item_times.insert(2754, 60_000);
        out.clear();
        runner.tick_passive(&mut st, &p, &world, 4000, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].data, vec![0, 1, 2]);

        // Khi buff 2754 còn hạn -> không dùng gì
        out.clear();
        runner.tick_passive(&mut st, &p, &world, 20_000, &mut out);
        assert!(out.is_empty());

        // Khi 999 đủ chu kỳ 30s (34_000ms) -> dùng lại 999; 381 vẫn đang có buff nên chưa dùng
        runner.tick_passive(&mut st, &p, &world, 34_500, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].data, vec![0, 1, 2]);

        // Khi buff 2754 hết hạn (61_000ms) -> dùng lại 381 ngay lập tức
        out.clear();
        runner.tick_passive(&mut st, &p, &world, 61_000, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].data, vec![0, 1, 1]);

        // Nếu gói re-buff 61_000ms bị rớt (buff 2754 vẫn không lên) -> thử lại sau 15s (76_000ms), KHÔNG ngủ đông 10 phút!
        p.use_item_interval_sec = 600;
        out.clear();
        runner.tick_passive(&mut st, &p, &world, 70_000, &mut out);
        assert!(out.is_empty());
        runner.tick_passive(&mut st, &p, &world, 76_500, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].data, vec![0, 1, 1]);
    }
}
