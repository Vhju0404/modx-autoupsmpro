use std::sync::Arc;

use crate::bot::profile::{TrainProfile, ICON_TDLT_BUFF, ITEM_GOLD_BAR};
use crate::bot::stats::TrainStatsTracker;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{ItemSlot, MobState, SessionState};
use crate::text::fold_vi;
use crate::world::shared::{SharedWorld, SkillMeta};

pub const PUNCH_SKILL_IDS: &[i8] = &[0, 2, 4, 17];
pub const MELEE_SKILL_IDS: &[i8] = &[0, 2, 4, 17, 9];
pub const SUPPORT_SKILL_IDS: &[i8] = &[6, 7, 8, 12, 13, 14, 19, 21];
pub const SLOW_EXTRA_CD_IDS: &[i8] = &[7, 18, 20, 22, 23];

/// Chuẩn hồi chiêu giống hệt Mod PC & C# UpSmProCombatHelper.ComputeSkillCooldownMs.
pub fn compute_skill_cooldown_ms(tpl_id: i8, base_cd_ms: i32, pace_mode: &str) -> i64 {
    let cd = (base_cd_ms.max(0)) as i64;
    if SLOW_EXTRA_CD_IDS.contains(&tpl_id) {
        return cd + 500;
    }
    if pace_mode.eq_ignore_ascii_case("turbo") {
        (cd + 10).max(320)
    } else {
        (cd * 6 / 5).max(415)
    }
}

pub fn is_tdlt_active(st: &SessionState, now_ms: i64) -> bool {
    st.has_item_time(ICON_TDLT_BUFF, now_ms)
}

pub fn is_skill_ready(st: &SessionState, meta: &SkillMeta, pace_mode: &str, now_ms: i64) -> bool {
    if meta.template_id == 10 || meta.template_id == 11 {
        if st.mp < st.mp_max / 100 {
            return false;
        }
    } else if meta.mana_use_type == 1 {
        let need = st.mp_max * (meta.mana_use as i64) / 100;
        if st.mp < need {
            return false;
        }
    } else if meta.mana_use_type == 2 {
        if st.mp <= 0 {
            return false;
        }
    } else if st.mp < (meta.mana_use as i64) {
        return false;
    }
    let last = st.skill_last_use_ms.get(&meta.skill_id).copied().unwrap_or(0);
    let cd = compute_skill_cooldown_ms(meta.template_id, meta.cooldown_ms, pace_mode);
    now_ms - last >= cd
}

pub fn pick_attack_skill(st: &SessionState, p: &TrainProfile, world: &Arc<SharedWorld>, now_ms: i64) -> Option<SkillMeta> {
    let meta_guard = world.meta.read().ok()?;
    let mode = p.attack_skill_mode.as_str();
    let use_id_filter = mode == "slots" && !p.attack_skill_ids.is_empty();
    let slot_indices = parse_slots(&p.attack_skill_slots);

    let mut best: Option<(i32, SkillMeta)> = None;
    for (idx, sid) in st.skill_ids.iter().enumerate() {
        let Some(sk) = meta_guard.skills.get(sid) else { continue };
        let tid = sk.template_id;
        if SUPPORT_SKILL_IDS.contains(&tid) {
            continue;
        }
        if sk.skill_type != 1 && sk.skill_type != 4 && tid != 10 && tid != 11 {
            continue;
        }
        let allowed = match mode {
            "punch_only" => PUNCH_SKILL_IDS.contains(&tid),
            "melee_only" => MELEE_SKILL_IDS.contains(&tid),
            "all" => true,
            "slots" => {
                if use_id_filter {
                    p.attack_skill_ids.contains(&tid)
                } else {
                    slot_indices.contains(&(idx + 1))
                }
            }
            _ => MELEE_SKILL_IDS.contains(&tid),
        };
        if !allowed || !is_skill_ready(st, sk, &p.attack_pace_mode, now_ms) {
            continue;
        }
        let mut score = (sk.max_fight as i32) * 100 - sk.cooldown_ms / 50;
        if sk.skill_type == 4 {
            score += 250;
        }
        if PUNCH_SKILL_IDS.contains(&tid) {
            score += 60;
        }
        if best.as_ref().map(|(bs, _)| score > *bs).unwrap_or(true) {
            best = Some((score, sk.clone()));
        }
    }

    if let Some((_, sk)) = best {
        return Some(sk);
    }
    // Fallback về đấm cơ bản
    for sid in &st.skill_ids {
        if let Some(sk) = meta_guard.skills.get(sid) {
            if PUNCH_SKILL_IDS.contains(&sk.template_id) && is_skill_ready(st, sk, &p.attack_pace_mode, now_ms) {
                return Some(sk.clone());
            }
        }
    }
    None
}

