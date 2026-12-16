use std::collections::HashMap;
use std::sync::Arc;

use crate::bot::combat::{is_skh_slot, item_star_count};
use crate::bot::goback::GobackState;
use crate::bot::profile::{
    TrainProfile, ITEM_GOLD_BAR, ITEM_NHO_TIM, ITEM_NHO_XANH, ITEM_PORATA_1, ITEM_PORATA_2,
    ITEM_PORATA_3, ITEM_TDLT, ITEM_TDLT_2, ITEM_TDLT_3,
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
pub const GEM_FAIL_BACKOFF_MS: i64 = 1_800_000; // 30 phút (tự mở sớm ngay khi luong/luong_khoa tăng)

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
    charm_attempt_start_ms: i64,
    charm_blocked_until_ms: i64,
    last_tdlt_use_ms: i64,
    tdlt_buy_sent_ms: i64,
    tdlt_attempt_start_ms: i64,
    tdlt_retry_after_ms: i64,
    tdlt_fail_luong: Option<(i32, i32)>,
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
        if p.auto_ask_clan_bean && st.has_clan() && !st.has_bean_in_bag() && (self.last_clan_ask_ms == 0 || now_ms - self.last_clan_ask_ms >= 305_000) {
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

    pub fn clear_tdlt_fail_backoff(&mut self) {
        self.tdlt_retry_after_ms = 0;
        self.tdlt_fail_luong = None;
    }

    pub fn clear_charm_backoff(&mut self) {
        self.charm_blocked_until_ms = 0;
        self.last_charm_bought_ms = 0;
    }

    pub fn on_server_text(&mut self, text: &str, st: &SessionState, now_ms: i64) {
        if !crate::bot::kilis_zone::is_shop_blocked_msg(text) {
            return;
        }
        if self.tdlt_attempt_start_ms > 0 {
            self.latch_tdlt_fail(st, now_ms, GEM_FAIL_BACKOFF_MS);
            self.tdlt_buy_sent_ms = 0;
            self.tdlt_attempt_start_ms = 0;
        }
        if self.charm_attempt_start_ms > 0 {
            self.charm_blocked_until_ms = now_ms + GEM_FAIL_BACKOFF_MS;
            self.last_charm_bought_ms = now_ms;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
        }
    }

    fn latch_tdlt_fail(&mut self, st: &SessionState, now_ms: i64, backoff_ms: i64) {
        self.tdlt_retry_after_ms = now_ms + backoff_ms;
        self.tdlt_fail_luong = Some((st.luong, st.luong_khoa));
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
            if let Some((fl, flk)) = self.tdlt_fail_luong {
                if st.luong > fl || st.luong_khoa > flk {
                    self.tdlt_fail_luong = None;
                    self.tdlt_retry_after_ms = 0;
                }
            }
            if self.last_tdlt_use_ms > 0 && now_ms - self.last_tdlt_use_ms < 2500 {
                return BagShopTask::None;
            }
            if let Some(slot) = find_any_tdlt_slot(st, p.tdlt_item_id) {
                if p.use_tdlt_if_have {
                    self.last_tdlt_use_ms = now_ms;
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                }
                return BagShopTask::None;
            }
            if p.auto_buy_tdlt && now_ms >= self.tdlt_retry_after_ms && total_gems(st) >= 1 && st.free_bag_slots() > 0 {
                return BagShopTask::BuyTdlt;
            }
        }
        if p.auto_buy_gold_bar && st.xu >= p.gold_bar_threshold && st.free_bag_slots() > 0 {
            return BagShopTask::BuyGoldBar;
        }
        if p.auto_buy_charm
            && !p.charm_item_ids.is_empty()
            && now_ms >= self.charm_blocked_until_ms
            && (st.luong >= 2 || st.luong_khoa >= 2)
            && (self.last_charm_bought_ms == 0 || now_ms - self.last_charm_bought_ms >= 3_500_000)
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
        let lbl = if is_tdlt_item_id(item_id) { "Mua TĐLT" } else { "Mua Thỏi Vàng" }.to_string();
        if use_after {
            if self.tdlt_retry_after_ms > now_ms {
                st.shop_open = false;
                self.tdlt_buy_sent_ms = 0;
                self.tdlt_attempt_start_ms = 0;
                return (true, lbl);
            }
            if let Some(slot) = find_any_tdlt_slot(st, item_id) {
                self.last_tdlt_use_ms = now_ms;
                self.tdlt_fail_luong = None;
                self.tdlt_retry_after_ms = 0;
                self.tdlt_buy_sent_ms = 0;
                self.tdlt_attempt_start_ms = 0;
                st.shop_open = false;
                out_pkts.push(tx::use_item(0, 1, slot, -1));
                return (true, lbl);
            }
            if total_gems(st) < 1 || st.free_bag_slots() == 0 {
                self.latch_tdlt_fail(st, now_ms, GEM_FAIL_BACKOFF_MS);
                self.tdlt_buy_sent_ms = 0;
                self.tdlt_attempt_start_ms = 0;
                st.shop_open = false;
                return (true, lbl);
            }
        }
        if st.map_id != SANTA_MAP_ID {
            st.shop_open = false;
            self.tdlt_buy_sent_ms = 0;
            self.tdlt_attempt_start_ms = 0;
            nav.goto(SANTA_MAP_ID, st.map_id);
            return (false, format!("Đi Santa ({})", lbl));
        }
        if use_after {
            if self.tdlt_attempt_start_ms == 0 {
                self.tdlt_attempt_start_ms = now_ms;
            } else if now_ms - self.tdlt_attempt_start_ms >= 25_000 {
                self.latch_tdlt_fail(st, now_ms, 60_000);
                self.tdlt_buy_sent_ms = 0;
                self.tdlt_attempt_start_ms = 0;
                st.shop_open = false;
                return (true, lbl);
            }
        }
        if now_ms - self.last_shop_act_ms < 650 {
            return (false, lbl);
        }
        if st.shop_open {
            if use_after {
                if self.tdlt_buy_sent_ms > 0 {
                    if now_ms - self.tdlt_buy_sent_ms < 2500 {
                        return (false, lbl);
                    }
                    self.latch_tdlt_fail(st, now_ms, GEM_FAIL_BACKOFF_MS);
                    self.tdlt_buy_sent_ms = 0;
                    self.tdlt_attempt_start_ms = 0;
                    st.shop_open = false;
                    return (true, lbl);
                }
                self.tdlt_buy_sent_ms = now_ms;
            }
            self.last_shop_act_ms = now_ms;
            let btype = resolve_shop_buy_type(st, item_id, if use_after { 1 } else { 0 });
            out_pkts.push(tx::buy_item(btype, item_id, 0));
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
        if self.charm_blocked_until_ms > now_ms {
            st.shop_open = false;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
            return (true, lbl);
        }
        let map = Self::ba_hat_mit_map(st.gender);
        if st.map_id != map {
            st.shop_open = false;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
            nav.goto(map, st.map_id);
            return (false, lbl);
        }
        if self.charm_attempt_start_ms == 0 {
            self.charm_attempt_start_ms = now_ms;
        } else if now_ms - self.charm_attempt_start_ms >= 25_000 {
            self.last_charm_bought_ms = now_ms;
            self.charm_blocked_until_ms = now_ms + 60_000;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
            st.shop_open = false;
            return (true, lbl);
        }
        if now_ms - self.last_shop_act_ms < 650 {
            return (false, lbl);
        }
        if st.shop_open {
            if self.charm_cursor >= p.charm_item_ids.len() {
                self.charm_cursor = 0;
                self.charm_attempt_start_ms = 0;
                self.last_charm_bought_ms = now_ms;
                st.shop_open = false;
                return (true, lbl);
            }
            let cid = p.charm_item_ids[self.charm_cursor];
            self.charm_cursor += 1;
            self.last_shop_act_ms = now_ms;
            let btype = resolve_shop_buy_type(st, cid, 1);
            out_pkts.push(tx::buy_item(btype, cid, 0));
            return (false, lbl);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            if let Some(idx) = find_charm_menu_idx(&menu.options, &p.charm_duration) {
                out_pkts.push(tx::confirm_menu(menu.npc_id, idx as i8));
            }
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

pub fn resolve_shop_buy_type(st: &SessionState, item_id: i16, fallback: i8) -> i8 {
    if let Some(it) = st.shop_items.iter().find(|x| x.template_id == item_id) {
        if it.is_buy_spec || it.buy_spec > 0 {
            return 3;
        }
        if fallback == 0 {
            if it.buy_coin > 0 { return 0; }
            if it.buy_gold > 0 { return 1; }
        } else {
            if it.buy_gold > 0 { return 1; }
            if it.buy_coin > 0 { return 0; }
        }
    }
    fallback
}

pub fn total_gems(st: &SessionState) -> i32 {
    st.luong.max(0).saturating_add(st.luong_khoa.max(0))
}

pub fn is_tdlt_item_id(tpl_id: i16) -> bool {
    matches!(tpl_id, ITEM_TDLT | ITEM_TDLT_2 | ITEM_TDLT_3)
}

pub fn find_any_tdlt_slot(st: &SessionState, preferred: i16) -> Option<i8> {
    if preferred > 0 {
        if let Some(s) = find_bag_slot(st, preferred) {
            return Some(s);
        }
    }
    find_bag_slot(st, ITEM_TDLT)
        .or_else(|| find_bag_slot(st, ITEM_TDLT_2))
        .or_else(|| find_bag_slot(st, ITEM_TDLT_3))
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
                | ITEM_TDLT_2
                | ITEM_TDLT_3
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

pub fn find_charm_menu_idx(options: &[String], duration: &str) -> Option<usize> {
    let dur_keys: &[&str] = match duration.trim().to_ascii_lowercase().as_str() {
        "8h" => &["8gio", "8h"],
        "1m" => &["1thang", "30ngay"],
        _ => &["1gio", "1h"],
    };
    for (i, opt) in options.iter().enumerate() {
        let c = fold_vi(opt);
        if !c.contains("bua") {
            continue;
        }
        if c.contains("thuong") || c.contains("ngaunhien") || c.contains("mienphi") || c.contains("free") || c.contains("random") {
            continue;
        }
        if dur_keys.iter().any(|k| c.contains(k)) {
            return Some(i);
        }
    }
    for (i, opt) in options.iter().enumerate() {
        let c = fold_vi(opt);
        if c.contains("cuahangbua") || (c.contains("cuahang") && c.contains("bua")) {
            return Some(i);
        }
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
#[path = "shop_bag_tests.rs"]
mod tests;
