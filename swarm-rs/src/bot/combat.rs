use std::sync::Arc;

use crate::bot::profile::{TrainProfile, ITEM_GOLD_BAR};
use crate::bot::stats::TrainStatsTracker;
use crate::bot::tuner::AutoPacer;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{ItemSlot, MobState, SessionState};
use crate::text::fold_vi;
use crate::world::nav_move::teleport_to_capped;
use crate::world::shared::{SharedWorld, SkillMeta};

pub const PUNCH_SKILL_IDS: &[i8] = &[0, 2, 4, 17];
pub const MELEE_SKILL_IDS: &[i8] = &[0, 2, 4, 17, 9];
pub const SUPPORT_SKILL_IDS: &[i8] = &[6, 7, 8, 12, 13, 14, 19, 21];
pub const SLOW_EXTRA_CD_IDS: &[i8] = &[7, 18, 20, 22, 23];
pub const RIVAL_ATTACK_WINDOW_MS: i64 = 12_000;

/// KS vàng (nghiêm ngặt >=): HP == 50% vẫn đánh tiếp cho tụt hẳn dưới 50%; chỉ bỏ qua khi HP% < ngưỡng.
pub fn is_mob_above_ks_threshold(hp: i64, max_hp: i64, ks_skip_hp_pct: i32) -> bool {
    if ks_skip_hp_pct <= 0 || max_hp <= 0 {
        return true;
    }
    if hp <= 0 {
        return false;
    }
    (hp as i128) * 100 >= (max_hp as i128) * (ks_skip_hp_pct as i128)
}

pub fn mob_hp_permille(hp: i64, max_hp: i64) -> i64 {
    if max_hp <= 0 {
        return 1000;
    }
    if hp <= 0 {
        return 0;
    }
    (((hp as i128) * 1000) / (max_hp as i128)).clamp(0, 1000) as i64
}

/// Tọa độ gốc server của quái (`x_first`, `y_first`) khớp 1-1 với C# `UpSmProCombatHelper.MobAnchor`.
pub fn mob_anchor(m: &MobState) -> (i16, i16) {
    (
        if m.x_first > 0 { m.x_first } else { m.x },
        if m.y_first > 0 { m.y_first } else { m.y },
    )
}

pub fn pick_best_mob_ks<'a>(
    st: &SessionState,
    ks_mobs: &[&'a MobState],
    rx: i16,
    ry: i16,
) -> Option<&'a MobState> {
    let in_range = ks_mobs
        .iter()
        .copied()
        .filter(|m| {
            let (mx, my) = mob_anchor(m);
            (st.cx - mx).abs() <= rx && (st.cy - my).abs() <= ry
        })
        .max_by_key(|m| {
            let (mx, my) = mob_anchor(m);
            let dist = (st.cx - mx).abs() as i64 + (st.cy - my).abs() as i64;
            mob_hp_permille(m.hp, m.max_hp) * 100_000 - dist
        });
    if in_range.is_some() {
        return in_range;
    }
    ks_mobs.iter().copied().max_by_key(|m| {
        let (mx, my) = mob_anchor(m);
        let dist = (st.cx - mx).abs() as i64 + (st.cy - my).abs() as i64;
        mob_hp_permille(m.hp, m.max_hp) * 100_000 - dist
    })
}

pub fn pick_lowest_hp_mob<'a>(st: &SessionState, mobs: &[&'a MobState]) -> Option<&'a MobState> {
    mobs.iter().copied().min_by_key(|m| {
        let (mx, my) = mob_anchor(m);
        let dist = (st.cx - mx).abs() as i64 + (st.cy - my).abs() as i64;
        (m.hp, dist)
    })
}

/// Chọn mục tiêu + tập AoE: nếu ks_skip_hp_pct == 0 hoặc không có đối thủ đang đánh trong khu -> giữ nguyên 100% luồng train nhanh gốc.
pub fn select_combat_target<'a>(
    st: &SessionState,
    mobs: &[&'a MobState],
    pick_rx: i16,
    pick_ry: i16,
    tdlt_blink: bool,
    ks_skip_hp_pct: i32,
    now_ms: i64,
) -> Option<(&'a MobState, Vec<&'a MobState>, bool)> {
    let ks_active = ks_skip_hp_pct > 0 && now_ms <= st.rival_attack_until_ms && st.has_other_rival_unit();
    if !ks_active {
        let primary = pick_best_mob(st, mobs, pick_rx, pick_ry, tdlt_blink)?;
        return Some((primary, mobs.to_vec(), false));
    }
    let ks_mobs: Vec<&'a MobState> = mobs
        .iter()
        .copied()
        .filter(|m| is_mob_above_ks_threshold(m.hp, m.max_hp, ks_skip_hp_pct))
        .collect();
    if !ks_mobs.is_empty() {
        let primary = pick_best_mob_ks(st, &ks_mobs, pick_rx, pick_ry)?;
        return Some((primary, ks_mobs, true));
    }
    let primary = pick_lowest_hp_mob(st, mobs)?;
    Some((primary, mobs.to_vec(), true))
}