pub fn effective_skill_range(sk: &SkillMeta) -> (i16, i16) {
    let mut rx = if sk.dx > 0 { ((sk.dx as i32) * 5 / 3).clamp(52, 340) as i16 } else { 56 };
    let mut ry = if sk.dy > 0 { ((sk.dy as i32) * 5 / 3).clamp(52, 220) as i16 } else { 56 };
    if PUNCH_SKILL_IDS.contains(&sk.template_id) {
        rx = rx.min(58);
        ry = ry.min(58);
    }
    (rx, ry)
}

pub fn is_mob_allowed(m: &MobState, p: &TrainProfile, world: &Arc<SharedWorld>) -> bool {
    if m.is_die || m.hp <= 0 || m.status == 0 || m.status == 1 {
        return false;
    }
    if p.skip_super_mob && m.level_boss > 0 {
        return false;
    }
    let max_hp = if m.max_hp > 0 { m.max_hp } else { m.hp };
    if p.min_mob_hp > 0 && max_hp < p.min_mob_hp {
        return false;
    }
    if p.max_mob_hp > 0 && max_hp > p.max_mob_hp {
        return false;
    }
    if !p.target_mob_name.is_empty() {
        let mname = fold_vi(&world.mob_name(m.template_id));
        let needle = fold_vi(&p.target_mob_name);
        if !mname.contains(&needle) {
            return false;
        }
    }
    true
}

pub fn pick_best_mob<'a>(st: &SessionState, mobs: &[&'a MobState]) -> Option<&'a MobState> {
    mobs.iter()
        .copied()
        .min_by_key(|m| (st.cx - m.x).abs() as i32 + (st.cy - m.y).abs() as i32)
}

pub fn compute_cluster_stand_x(primary: &MobState, mobs: &[&MobState], range_x: i16) -> i16 {
    if mobs.len() <= 1 {
        return primary.x;
    }
    let span = ((range_x as i32) * 2).clamp(100, 320);
    let mut sum_x: i64 = primary.x as i64;
    let mut count: i64 = 1;
    for m in mobs {
        if m.mob_id == primary.mob_id {
            continue;
        }
        if ((m.x - primary.x).abs() as i32) <= span && (m.y - primary.y).abs() <= 96 {
            sum_x += m.x as i64;
            count += 1;
        }
    }
    let mut center = (sum_x / count) as i16;
    let diff = center - primary.x;
    if diff.abs() > range_x {
        center = primary.x + diff.signum() * range_x;
    }
    center
}

pub fn fire_fast_attack(
    st: &mut SessionState,
    sk: &SkillMeta,
    primary: &MobState,
    valid_mobs: &[&MobState],
    tdlt_wide: bool,
    now_ms: i64,
    out_pkts: &mut Vec<Packet>,
) {
    if st.selected_skill_tpl != sk.template_id as i16 {
        st.selected_skill_tpl = sk.template_id as i16;
        out_pkts.push(tx::select_skill(sk.template_id as i16));
    }
    st.cdir = if primary.x >= st.cx { 1 } else { -1 };

    if sk.skill_type == 4 {
        out_pkts.push(tx::new_skill_not_focus(sk.template_id, st.cx, st.cy, st.cdir, primary.x, primary.y));
        st.skill_last_use_ms.insert(sk.skill_id, now_ms);
        st.total_hits += 1;
        return;
    }
    if sk.template_id == 10 || sk.template_id == 11 {
        out_pkts.push(tx::skill_not_focus(4));
        st.skill_last_use_ms.insert(sk.skill_id, now_ms);
        st.total_hits += 1;
        return;
    }

    let max_targets = (sk.max_fight.clamp(1, 8)) as usize;
    let (rx, ry) = effective_skill_range(sk);
    let mut ids = Vec::with_capacity(max_targets);
    ids.push(primary.mob_id);

    if max_targets > 1 {
        for m in valid_mobs {
            if ids.len() >= max_targets {
                break;
            }
            if m.mob_id == primary.mob_id {
                continue;
            }
            if !tdlt_wide && ((m.x - st.cx).abs() > rx + 40 || (m.y - st.cy).abs() > ry + 40) {
                continue;
            }
            ids.push(m.mob_id);
        }
    }

    out_pkts.push(tx::attack_mobs(&ids, st.cdir));
    st.skill_last_use_ms.insert(sk.skill_id, now_ms);
    st.total_hits += 1;
}

