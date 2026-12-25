use std::sync::Arc;

use crate::bot::combat::{is_skill_ready, SUPPORT_SKILL_IDS};
use crate::bot::profile::TrainProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::{is_offline_map, SharedWorld};

/// Ngưỡng % HP hoặc KI để cơ chế ẩn Namek tự buff Trị thương (skill 7) lên bản thân.
pub const NAMEK_SELF_HEAL_THRESHOLD_PCT: i64 = 80;
/// Ngưỡng khẩn cấp P0.5: tự buff Trị thương ngay cả khi đang di chuyển / né Boss / chờ ổn định khu.
pub const NAMEK_EMERGENCY_HP_PCT: i64 = 45;

pub fn should_namek_self_heal(gender: i8, hp: i64, hp_max: i64, mp: i64, mp_max: i64) -> bool {
    if gender != 1 || hp <= 0 {
        return false;
    }
    let low_hp = hp_max > 0 && hp.saturating_mul(100) <= hp_max.saturating_mul(NAMEK_SELF_HEAL_THRESHOLD_PCT);
    let low_mp = mp_max > 0 && mp.saturating_mul(100) <= mp_max.saturating_mul(NAMEK_SELF_HEAL_THRESHOLD_PCT);
    low_hp || low_mp
}

pub fn should_namek_emergency_heal(gender: i8, hp: i64, hp_max: i64) -> bool {
    gender == 1 && hp > 0 && hp_max > 0 && hp.saturating_mul(100) <= hp_max.saturating_mul(NAMEK_EMERGENCY_HP_PCT)
}

#[derive(Default)]
pub struct ComboRunner {
    pub charging_ttnl: bool,
    pub last_was_namek_self_heal: bool,
    charge_started_ms: i64,
    last_charge_tick_ms: i64,
    pending_self_heal_skill_id: Option<i16>,
    pending_self_heal_fire_ms: i64,
    post_heal_hold_until_ms: i64,
    heal_verify_skill_id: Option<i16>,
    heal_verify_at_ms: i64,
    heal_pre_hp: i64,
    heal_pre_mp: i64,
    heal_retry_used: bool,
}

impl ComboRunner {
    pub fn reset(&mut self) {
        self.charging_ttnl = false;
        self.last_was_namek_self_heal = false;
        self.charge_started_ms = 0;
        self.last_charge_tick_ms = 0;
        self.pending_self_heal_skill_id = None;
        self.pending_self_heal_fire_ms = 0;
        self.post_heal_hold_until_ms = 0;
        self.heal_verify_skill_id = None;
        self.heal_verify_at_ms = 0;
    }

    pub fn has_namek_self_heal_learned(st: &SessionState, world: &Arc<SharedWorld>) -> bool {
        if st.gender != 1 {
            return false;
        }
        let Ok(meta) = world.meta.read() else { return false };
        st.skill_ids
            .iter()
            .any(|sid| meta.skills.get(sid).map(|sk| sk.template_id == 7).unwrap_or(false))
    }