/// Chuẩn hồi chiêu giống hệt Mod PC & C# UpSmProCombatHelper.ComputeSkillCooldownMs.
pub fn compute_skill_cooldown_ms(tpl_id: i8, base_cd_ms: i32, pace_mode: &str) -> i64 {
    AutoPacer::default().compute_cooldown_ms(tpl_id, base_cd_ms, pace_mode)
}

pub fn is_tdlt_active(st: &SessionState, now_ms: i64) -> bool {
    st.is_tdlt_active(now_ms)
}

pub fn is_skill_ready(st: &SessionState, meta: &SkillMeta, pace_mode: &str, now_ms: i64) -> bool {
    is_skill_ready_with_pacer(st, meta, pace_mode, &AutoPacer::default(), now_ms)
}

pub fn is_skill_ready_with_pacer(
    st: &SessionState,
    meta: &SkillMeta,
    pace_mode: &str,
    pacer: &AutoPacer,
    now_ms: i64,
) -> bool {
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
    let Some(&last) = st.skill_last_use_ms.get(&meta.skill_id) else {
        return true;
    };
    let cd = pacer.compute_cooldown_ms(meta.template_id, meta.cooldown_ms, pace_mode);
    now_ms - last >= cd
}

pub fn pick_attack_skill(
    st: &SessionState,
    p: &TrainProfile,
    world: &Arc<SharedWorld>,
    pacer: &AutoPacer,
    now_ms: i64,
) -> Option<SkillMeta> {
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
        if !allowed || !is_skill_ready_with_pacer(st, sk, &p.attack_pace_mode, pacer, now_ms) {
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
    if use_id_filter {
        // Chỉ khóa trả None nếu nhân vật THẬT SỰ đã học ít nhất 1 chiêu trong attack_skill_ids (đang hồi chiêu/thiếu KI).
        // Nếu người dùng cấu hình nhầm ID hành tinh khác -> fallback về đấm cơ bản để không bao giờ đứng nhìn quái không đánh!
        let has_any_matching_learned = st.skill_ids.iter().any(|sid| {
            meta_guard
                .skills
                .get(sid)
                .map(|sk| p.attack_skill_ids.contains(&sk.template_id))
                .unwrap_or(false)
        });
        if has_any_matching_learned {
            return None;
        }
    }
    // Fallback về đấm cơ bản
    for sid in &st.skill_ids {
        if let Some(sk) = meta_guard.skills.get(sid) {
            if PUNCH_SKILL_IDS.contains(&sk.template_id) && is_skill_ready_with_pacer(st, sk, &p.attack_pace_mode, pacer, now_ms) {
                return Some(sk.clone());
            }
        }
    }
    None
}

/// Phân loại quái TeaMobi v250 (Mob.cs): TYPE_BAY=4, TYPE_BAY_DAU=5; còn lại (0..3) là quái dưới đất.
pub fn is_fly_mob_type(mob_type: i8) -> bool {
    matches!(mob_type, 4 | 5)
}

pub fn matches_mob_kind(mob_type: i8, filter: &str) -> bool {
    if filter.eq_ignore_ascii_case("fly") {
        is_fly_mob_type(mob_type)
    } else if filter.eq_ignore_ascii_case("ground") {
        !is_fly_mob_type(mob_type)
    } else {
        true
    }
}

pub fn is_fly_mob(m: &MobState, world: &Arc<SharedWorld>) -> bool {
    is_fly_mob_type(world.mob_type(m.template_id))
}

pub fn pick_range_reference_skill(st: &SessionState, p: &TrainProfile, world: &Arc<SharedWorld>) -> Option<SkillMeta> {
    let meta_guard = world.meta.read().ok()?;
    let mode = p.attack_skill_mode.as_str();
    let use_id_filter = mode == "slots" && !p.attack_skill_ids.is_empty();
    let slot_indices = parse_slots(&p.attack_skill_slots);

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
        if allowed {
            return Some(sk.clone());
        }
    }
    None
}

