use std::sync::Arc;

use super::{ShopBagRunner, DROP_CONFIRM_TIMEOUT_MS, DROP_POST_CONFIRM_VERIFY_MS, UNDROPPABLE_BLACKLIST_MS};
use crate::bot::goback::GobackState;
use crate::bot::profile::TrainProfile;
use crate::bot::shop_bag_helpers::{
    find_bag_slot, find_next_droppable_slot, is_porata_id, is_slot_allowed_to_drop,
    pick_grape_slot, pick_porata_slot,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

impl ShopBagRunner {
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
            "hp_ki_first" => {
                if hp_goc <= mp_goc { 0 } else { 1 }
            }
            "custom" => {
                if t_sd > 0 && (dam_goc as i64) < t_sd {
                    2
                } else if t_hp > 0 && (hp_goc as i64) < t_hp {
                    0
                } else if t_ki > 0 && (mp_goc as i64) < t_ki {
                    1
                } else {
                    return None;
                }
            }
            _ => {
                if (hp_goc as i64) < (dam_goc as i64) * 20 {
                    0
                } else if (mp_goc as i64) < (dam_goc as i64) * 20 {
                    1
                } else {
                    2
                }
            }
        };
        let batch = if potential >= 50_000_000 {
            100
        } else if potential >= 2_000_000 {
            10
        } else {
            1
        };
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
        if p.auto_ask_clan_bean
            && st.has_clan()
            && !st.has_bean_in_bag()
            && (self.last_clan_ask_ms == 0 || now_ms - self.last_clan_ask_ms >= 305_000)
        {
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
        // 5. Auto Hợp Thể Bông Tai Porata (1884 -> 921 -> 454)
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
        // 6. Auto Vứt Item theo ID (có blacklist slot không vứt được tránh nghẽn slot sau)
        if let Some((slot, tpl_id, qty, sent_ms, confirmed)) = self.pending_drop {
            let cur = st.bag.iter().flatten().find(|it| it.index_ui == slot);
            let gone_or_shrunk = match cur {
                None => true,
                Some(it) => it.template_id != tpl_id || it.quantity < qty,
            };
            if gone_or_shrunk {
                self.pending_drop = None;
            } else {
                let limit = if confirmed {
                    DROP_POST_CONFIRM_VERIFY_MS
                } else {
                    DROP_CONFIRM_TIMEOUT_MS
                };
                if now_ms - sent_ms >= limit {
                    self.undroppable_until_ms
                        .insert((slot, tpl_id), now_ms + UNDROPPABLE_BLACKLIST_MS);
                    self.pending_drop = None;
                }
            }
        }
        if let Some((act, wh, idx)) = st.pending_drop_confirm.take() {
            if p.auto_drop_items && wh == 1 && (act == 0 || act == 1) {
                if let Some((exp_slot, tpl_id, qty, sent_ms, _)) = self.pending_drop {
                    if exp_slot == idx
                        && now_ms - sent_ms <= 4000
                        && is_slot_allowed_to_drop(st, idx, p, world)
                    {
                        self.pending_drop = Some((exp_slot, tpl_id, qty, now_ms, true));
                        self.last_drop_ms = now_ms;
                        let confirm_type = if act != 0 { 2 } else { 3 };
                        out_pkts.push(tx::use_item(confirm_type, wh, idx, -1));
                    }
                }
            }
        } else if p.auto_drop_items
            && !p.drop_item_ids.is_empty()
            && self.pending_drop.is_none()
            && now_ms - self.last_drop_ms >= 550
        {
            if let Some((slot, tpl_id, qty)) =
                find_next_droppable_slot(st, p, world, &mut self.undroppable_until_ms, now_ms)
            {
                self.pending_drop = Some((slot, tpl_id, qty, now_ms, false));
                self.last_drop_ms = now_ms;
                out_pkts.push(tx::use_item(1, 1, slot, -1));
            }
        }
        // 7. Auto Sử Dụng Item theo ID (nhận biết icon buff trong item_times + chu kỳ dự phòng)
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
                    && st
                        .item_times
                        .get(&icon_id)
                        .map(|&exp| exp > now_ms)
                        .unwrap_or(false);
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
}