    /// P0.5 khẩn cấp: Namek tụt HP <= 45% sẽ tự kích Trị thương ngay (kể cả lúc đang chạy map / né Boss / chờ ổn định khu).
    pub fn try_emergency_namek_heal(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> bool {
        self.last_was_namek_self_heal = false;
        self.maybe_verify_last_heal(st, now_ms);
        if self.pending_self_heal_skill_id.is_some() {
            return self.step_pending_self_heal(st, now_ms, out_pkts);
        }
        if is_offline_map(st.map_id) || !should_namek_emergency_heal(st.gender, st.hp, st.hp_max) {
            return false;
        }
        self.try_namek_self_heal(st, p, world, now_ms, out_pkts)
    }

    fn maybe_verify_last_heal(&mut self, st: &mut SessionState, now_ms: i64) {
        let Some(sk_id) = self.heal_verify_skill_id else { return };
        let hp_gained = st.hp > self.heal_pre_hp + (st.hp_max / 20).max(1);
        let mp_gained = st.mp > self.heal_pre_mp + (st.mp_max / 20).max(1);
        if hp_gained || mp_gained {
            self.heal_verify_skill_id = None;
            self.heal_verify_at_ms = 0;
            self.heal_retry_used = false;
            return;
        }
        if now_ms < self.heal_verify_at_ms {
            return;
        }
        self.heal_verify_skill_id = None;
        self.heal_verify_at_ms = 0;
        if !self.heal_retry_used && should_namek_self_heal(st.gender, st.hp, st.hp_max, st.mp, st.mp_max) {
            // Server bỏ qua gói -60 do lag/CD toàn cục -> cho phép thử lại đúng 1 lần thay vì khóa 44.5s
            self.heal_retry_used = true;
            st.skill_last_use_ms.remove(&sk_id);
        }
    }

    fn clear_heal_verify(&mut self) {
        self.heal_verify_skill_id = None;
        self.heal_verify_at_ms = 0;
    }

    fn step_pending_self_heal(&mut self, st: &mut SessionState, now_ms: i64, out_pkts: &mut Vec<Packet>) -> bool {
        let Some(sk_id) = self.pending_self_heal_skill_id else { return false };
        if is_offline_map(st.map_id) || st.hp <= 0 || st.is_die {
            self.pending_self_heal_skill_id = None;
            self.pending_self_heal_fire_ms = 0;
            return false;
        }
        if now_ms < self.pending_self_heal_fire_ms {
            return true;
        }
        self.pending_self_heal_skill_id = None;
        self.pending_self_heal_fire_ms = 0;
        self.fire_self_heal_now(st, sk_id, now_ms, out_pkts);
        true
    }

    fn fire_self_heal_now(&mut self, st: &mut SessionState, sk_id: i16, now_ms: i64, out_pkts: &mut Vec<Packet>) {
        self.heal_pre_hp = st.hp;
        self.heal_pre_mp = st.mp;
        self.heal_verify_skill_id = Some(sk_id);
        self.heal_verify_at_ms = now_ms + 1800;
        out_pkts.push(tx::self_heal_char(st.char_id));
        st.skill_last_use_ms.insert(sk_id, now_ms);
        self.post_heal_hold_until_ms = now_ms + 180;
        self.last_was_namek_self_heal = true;
    }

    pub fn try_step(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> bool {
        self.last_was_namek_self_heal = false;
        self.maybe_verify_last_heal(st, now_ms);

        // Pha 2 của Namek tự hồi sinh: sau khi selectSkill(7) đã ổn định 500ms -> gửi đúng 4 byte cmd -60 (charID)
        if self.pending_self_heal_skill_id.is_some() {
            return self.step_pending_self_heal(st, now_ms, out_pkts);
        }

        if now_ms < self.post_heal_hold_until_ms {
            return true;
        }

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

        // Cơ chế ẩn: acc Namek (gender == 1) có học Trị thương (ID 7) sẽ luôn tự buff lên bản thân
        // khi tụt HP hoặc KI <= 80% để hồi cả Máu & KI, không cần tick trong Combo 27 Skill.
        if self.try_namek_self_heal(st, p, world, now_ms, out_pkts) {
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
                19 => {
                    if st.protect_eff {
                        continue;
                    }
                    Some(9i8) // Khiên
                }
                13 => {
                    if st.is_monkey {
                        continue;
                    }
                    Some(6i8) // Biến khỉ
                }
                12 => {
                    if st.has_mob_me {
                        continue;
                    }
                    Some(8i8) // Đẻ trứng
                }
                21 => Some(10i8), // Huýt sáo
                6 => Some(0i8),   // TDHS
                8 => {
                    if st.hp_percent() > 60 && st.mp_percent() > 60 {
                        continue;
                    }
                    select_skill_if_needed(st, tid as i16, out_pkts);
                    out_pkts.push(tx::skill_not_focus(1));
                    st.skill_last_use_ms.insert(sk.skill_id, now_ms);
                    self.clear_heal_verify();
                    self.charging_ttnl = true;
                    self.charge_started_ms = now_ms;
                    self.last_charge_tick_ms = now_ms;
                    return true;
                }
                7 => {
                    if st.hp_percent() > NAMEK_SELF_HEAL_THRESHOLD_PCT as i32
                        && st.mp_percent() > NAMEK_SELF_HEAL_THRESHOLD_PCT as i32
                    {
                        continue;
                    }
                    self.arm_or_fire_self_heal(st, sk.skill_id, now_ms, out_pkts);
                    return true;
                }
                14 if allow_by_id => Some(7i8),
                _ => None,
            };

            if let Some(code) = status {
                select_skill_if_needed(st, tid as i16, out_pkts);
                out_pkts.push(tx::skill_not_focus(code));
                st.skill_last_use_ms.insert(sk.skill_id, now_ms);
                self.clear_heal_verify();
                return true;
            }
        }
        false
    }

    fn try_namek_self_heal(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> bool {
        if is_offline_map(st.map_id) || !should_namek_self_heal(st.gender, st.hp, st.hp_max, st.mp, st.mp_max) {
            return false;
        }
        let Ok(meta) = world.meta.read() else { return false };
        let skill_ids = st.skill_ids.clone();
        for sid in skill_ids {
            let Some(sk) = meta.skills.get(&sid) else { continue };
            if sk.template_id != 7 {
                continue;
            }
            if !is_skill_ready(st, sk, &p.attack_pace_mode, now_ms) {
                return false;
            }
            self.arm_or_fire_self_heal(st, sk.skill_id, now_ms, out_pkts);
            return true;
        }
        false
    }

    fn arm_or_fire_self_heal(&mut self, st: &mut SessionState, skill_id: i16, now_ms: i64, out_pkts: &mut Vec<Packet>) {
        if st.selected_skill_tpl != 7 {
            // Pha 1: chọn skill 7 trước và giữ nhịp 500ms (vượt CD skill đánh trước đó + RTT server TeaMobi)
            st.selected_skill_tpl = 7;
            out_pkts.push(tx::select_skill(7));
            self.pending_self_heal_skill_id = Some(skill_id);
            self.pending_self_heal_fire_ms = now_ms + 500;
        } else {
            // Đã chọn sẵn skill 7 -> gửi thẳng 4 byte cmd -60 (charID)
            self.fire_self_heal_now(st, skill_id, now_ms, out_pkts);
        }
    }
}

fn select_skill_if_needed(st: &mut SessionState, tpl_id: i16, out_pkts: &mut Vec<Packet>) {
    if st.selected_skill_tpl != tpl_id {
        st.selected_skill_tpl = tpl_id;
        out_pkts.push(tx::select_skill(tpl_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::shared::SkillMeta;

    fn make_world_with_heal() -> Arc<SharedWorld> {
        let w = SharedWorld::load(std::path::Path::new("."));
        {
            let mut m = w.meta.write().unwrap();
            m.skills.insert(
                701,
                SkillMeta {
                    skill_id: 701,
                    template_id: 7,
                    name: "Trị thương".into(),
                    skill_type: 2,
                    mana_use_type: 1,
                    mana_use: 5,
                    cooldown_ms: 44_000,
                    dx: 120,
                    dy: 120,
                    max_fight: 1,
                    damage: 0,
                },
            );
        }
        w
    }

    #[test]
    fn hidden_namek_self_heal_fires_without_ticking_skill_7_on_low_hp_or_mp() {
        assert!(!should_namek_self_heal(0, 50, 100, 50, 100)); // Trái Đất
        assert!(!should_namek_self_heal(2, 50, 100, 50, 100)); // Xayda
        assert!(!should_namek_self_heal(1, 0, 100, 50, 100));  // Đã chết
        assert!(!should_namek_self_heal(1, 90, 100, 90, 100)); // Đầy cả HP lẫn KI
        assert!(should_namek_self_heal(1, 80, 100, 95, 100));  // Tụt HP <= 80%
        assert!(should_namek_self_heal(1, 95, 100, 75, 100));  // Tụt KI <= 80%

        let world = make_world_with_heal();
        let mut st = SessionState::default();
        st.char_id = 12345;
        st.gender = 1;
        st.map_id = 83;
        st.hp = 1_000_000;
        st.hp_max = 1_000_000;
        st.mp = 700_000;
        st.mp_max = 1_000_000;
        st.skill_ids = vec![701];

        let mut p = TrainProfile::default();
        p.attack_skill_mode = "slots".into();
        p.attack_skill_ids = vec![17, 12]; // KHÔNG tick skill 7!

        // Kiểm tra hồi chiêu ngay sau khi khởi động (now_ms = 5_000 < cd 44_500ms) -> 2 pha: selectSkill(7) rồi +220ms gửi cmd -60 (4 byte)!
        let mut runner = ComboRunner::default();
        let mut pkts = Vec::new();
        assert!(runner.try_step(&mut st, &p, &world, 5_000, &mut pkts));
        assert!(!runner.last_was_namek_self_heal);
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0].cmd, 34); // Pha 1: selectSkill(7)

        // Trong 220ms đợi chuyển skill: giữ nhịp (không gửi thêm gói, không rơi sang đánh quái)
        pkts.clear();
        assert!(runner.try_step(&mut st, &p, &world, 5_100, &mut pkts));
        assert!(pkts.is_empty());

        // Đủ 500ms: Pha 2 gửi đúng 4 byte cmd -60 (charID)
        assert!(runner.try_step(&mut st, &p, &world, 5_500, &mut pkts));
        assert!(runner.last_was_namek_self_heal);
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0].cmd, -60);
        assert_eq!(pkts[0].data.len(), 4);

        // Server hồi KI lên 95% -> xác nhận heal thành công
        st.mp = 950_000;
        pkts.clear();
        assert!(!runner.try_step(&mut st, &p, &world, 7_400, &mut pkts));

        // Trong thời gian hồi chiêu 44.5s không được spam lại dù KI tụt lại 70%
        st.mp = 700_000;
        pkts.clear();
        assert!(!runner.try_step(&mut st, &p, &world, 25_000, &mut pkts));
        assert!(pkts.is_empty());

        // Đủ 44.5s + đang select sẵn skill 7 -> gửi thẳng -60 (4 byte)
        st.hp = 1_000_000;
        st.mp = 700_000;
        assert!(runner.try_step(&mut st, &p, &world, 50_000, &mut pkts));
        assert!(runner.last_was_namek_self_heal);
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0].cmd, -60);
        assert_eq!(pkts[0].data.len(), 4);
        st.mp = 950_000;
        pkts.clear();
        assert!(!runner.try_step(&mut st, &p, &world, 52_000, &mut pkts));