/// Tầm đánh chuẩn TeaMobi v250 khớp GameScr.cs:2427 (dx/dy thật trừ biên an toàn, không phồng 5/3 gây đánh hụt).
pub fn effective_skill_range(sk: &SkillMeta) -> (i16, i16) {
    let mut rx = if sk.dx > 0 { (sk.dx as i32 - 8).clamp(44, 280) as i16 } else { 48 };
    let mut ry = if sk.dy > 0 { (sk.dy as i32 - 6).clamp(44, 160) as i16 } else { 48 };
    if matches!(sk.template_id, 0 | 2 | 4) {
        rx = rx.min(54);
        ry = ry.min(54);
    }
    (rx, ry)
}

pub fn matches_mob_filter_ignore_alive(m: &MobState, p: &TrainProfile, world: &Arc<SharedWorld>) -> bool {
    if !matches_mob_kind(world.mob_type(m.template_id), &p.mob_kind_filter) {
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

pub fn is_mob_allowed(m: &MobState, p: &TrainProfile, world: &Arc<SharedWorld>) -> bool {
    if m.is_die || m.hp <= 0 || m.status == 0 || m.status == 1 {
        return false;
    }
    if p.skip_super_mob && m.level_boss > 0 {
        return false;
    }
    matches_mob_filter_ignore_alive(m, p, world)
}

pub fn has_any_mob_in_range(st: &SessionState, mobs: &[&MobState], rx: i16, ry: i16) -> bool {
    mobs.iter().any(|m| {
        let (mx, my) = mob_anchor(m);
        (st.cx - mx).abs() <= rx && (st.cy - my).abs() <= ry
    })
}

fn count_neighbors(center: &MobState, mobs: &[&MobState], rx: i16, ry: i16) -> i64 {
    let (cx, cy) = mob_anchor(center);
    mobs.iter()
        .filter(|o| {
            let (ox, oy) = mob_anchor(o);
            (ox - cx).abs() <= rx && (oy - cy).abs() <= ry
        })
        .count() as i64
}

pub fn pick_best_mob<'a>(
    st: &SessionState,
    mobs: &[&'a MobState],
    rx: i16,
    ry: i16,
    tdlt_instant_blink: bool,
) -> Option<&'a MobState> {
    // Pha 1: Ưu tiên quái ĐANG TRONG TẦM ĐÁNH (0 bước di chuyển, ăn cụm đông + dứt điểm quái mất máu)
    let in_range = mobs
        .iter()
        .copied()
        .filter(|m| {
            let (mx, my) = mob_anchor(m);
            (st.cx - mx).abs() <= rx && (st.cy - my).abs() <= ry
        })
        .max_by_key(|m| {
            let (mx, my) = mob_anchor(m);
            let cluster = count_neighbors(m, mobs, rx, ry);
            let hp_bonus = if m.hp <= 1 {
                2000
            } else if m.max_hp > 0 && m.hp < m.max_hp {
                600
            } else {
                0
            };
            let dist = (st.cx - mx).abs() as i64 + (st.cy - my).abs() as i64;
            cluster * 500 + hp_bonus - dist
        });
    if in_range.is_some() {
        return in_range;
    }

    // Pha 2: Hết quái trong tầm -> ưu tiên dứt điểm quái 1HP/mất máu và ăn thẳng quái sống gần nhất,
    // tuyệt đối không chạy vượt qua con sống sát nách để đuổi cụm xa (tránh hở khu bị đối thủ KS!).
    let has_rival = st.has_other_rival_unit();
    let has_close_alive = mobs.iter().any(|m| {
        let (mx, my) = mob_anchor(m);
        (st.cx - mx).abs() + (st.cy - my).abs() <= 220
    });
    let cluster_w: i64 = if !tdlt_instant_blink || has_rival {
        20
    } else if has_close_alive {
        60
    } else {
        140
    };
    mobs.iter().copied().max_by_key(|m| {
        let (mx, my) = mob_anchor(m);
        let dist = (st.cx - mx).abs() as i64 + (st.cy - my).abs() as i64;
        let cluster = count_neighbors(m, mobs, rx, ry);
        let hp_bonus = if m.hp <= 1 {
            1200
        } else if m.max_hp > 0 && m.hp < m.max_hp {
            350
        } else {
            0
        };
        cluster * cluster_w + hp_bonus - dist
    })
}

pub fn compute_cluster_stand_x(primary: &MobState, mobs: &[&MobState], range_x: i16) -> i16 {
    let (px, py) = mob_anchor(primary);
    if mobs.len() <= 1 {
        return px;
    }
    let safe_range = (range_x - 8).max(16);
    let span = ((safe_range as i32) * 2).clamp(80, 280);
    let mut sum_x: i64 = px as i64;
    let mut count: i64 = 1;
    for m in mobs {
        if m.mob_id == primary.mob_id {
            continue;
        }
        let (mx, my) = mob_anchor(m);
        if ((mx - px).abs() as i32) <= span && (my - py).abs() <= 72 {
            sum_x += mx as i64;
            count += 1;
        }
    }
    let mut center = (sum_x / count) as i16;
    let diff = center - px;
    if diff.abs() > safe_range {
        center = px + diff.signum() * safe_range;
    }
    center
}

/// Luật 17: Không bật TĐLT chỉ gửi đúng 1 mục tiêu trong cmd 54 (chặn kick "Lỗi đa mục tiêu" & anti-hack).
pub fn should_allow_aoe_targets(use_tdlt_mode: bool, max_fight: i8) -> bool {
    use_tdlt_mode && max_fight > 1
}

#[allow(clippy::too_many_arguments)]
pub fn fire_fast_attack(
    st: &mut SessionState,
    sk: &SkillMeta,
    primary: &MobState,
    valid_mobs: &[&MobState],
    use_tdlt_mode: bool,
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
        st.last_attack_sent_ms = now_ms;
        st.last_attack_mob_ids.clear();
        st.total_hits += 1;
        st.analytics.on_shot_sent(now_ms);
        return;
    }
    if sk.template_id == 10 || sk.template_id == 11 {
        out_pkts.push(tx::skill_not_focus(4));
        st.skill_last_use_ms.insert(sk.skill_id, now_ms);
        st.last_attack_sent_ms = now_ms;
        st.last_attack_mob_ids.clear();
        st.total_hits += 1;
        st.analytics.on_shot_sent(now_ms);
        return;
    }

    let allow_aoe = should_allow_aoe_targets(use_tdlt_mode, sk.max_fight);
    let max_targets = if allow_aoe { (sk.max_fight.clamp(1, 8)) as usize } else { 1 };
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
            let (mx, my) = mob_anchor(m);
            if !tdlt_wide && ((mx - st.cx).abs() > rx || (my - st.cy).abs() > ry) {
                continue;
            }
            ids.push(m.mob_id);
        }
    }

    out_pkts.push(tx::attack_mobs(&ids, st.cdir));
    st.skill_last_use_ms.insert(sk.skill_id, now_ms);
    st.last_attack_sent_ms = now_ms;
    for &mid in &ids {
        st.recent_attacked_mobs.insert(mid, now_ms);
    }
    if st.recent_attacked_mobs.len() > 32 {
        st.recent_attacked_mobs.retain(|_, &mut t| now_ms - t <= 1_500);
    }
    st.last_attack_mob_ids = ids;
    st.total_hits += 1;
    st.analytics.on_shot_sent(now_ms);
}

