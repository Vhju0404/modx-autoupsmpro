use std::collections::HashMap;
use std::sync::Arc;

use crate::bot::goback::GobackState;
use crate::bot::profile::{TrainProfile, ITEM_GOLD_BAR, ITEM_TDLT};
use crate::bot::shop_bag_helpers::{
    find_storable_slot_filtered, find_trash_slot_filtered, find_usable_tdlt_slot,
    has_alternate_spec_buy, is_drop_rejected_msg, total_tdlt_minutes,
    DROP_CONFIRM_TIMEOUT_MS, DROP_POST_CONFIRM_VERIFY_MS, UNDROPPABLE_BLACKLIST_MS,
};
pub use crate::bot::shop_bag_helpers::{
    count_bag_item, find_any_tdlt_slot, find_bag_slot, find_charm_menu_idx, find_droppable_slot,
    find_menu_idx, find_storable_slot, find_trash_slot, is_porata_id, is_protected_drop_item,
    is_slot_allowed_to_drop, is_tdlt_item_id, is_tdlt_slot_usable, pick_grape_slot,
    pick_porata_slot, resolve_shop_buy_type, tdlt_remaining_minutes, total_gems,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::nav_move::teleport_to_capped;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

pub const SANTA_MAP_ID: u16 = 5;
pub const SANTA_NPC_ID: i8 = 39;
pub const BA_HAT_MIT_NPC_ID: i8 = 21;
pub const GEM_FAIL_BACKOFF_MS: i64 = 1_800_000; // 30 phút (tự mở sớm ngay khi luong/luong_khoa tăng)
const SHOP_TASK_TIMEOUT_MS: i64 = 30_000;
const STUCK_SLOT_BLACKLIST_MS: i64 = 300_000;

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
    last_npc_move_ms: i64,

    last_charm_bought_ms: i64,
    charm_attempt_start_ms: i64,
    charm_blocked_until_ms: i64,
    charm_cursor: usize,

    last_tdlt_use_ms: i64,
    tdlt_use_fail_slot: Option<i8>,
    tdlt_use_fail_count: u8,
    tdlt_mins_before_buy: Option<i32>,
    tdlt_slots_before_buy: Option<usize>,
    tdlt_last_buy_type: i8,
    tdlt_tried_alt_buy_type: bool,
    tdlt_buy_sent_ms: i64,
    tdlt_attempt_start_ms: i64,
    tdlt_retry_after_ms: i64,
    tdlt_fail_luong: Option<(i32, i32)>,

    gold_bar_attempt_start_ms: i64,
    gold_bar_blocked_until_ms: i64,

    store_attempt_start_ms: i64,
    store_blocked_until_ms: i64,
    store_last_slot: Option<(i8, i16, i32, u8)>,
    unstorable_until_ms: HashMap<(i8, i16), i64>,

    sell_attempt_start_ms: i64,
    sell_blocked_until_ms: i64,
    sell_last_slot: Option<(i8, i16, i32, u8)>,
    unsellable_until_ms: HashMap<(i8, i16), i64>,

    last_fusion_use_ms: i64,
    last_drop_ms: i64,
    pending_drop: Option<(i8, i16, i32, i64, bool)>,
    undroppable_until_ms: HashMap<(i8, i16), i64>,
    last_auto_use_global_ms: i64,
    last_use_item_ms: HashMap<i16, i64>,
    known_buff_icon: HashMap<i16, bool>,
}

impl ShopBagRunner {
    pub fn ba_hat_mit_map(gender: i8) -> u16 {
        42 + (gender.clamp(0, 2) as u16)
    }

    fn reset_tdlt_buy_state(&mut self) {
        self.tdlt_buy_sent_ms = 0;
        self.tdlt_attempt_start_ms = 0;
        self.tdlt_mins_before_buy = None;
        self.tdlt_slots_before_buy = None;
        self.tdlt_last_buy_type = 0;
        self.tdlt_tried_alt_buy_type = false;
    }

    pub fn clear_tdlt_fail_backoff(&mut self) {
        self.tdlt_retry_after_ms = 0;
        self.tdlt_fail_luong = None;
        self.tdlt_use_fail_slot = None;
        self.tdlt_use_fail_count = 0;
        self.tdlt_tried_alt_buy_type = false;
    }