pub fn try_pick_item(
    st: &SessionState,
    p: &TrainProfile,
    world: &Arc<SharedWorld>,
    stats: &mut TrainStatsTracker,
    tdlt_active: bool,
    out_pkts: &mut Vec<Packet>,
) -> Option<String> {
    if st.free_bag_slots() == 0 {
        return None;
    }
    let max_dist = if tdlt_active { 10_000 } else { 120 };
    let mut best: Option<(i16, i32, bool, bool, String)> = None;

    for it in &st.items {
        if it.player_id != -1 && it.player_id != st.char_id {
            continue;
        }
        let itype = world.item_type(it.template_id);
        let is_gem = it.template_id == 77 || it.template_id == 861;
        let is_gold = matches!(it.template_id, 188..=190) || itype == 9;
        let is_rare = it.template_id == ITEM_GOLD_BAR;
        let is_equip = (0..=4).contains(&itype);

        let want = is_rare
            || (is_gem && (p.auto_pick_gems || p.pick_all))
            || (is_gold && (p.auto_pick_gold || p.pick_all))
            || p.pick_item_ids.contains(&it.template_id)
            || (is_equip && (p.keep_all_skh || p.min_keep_stars > 0))
            || p.pick_all;
        if !want {
            continue;
        }
        let d = (st.cx - it.x).abs() as i32 + (st.cy - it.y).abs() as i32;
        if d > max_dist {
            continue;
        }
        let replace = match &best {
            None => true,
            Some((_, bd, br, _, _)) => (is_rare && !*br) || (is_rare == *br && d < *bd),
        };
        if replace {
            let nm = world.item_name(it.template_id);
            best = Some((it.item_map_id, d, is_rare, is_gem, nm));
        }
    }

    if let Some((imid, _, is_rare, is_gem, nm)) = best {
        out_pkts.push(tx::pick_item(imid));
        if is_gem {
            stats.loot_gems += 1;
        }
        if is_rare {
            stats.loot_skh += 1;
            return Some(if nm.is_empty() { format!("Item #{}", imid) } else { nm });
        }
    }
    None
}

pub fn is_skh_slot(it: &ItemSlot) -> bool {
    it.options.iter().any(|o| (127..=144).contains(&o.id) || (210..=215).contains(&o.id))
}

pub fn item_star_count(it: &ItemSlot) -> i32 {
    it.options.iter().find(|o| o.id == 107).map(|o| o.param).unwrap_or(0)
}

fn parse_slots(raw: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for tok in raw.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        if let Ok(n) = tok.parse::<usize>() {
            if (1..=10).contains(&n) {
                out.push(n);
            }
        }
    }
    if out.is_empty() {
        out.push(1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown_matches_mod_pc_safe_and_turbo() {
        assert_eq!(compute_skill_cooldown_ms(0, 300, "safe_pc"), 415);
        assert_eq!(compute_skill_cooldown_ms(1, 1000, "safe_pc"), 1200);
        assert_eq!(compute_skill_cooldown_ms(7, 5000, "safe_pc"), 5500);
        assert_eq!(compute_skill_cooldown_ms(0, 300, "turbo"), 320);
    }
}