pub fn try_pick_item(
    st: &SessionState,
    p: &TrainProfile,
    world: &Arc<SharedWorld>,
    stats: &mut TrainStatsTracker,
    tdlt_active: bool,
    has_mob_in_range: bool,
    out_pkts: &mut Vec<Packet>,
) -> Option<String> {
    if st.free_bag_slots() == 0 {
        return None;
    }
    let normal_max_dist = if tdlt_active {
        if has_mob_in_range { 180 } else { 10_000 }
    } else {
        36
    };
    let rare_max_dist = if tdlt_active { 10_000 } else { 36 };
    let mut best: Option<(i16, i32, bool, bool, String)> = None;

    for it in &st.items {
        if it.player_id != -1 && it.player_id != st.char_id {
            continue;
        }
        let itype = world.item_type(it.template_id);
        let (want, is_rare, is_gem) = should_pick_ground_item(it.template_id, itype, p);
        if !want {
            continue;
        }
        let d = (st.cx - it.x).abs() as i32 + (st.cy - it.y).abs() as i32;
        let limit = if is_rare || is_gem { rare_max_dist } else { normal_max_dist };
        if d > limit {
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

pub fn should_pick_ground_item(template_id: i16, itype: i8, p: &TrainProfile) -> (bool, bool, bool) {
    let is_gem = template_id == 77 || template_id == 861;
    let is_gold = matches!(template_id, 188..=190) || itype == 9;
    let is_rare = template_id == ITEM_GOLD_BAR;
    let is_equip = (0..=4).contains(&itype);
    let want = is_rare
        || (is_gem && (p.auto_pick_gems || p.pick_all))
        || (is_gold && (p.auto_pick_gold || p.pick_all))
        || p.pick_item_ids.contains(&template_id)
        || (is_equip && (p.keep_all_skh || p.min_keep_stars > 0))
        || p.pick_all;
    (want, is_rare, is_gem)
}

pub fn is_skh_slot(it: &ItemSlot) -> bool {
    it.options.iter().any(|o| (127..=144).contains(&o.id) || (210..=215).contains(&o.id))
}

pub fn item_star_count(it: &ItemSlot) -> i32 {
    it.options.iter().find(|o| o.id == 107).map(|o| o.param).unwrap_or(0)
}

/// Chờ ổn định 350ms ngay sau RESET_POINT (khớp C# GameOps.IsResetPointSettling).
pub fn is_reset_point_settling(last_reset_point_ms: i64, now_ms: i64) -> bool {
    last_reset_point_ms > 0 && now_ms - last_reset_point_ms < 350
}

/// Khóa tạm blink TĐLT 8s chỉ khi dính >= 2 RESET_POINT trong cửa sổ 15s (khớp C# GameOps.IsTdltBlinkPaused).
pub fn is_tdlt_blink_paused(recent_reset_point_count: u32, last_reset_point_ms: i64, now_ms: i64) -> bool {
    last_reset_point_ms > 0 && recent_reset_point_count >= 2 && now_ms - last_reset_point_ms < 8_000
}

pub fn step_tdlt_blink(
    st: &mut SessionState,
    last_move_ms: &mut i64,
    dst_x: i16,
    dst_y: i16,
    snap_floor: bool,
    now_ms: i64,
    out_pkts: &mut Vec<Packet>,
) -> bool {
    if is_reset_point_settling(st.last_reset_point_ms, now_ms) {
        return false;
    }
    if is_tdlt_blink_paused(st.recent_reset_point_count, st.last_reset_point_ms, now_ms) {
        return step_move_bounded(st, last_move_ms, dst_x, dst_y, 108, snap_floor, now_ms, out_pkts);
    }
    if now_ms - *last_move_ms < 90 {
        return false;
    }
    *last_move_ms = now_ms;
    let max_w = st.map_grid.as_ref().map(|g| g.pxw().saturating_sub(24).max(24)).unwrap_or(2400);
    let max_h = st.map_grid.as_ref().map(|g| g.pxh().saturating_sub(24).max(24)).unwrap_or(1200);
    let nx = dst_x.clamp(24, max_w);
    let mut ny = dst_y.clamp(24, max_h);
    if snap_floor {
        if let Some(grid) = &st.map_grid {
            ny = grid.find_floor_y(&st.tile_types, nx, ny);
        }
    }
    if st.cx == nx && st.cy == ny && st.cx_send == nx && st.cy_send == ny {
        return true;
    }
    st.cdir = if nx >= st.cx { 1 } else { -1 };
    st.cx = nx;
    st.cy = ny;
    st.cx_send = nx;
    st.cy_send = ny;
    out_pkts.push(tx::char_move(!snap_floor, nx, Some(ny)));
    true
}

/// Di chuyển có giới hạn bước + BFS địa hình chuẩn 1-1 `GameOps.TeleportTo` (chống kẹt bậc cao M10 / dốc / RESET_POINT).
pub fn step_move_bounded(
    st: &mut SessionState,
    last_move_ms: &mut i64,
    dst_x: i16,
    dst_y: i16,
    max_hop: i16,
    snap_floor: bool,
    now_ms: i64,
    out_pkts: &mut Vec<Packet>,
) -> bool {
    step_move_bounded_ex(st, last_move_ms, dst_x, dst_y, max_hop, 95, snap_floor, now_ms, out_pkts)
}

#[allow(clippy::too_many_arguments)]
pub fn step_move_bounded_ex(
    st: &mut SessionState,
    last_move_ms: &mut i64,
    dst_x: i16,
    dst_y: i16,
    max_hop: i16,
    min_interval_ms: i64,
    snap_floor: bool,
    now_ms: i64,
    out_pkts: &mut Vec<Packet>,
) -> bool {
    if is_reset_point_settling(st.last_reset_point_ms, now_ms) {
        return false;
    }
    if *last_move_ms > 0 && now_ms - *last_move_ms < min_interval_ms.max(60) {
        return false;
    }
    *last_move_ms = now_ms;
    let eff_hop = if is_tdlt_blink_paused(st.recent_reset_point_count, st.last_reset_point_ms, now_ms) {
        max_hop.min(64)
    } else {
        max_hop
    };
    let _arrived = teleport_to_capped(st, dst_x, dst_y, snap_floor, eff_hop, out_pkts);
    true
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
#[path = "combat_tests.rs"]
mod tests;