    pub fn clear_charm_backoff(&mut self) {
        self.charm_blocked_until_ms = 0;
        self.last_charm_bought_ms = 0;
    }

    pub fn clear_undroppable_blacklist(&mut self) {
        self.undroppable_until_ms.clear();
        self.pending_drop = None;
    }

    fn try_switch_alt_tdlt_buy_type(&mut self, st: &SessionState) -> bool {
        if self.tdlt_tried_alt_buy_type {
            return false;
        }
        let can_alt_spec = self.tdlt_last_buy_type == 1
            && st.luong_khoa > 0
            && (has_alternate_spec_buy(st, ITEM_TDLT) || st.luong <= 0 || st.luong_khoa >= 1);
        let can_alt_gold = self.tdlt_last_buy_type == 3 && st.luong > 0;
        if can_alt_spec || can_alt_gold {
            self.tdlt_tried_alt_buy_type = true;
            self.tdlt_buy_sent_ms = 0;
            return true;
        }
        false
    }

    pub fn on_server_text(&mut self, text: &str, st: &SessionState, now_ms: i64) {
        if let Some((slot, tpl_id, _, _, _)) = self.pending_drop {
            if is_drop_rejected_msg(text) {
                self.undroppable_until_ms
                    .insert((slot, tpl_id), now_ms + UNDROPPABLE_BLACKLIST_MS);
                self.pending_drop = None;
            }
        }
        if !crate::bot::kilis_zone::is_shop_blocked_msg(text) {
            return;
        }
        if self.tdlt_attempt_start_ms > 0 && self.tdlt_buy_sent_ms > 0 {
            if self.try_switch_alt_tdlt_buy_type(st) {
                return;
            }
            self.latch_tdlt_fail(st, now_ms, GEM_FAIL_BACKOFF_MS);
            self.reset_tdlt_buy_state();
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
        if tdlt_active {
            self.tdlt_use_fail_slot = None;
            self.tdlt_use_fail_count = 0;
        }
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
            if let Some(slot) = find_usable_tdlt_slot(
                st,
                p.tdlt_item_id,
                self.tdlt_use_fail_slot,
                self.tdlt_use_fail_count,
            ) {
                if p.use_tdlt_if_have {
                    self.last_tdlt_use_ms = now_ms;
                    if self.tdlt_use_fail_slot == Some(slot) {
                        self.tdlt_use_fail_count = self.tdlt_use_fail_count.saturating_add(1);
                    } else {
                        self.tdlt_use_fail_slot = Some(slot);
                        self.tdlt_use_fail_count = 1;
                    }
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                }
                return BagShopTask::None;
            }
            let has_space_or_existing =
                st.free_bag_slots() > 0 || find_any_tdlt_slot(st, p.tdlt_item_id).is_some();
            if p.auto_buy_tdlt
                && now_ms >= self.tdlt_retry_after_ms
                && total_gems(st) >= 1
                && has_space_or_existing
            {
                return BagShopTask::BuyTdlt;
            }
        }
        if p.auto_buy_gold_bar
            && now_ms >= self.gold_bar_blocked_until_ms
            && st.xu >= p.gold_bar_threshold
            && st.free_bag_slots() > 0
        {
            return BagShopTask::BuyGoldBar;
        }
        if p.auto_buy_charm
            && !p.charm_item_ids.is_empty()
            && now_ms >= self.charm_blocked_until_ms
            && total_gems(st) >= 2
            && (self.last_charm_bought_ms == 0 || now_ms - self.last_charm_bought_ms >= 3_500_000)
        {
            return BagShopTask::BuyCharm;
        }
        if p.auto_store_house
            && now_ms >= self.store_blocked_until_ms
            && st.free_bag_slots() <= 2
            && find_storable_slot_filtered(st, p, &mut self.unstorable_until_ms, now_ms).is_some()
        {
            return BagShopTask::StoreHomeChest;
        }
        if p.auto_sell_trash
            && now_ms >= self.sell_blocked_until_ms
            && st.free_bag_slots() <= 2
            && find_trash_slot_filtered(st, p, world, &mut self.unsellable_until_ms, now_ms).is_some()
        {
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
            BagShopTask::BuyTdlt => {
                self.step_santa_buy(st, nav, p.tdlt_item_id, true, now_ms, out_pkts)
            }
            BagShopTask::BuyGoldBar => {
                if st.xu < p.gold_bar_threshold {
                    st.shop_open = false;
                    self.gold_bar_attempt_start_ms = 0;
                    return (true, "Đã mua Thỏi Vàng".into());
                }
                self.step_santa_buy(st, nav, ITEM_GOLD_BAR, false, now_ms, out_pkts)
            }
            BagShopTask::BuyCharm => self.step_buy_charm(st, p, nav, now_ms, out_pkts),
            BagShopTask::StoreHomeChest => self.step_store_home(st, p, nav, now_ms, out_pkts),
            BagShopTask::SellTrash => self.step_sell_trash(st, p, world, nav, now_ms, out_pkts),
        }
    }

