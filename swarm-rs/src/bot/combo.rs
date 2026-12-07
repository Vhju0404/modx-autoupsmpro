use std::sync::Arc;

use crate::bot::combat::{is_skill_ready, SUPPORT_SKILL_IDS};
use crate::bot::profile::TrainProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

#[derive(Default)]
pub struct ComboRunner {
    pub charging_ttnl: bool,
    charge_started_ms: i64,
    last_charge_tick_ms: i64,
}

impl ComboRunner {
    pub fn reset(&mut self) {
        self.charging_ttnl = false;
        self.charge_started_ms = 0;
        self.last_charge_tick_ms = 0;
    }

    pub fn try_step(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> bool {
        if self.charging_ttnl {
            let full = st.hp_percent() >= 92 && st.mp_percent() >= 92;
            if full || now_ms - self.charge_started_ms >= 5500 {
                out_pkts.push(tx::skill_not_focus(3));
                self.charging_ttnl = false;
                return true;
            }
            if now_ms - self.last_charge_tick_ms >= 950 {
                self.last_charge_tick_ms = now_ms;
                out_pkts.push(tx::skill_not_focus(2));
            }
            return true;
        }

        let allow_all = p.attack_skill_mode == "all";
        let allow_by_id = p.attack_skill_mode == "slots" && !p.attack_skill_ids.is_empty();
        if !allow_all && !allow_by_id {
            return false;
        }

        let Ok(meta) = world.meta.read() else { return false };
        let skill_ids = st.skill_ids.clone();
        for sid in skill_ids {
            let Some(sk) = meta.skills.get(&sid) else { continue };
            let tid = sk.template_id;
            if !SUPPORT_SKILL_IDS.contains(&tid) {
                continue;
            }
            if allow_by_id && !p.attack_skill_ids.contains(&tid) {
                continue;
            }
            if !is_skill_ready(st, sk, &p.attack_pace_mode, now_ms) {
                continue;
            }

            let status = match tid {
                19 => Some(9i8),  // Khiên
                13 => Some(6i8),  // Biến khỉ
                12 => Some(8i8),  // Đẻ trứng
                21 => Some(10i8), // Huýt sáo
                6 => Some(0i8),   // TDHS
                8 => {
                    if st.hp_percent() > 60 && st.mp_percent() > 60 {
                        continue;
                    }
                    select_skill_if_needed(st, tid as i16, out_pkts);
                    out_pkts.push(tx::skill_not_focus(1));
                    st.skill_last_use_ms.insert(sk.skill_id, now_ms);
                    self.charging_ttnl = true;
                    self.charge_started_ms = now_ms;
                    self.last_charge_tick_ms = now_ms;
                    return true;
                }
                7 => {
                    if st.hp_percent() > 65 {
                        continue;
                    }
                    select_skill_if_needed(st, tid as i16, out_pkts);
                    out_pkts.push(tx::attack_char(st.char_id, st.cdir));
                    st.skill_last_use_ms.insert(sk.skill_id, now_ms);
                    return true;
                }
                14 if allow_by_id => Some(7i8),
                _ => None,
            };

            if let Some(code) = status {
                select_skill_if_needed(st, tid as i16, out_pkts);
                out_pkts.push(tx::skill_not_focus(code));
                st.skill_last_use_ms.insert(sk.skill_id, now_ms);
                return true;
            }
        }
        false
    }
}

fn select_skill_if_needed(st: &mut SessionState, tpl_id: i16, out_pkts: &mut Vec<Packet>) {
    if st.selected_skill_tpl != tpl_id {
        st.selected_skill_tpl = tpl_id;
        out_pkts.push(tx::select_skill(tpl_id));
    }
}