        // Chế độ punch_only vẫn tự buff 2 pha cho Namek
        p.attack_skill_mode = "punch_only".into();
        p.attack_skill_ids.clear();
        st.selected_skill_tpl = 17;
        st.hp = 1_000_000;
        st.mp = 700_000;
        pkts.clear();
        assert!(runner.try_step(&mut st, &p, &world, 95_000, &mut pkts));
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0].cmd, 34);
        pkts.clear();
        assert!(runner.try_step(&mut st, &p, &world, 95_500, &mut pkts));
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0].cmd, -60);
        assert_eq!(pkts[0].data.len(), 4);

        // Nếu server rớt gói (HP/MP không tăng sau 1.8s) -> tự thử lại đúng 1 lần thay vì khóa 44.5s
        pkts.clear();
        assert!(runner.try_step(&mut st, &p, &world, 97_400, &mut pkts));
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0].cmd, -60);
        // Không retry vô hạn lần thứ 2 khi đang CD
        pkts.clear();
        assert!(!runner.try_step(&mut st, &p, &world, 100_000, &mut pkts));

        // P0.5 khẩn cấp: HP <= 45% tự kích kể cả trước khi vào P5b
        let mut emer = ComboRunner::default();
        let mut st2 = SessionState::default();
        st2.char_id = 99;
        st2.gender = 1;
        st2.map_id = 83;
        st2.hp = 400_000;
        st2.hp_max = 1_000_000;
        st2.mp = 900_000;
        st2.mp_max = 1_000_000;
        st2.skill_ids = vec![701];
        pkts.clear();
        assert!(emer.try_emergency_namek_heal(&mut st2, &p, &world, 2_000, &mut pkts));
        assert_eq!(pkts[0].cmd, 34);
        pkts.clear();
        assert!(emer.try_emergency_namek_heal(&mut st2, &p, &world, 2_500, &mut pkts));
        assert_eq!(pkts[0].cmd, -60);
        assert_eq!(pkts[0].data.len(), 4);
    }

    #[test]
    fn namek_self_heal_early_confirm_and_egg_drain_no_false_retry() {
        let world = make_world_with_heal();
        {
            let mut m = world.meta.write().unwrap();
            m.skills.insert(
                1201,
                SkillMeta {
                    skill_id: 1201,
                    template_id: 12,
                    name: "Đẻ trứng".into(),
                    skill_type: 2,
                    mana_use_type: 2,
                    mana_use: 100,
                    cooldown_ms: 120_000,
                    dx: 0,
                    dy: 0,
                    max_fight: 1,
                    damage: 0,
                },
            );
        }

        let mut p = TrainProfile::default();
        p.attack_skill_mode = "slots".into();
        p.attack_skill_ids = vec![17, 12];

        // Case 1: Server hồi MP sớm (t+80ms), sau đó skill #12 Đẻ trứng đốt sạch KI về 1% trước mốc 1800ms -> KHÔNG retry ảo!
        let mut st = SessionState::default();
        st.char_id = 55;
        st.gender = 1;
        st.map_id = 83;
        st.hp = 980_000;
        st.hp_max = 1_000_000;
        st.mp = 750_000;
        st.mp_max = 1_000_000;
        st.selected_skill_tpl = 7;
        st.skill_ids = vec![701, 1201];

        let mut runner = ComboRunner::default();
        let mut pkts = Vec::new();
        assert!(runner.try_step(&mut st, &p, &world, 10_000, &mut pkts));
        assert_eq!(pkts[0].cmd, -60);

        // Server hồi đầy HP/MP sau 80ms (vẫn trong post_heal_hold 180ms) -> xác nhận sớm ngay tick này
        st.hp = 1_000_000;
        st.mp = 1_000_000;
        pkts.clear();
        assert!(runner.try_step(&mut st, &p, &world, 10_080, &mut pkts));
        assert!(pkts.is_empty());

        // Hết 180ms hold -> #12 Đẻ trứng xả sạch KI về 1%
        pkts.clear();
        assert!(runner.try_step(&mut st, &p, &world, 10_220, &mut pkts));
        assert!(pkts.iter().any(|pkt| pkt.cmd == -45));
        st.mp = 10_000;

        // Đến mốc t+1800ms: tuyệt đối KHÔNG xóa CD / KHÔNG retry #7 ảo
        pkts.clear();
        assert!(!runner.try_step(&mut st, &p, &world, 12_000, &mut pkts));
        assert!(pkts.is_empty());

        // Case 2: Nếu #12 chạy ngay khi chưa kịp thấy gói hồi từ server -> clear_heal_verify cũng chặn retry ảo
        let mut st2 = SessionState::default();
        st2.char_id = 56;
        st2.gender = 1;
        st2.map_id = 83;
        st2.hp = 980_000;
        st2.hp_max = 1_000_000;
        st2.mp = 750_000;
        st2.mp_max = 1_000_000;
        st2.selected_skill_tpl = 7;
        st2.skill_ids = vec![701, 1201];
        let mut runner2 = ComboRunner::default();
        pkts.clear();
        assert!(runner2.try_step(&mut st2, &p, &world, 20_000, &mut pkts));
        assert_eq!(pkts[0].cmd, -60);
        // Chưa kịp tăng HP/MP đã bắn #12 ở t+200ms
        pkts.clear();
        assert!(runner2.try_step(&mut st2, &p, &world, 20_200, &mut pkts));
        assert!(pkts.iter().any(|pkt| pkt.cmd == -45));
        st2.mp = 10_000;
        pkts.clear();
        assert!(!runner2.try_step(&mut st2, &p, &world, 22_000, &mut pkts));
        assert!(pkts.is_empty());
    }
}