    fn approach_and_open_npc(
        &mut self,
        st: &mut SessionState,
        npc_tpl_id: i8,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        let Some(npc) = st.npcs.iter().find(|n| n.template_id == npc_tpl_id).cloned() else {
            return;
        };
        if (st.cx - npc.x).abs() > 60 || (st.cy - npc.y).abs() > 60 {
            if now_ms - self.last_npc_move_ms >= 120 {
                self.last_npc_move_ms = now_ms;
                let hop = if st.reset_point_count >= 2 { 48 } else { 96 };
                let _ = teleport_to_capped(st, npc.x, npc.y, true, hop, out_pkts);
            }
        } else if now_ms - self.last_shop_act_ms >= 650 {
            self.last_shop_act_ms = now_ms;
            st.last_opened_npc_id = npc_tpl_id as i16;
            out_pkts.push(tx::open_menu(npc_tpl_id as i16));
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
        let lbl = if is_tdlt_item_id(item_id) {
            "Mua TĐLT"
        } else {
            "Mua Thỏi Vàng"
        }
        .to_string();
        if use_after {
            if self.tdlt_retry_after_ms > now_ms {
                st.shop_open = false;
                self.reset_tdlt_buy_state();
                return (true, lbl);
            }
            let cur_mins = total_tdlt_minutes(st);
            let cur_slots = st
                .bag
                .iter()
                .flatten()
                .filter(|it| it.quantity > 0 && is_tdlt_item_id(it.template_id))
                .count();
            let usable = find_usable_tdlt_slot(
                st,
                item_id,
                self.tdlt_use_fail_slot,
                self.tdlt_use_fail_count,
            );
            let bought_new_time = self.tdlt_buy_sent_ms > 0
                && (self
                    .tdlt_mins_before_buy
                    .map(|b| cur_mins > b)
                    .unwrap_or(false)
                    || (usable.is_some()
                        && self
                            .tdlt_slots_before_buy
                            .map(|b| cur_slots > b)
                            .unwrap_or(false)));
            let already_usable = self.tdlt_buy_sent_ms == 0 && usable.is_some();
            if bought_new_time || already_usable {
                self.tdlt_use_fail_slot = None;
                self.tdlt_use_fail_count = 0;
                self.last_tdlt_use_ms = now_ms;
                self.tdlt_fail_luong = None;
                self.tdlt_retry_after_ms = 0;
                self.reset_tdlt_buy_state();
                st.shop_open = false;
                if let Some(slot) = usable.or_else(|| find_any_tdlt_slot(st, item_id)) {
                    out_pkts.push(tx::use_item(0, 1, slot, -1));
                }
                return (true, lbl);
            }
            let has_space = st.free_bag_slots() > 0 || find_any_tdlt_slot(st, item_id).is_some();
            if total_gems(st) < 1 || !has_space {
                self.latch_tdlt_fail(st, now_ms, GEM_FAIL_BACKOFF_MS);
                self.reset_tdlt_buy_state();
                st.shop_open = false;
                return (true, lbl);
            }
        } else if st.free_bag_slots() == 0 {
            self.gold_bar_attempt_start_ms = 0;
            self.gold_bar_blocked_until_ms = now_ms + 60_000;
            st.shop_open = false;
            return (true, lbl);
        }

        if st.map_id != SANTA_MAP_ID {
            st.shop_open = false;
            if use_after {
                self.reset_tdlt_buy_state();
            } else {
                self.gold_bar_attempt_start_ms = 0;
            }
            nav.goto(SANTA_MAP_ID, st.map_id);
            return (false, format!("Đi Santa ({})", lbl));
        }

        if use_after {
            if self.tdlt_attempt_start_ms == 0 {
                self.tdlt_attempt_start_ms = now_ms;
            } else if now_ms - self.tdlt_attempt_start_ms >= SHOP_TASK_TIMEOUT_MS {
                self.latch_tdlt_fail(st, now_ms, 60_000);
                self.reset_tdlt_buy_state();
                st.shop_open = false;
                return (true, lbl);
            }
        } else {
            if self.gold_bar_attempt_start_ms == 0 {
                self.gold_bar_attempt_start_ms = now_ms;
            } else if now_ms - self.gold_bar_attempt_start_ms >= SHOP_TASK_TIMEOUT_MS {
                self.gold_bar_attempt_start_ms = 0;
                self.gold_bar_blocked_until_ms = now_ms + 60_000;
                st.shop_open = false;
                return (true, lbl);
            }
        }

        if st.shop_open {
            if now_ms - self.last_shop_act_ms < 650 {
                return (false, lbl);
            }
            if use_after {
                if self.tdlt_buy_sent_ms > 0 {
                    if now_ms - self.tdlt_buy_sent_ms < 2500 {
                        return (false, lbl);
                    }
                    if !self.try_switch_alt_tdlt_buy_type(st) {
                        self.latch_tdlt_fail(st, now_ms, GEM_FAIL_BACKOFF_MS);
                        self.reset_tdlt_buy_state();
                        st.shop_open = false;
                        return (true, lbl);
                    }
                }
                self.tdlt_mins_before_buy = Some(total_tdlt_minutes(st));
                self.tdlt_slots_before_buy = Some(
                    st.bag
                        .iter()
                        .flatten()
                        .filter(|it| it.quantity > 0 && is_tdlt_item_id(it.template_id))
                        .count(),
                );
                self.tdlt_buy_sent_ms = now_ms;
            }
            self.last_shop_act_ms = now_ms;
            let btype = if use_after && self.tdlt_tried_alt_buy_type {
                if self.tdlt_last_buy_type == 3 { 1 } else { 3 }
            } else {
                resolve_shop_buy_type(st, item_id, if use_after { 1 } else { 0 })
            };
            if use_after {
                self.tdlt_last_buy_type = btype;
            }
            out_pkts.push(tx::buy_item(btype, item_id, 0));
            return (false, lbl);
        }

        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            let idx = find_menu_idx(&menu.options, &["cua hang", "shop", "mua"]).unwrap_or(0);
            out_pkts.push(if menu.use_cmd22 {
                tx::menu(menu.npc_id as i8, idx as i8, 0)
            } else {
                tx::confirm_menu(menu.npc_id, idx as i8)
            });
            return (false, lbl);
        }

        self.approach_and_open_npc(st, SANTA_NPC_ID, now_ms, out_pkts);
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
        } else if now_ms - self.charm_attempt_start_ms >= SHOP_TASK_TIMEOUT_MS {
            self.last_charm_bought_ms = now_ms;
            self.charm_blocked_until_ms = now_ms + 60_000;
            self.charm_attempt_start_ms = 0;
            self.charm_cursor = 0;
            st.shop_open = false;
            return (true, lbl);
        }
        if st.shop_open {
            if now_ms - self.last_shop_act_ms < 650 {
                return (false, lbl);
            }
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
                out_pkts.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, idx as i8, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, idx as i8)
                });
            }
            return (false, lbl);
        }
        self.approach_and_open_npc(st, BA_HAT_MIT_NPC_ID, now_ms, out_pkts);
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
            self.store_attempt_start_ms = 0;
            self.store_last_slot = None;
            nav.goto(home, st.map_id);
            return (false, lbl);
        }
        if self.store_attempt_start_ms == 0 {
            self.store_attempt_start_ms = now_ms;
        } else if now_ms - self.store_attempt_start_ms >= SHOP_TASK_TIMEOUT_MS {
            self.store_attempt_start_ms = 0;
            self.store_last_slot = None;
            self.store_blocked_until_ms = now_ms + 60_000;
            return (true, lbl);
        }
        let Some((slot, tpl_id, qty)) =
            find_storable_slot_filtered(st, p, &mut self.unstorable_until_ms, now_ms)
        else {
            self.store_attempt_start_ms = 0;
            self.store_last_slot = None;
            return (true, lbl);
        };
        if now_ms - self.last_shop_act_ms < 550 {
            return (false, lbl);
        }
        match self.store_last_slot {
            Some((ps, pt, pq, tries)) if ps == slot && pt == tpl_id && pq == qty => {
                if tries >= 3 {
                    self.unstorable_until_ms
                        .insert((slot, tpl_id), now_ms + STUCK_SLOT_BLACKLIST_MS);
                    self.store_last_slot = None;
                    return (false, lbl);
                }
                self.store_last_slot = Some((slot, tpl_id, qty, tries + 1));
            }
            _ => {
                self.store_last_slot = Some((slot, tpl_id, qty, 1));
            }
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
            self.sell_attempt_start_ms = 0;
            self.sell_last_slot = None;
            nav.goto(SANTA_MAP_ID, st.map_id);
            return (false, lbl);
        }
        if self.sell_attempt_start_ms == 0 {
            self.sell_attempt_start_ms = now_ms;
        } else if now_ms - self.sell_attempt_start_ms >= SHOP_TASK_TIMEOUT_MS {
            self.sell_attempt_start_ms = 0;
            self.sell_last_slot = None;
            self.sell_blocked_until_ms = now_ms + 60_000;
            st.shop_open = false;
            return (true, lbl);
        }
        if let Some((stype, sid)) = st.pending_sale_confirm.take() {
            self.last_shop_act_ms = now_ms;
            out_pkts.push(tx::sale_item(1, stype, sid));
            return (false, lbl);
        }
        let Some((slot, tpl_id, qty)) =
            find_trash_slot_filtered(st, p, world, &mut self.unsellable_until_ms, now_ms)
        else {
            st.shop_open = false;
            self.sell_attempt_start_ms = 0;
            self.sell_last_slot = None;
            return (true, lbl);
        };
        if st.shop_open {
            if now_ms - self.last_shop_act_ms < 600 {
                return (false, lbl);
            }
            match self.sell_last_slot {
                Some((ps, pt, pq, tries)) if ps == slot && pt == tpl_id && pq == qty => {
                    if tries >= 3 {
                        self.unsellable_until_ms
                            .insert((slot, tpl_id), now_ms + STUCK_SLOT_BLACKLIST_MS);
                        self.sell_last_slot = None;
                        return (false, lbl);
                    }
                    self.sell_last_slot = Some((slot, tpl_id, qty, tries + 1));
                }
                _ => {
                    self.sell_last_slot = Some((slot, tpl_id, qty, 1));
                }
            }
            self.last_shop_act_ms = now_ms;
            out_pkts.push(tx::sale_item(0, 1, slot as i16));
            return (false, lbl);
        }
        if let Some(menu) = st.menu.take() {
            self.last_shop_act_ms = now_ms;
            let idx = find_menu_idx(&menu.options, &["cua hang", "shop"]).unwrap_or(0);
            out_pkts.push(if menu.use_cmd22 {
                tx::menu(menu.npc_id as i8, idx as i8, 0)
            } else {
                tx::confirm_menu(menu.npc_id, idx as i8)
            });
            return (false, lbl);
        }
        self.approach_and_open_npc(st, SANTA_NPC_ID, now_ms, out_pkts);
        (false, lbl)
    }
}

#[path = "shop_bag_passive.rs"]
mod passive;

#[cfg(test)]
#[path = "shop_bag_tests.rs"]
mod tests;
