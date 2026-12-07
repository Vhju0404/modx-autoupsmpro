use std::sync::Arc;

use crate::bot::combat::{is_skh_slot, item_star_count};
use crate::bot::goback::GobackState;
use crate::bot::profile::{TrainProfile, ITEM_GOLD_BAR, ITEM_NHO_TIM, ITEM_NHO_XANH, ITEM_TDLT};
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
        st: &SessionState,
        p: &TrainProfile,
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

    #[test]
    fn potential_upgrade_batching() {
        assert_eq!(ShopBagRunner::decide_potential("balanced", 80_000_000, 1000, 50_000, 2000, 0, 0, 0), Some((0, 100)));
        assert_eq!(ShopBagRunner::decide_potential("sd_first", 5_000_000, 50_000, 50_000, 2000, 0, 0, 0), Some((2, 10)));
        assert_eq!(ShopBagRunner::decide_potential("custom", 5_000_000, 200_000, 200_000, 10_000, 100_000, 100_000, 5000), None);
    }
}
