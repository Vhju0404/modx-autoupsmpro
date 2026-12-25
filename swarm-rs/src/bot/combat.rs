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
        return None;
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

    // Pha 2: Hết quái trong tầm -> ưu tiên dứt điểm quái 1HP/mất máu, rồi quét mượt theo cụm gần nhất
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
        if tdlt_instant_blink {
            cluster * 320 + hp_bonus - dist
        } else {
            cluster * 90 + hp_bonus - dist
        }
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
            let (mx, my) = mob_anchor(m);
            if !tdlt_wide && ((mx - st.cx).abs() > rx + 8 || (my - st.cy).abs() > ry + 6) {
                continue;
            }
            ids.push(m.mob_id);
        }
    }

    out_pkts.push(tx::attack_mobs(&ids, st.cdir));
    st.skill_last_use_ms.insert(sk.skill_id, now_ms);
    st.last_attack_sent_ms = now_ms;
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
        120
    };
    let rare_max_dist = if tdlt_active { 10_000 } else { 120 };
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
    if is_reset_point_settling(st.last_reset_point_ms, now_ms) {
        return false;
    }
    if *last_move_ms > 0 && now_ms - *last_move_ms < 95 {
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
mod tests {
    use super::*;

    #[test]
    fn cooldown_matches_mod_pc_safe_and_turbo() {
        assert_eq!(compute_skill_cooldown_ms(0, 300, "safe_pc"), 415);
        assert_eq!(compute_skill_cooldown_ms(1, 1000, "safe_pc"), 1200);
        assert_eq!(compute_skill_cooldown_ms(7, 5000, "safe_pc"), 5500);
        assert_eq!(compute_skill_cooldown_ms(0, 300, "turbo"), 390);
    }

    #[test]
    fn mob_kind_filter_distinguishes_fly_and_ground() {
        assert!(is_fly_mob_type(4));
        assert!(is_fly_mob_type(5));
        assert!(!is_fly_mob_type(1));
        assert!(matches_mob_kind(4, "fly"));
        assert!(!matches_mob_kind(1, "fly"));
        assert!(matches_mob_kind(1, "ground"));
        assert!(!matches_mob_kind(5, "ground"));
        assert!(matches_mob_kind(4, "all"));
        assert!(matches_mob_kind(1, "all"));
    }

    #[test]
    fn pick_best_mob_prefers_in_range_then_densest_cluster_for_tdlt() {
        let mut st = SessionState::default();
        st.cx = 100;
        st.cy = 360;
        let m_far_solo = MobState { mob_id: 1, template_id: 1, hp: 1000, max_hp: 1000, x: 400, y: 360, x_first: 400, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
        let m_cluster_a = MobState { mob_id: 2, template_id: 1, hp: 1000, max_hp: 1000, x: 900, y: 360, x_first: 900, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
        let m_cluster_b = MobState { mob_id: 3, template_id: 1, hp: 1000, max_hp: 1000, x: 940, y: 360, x_first: 940, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
        let m_cluster_c = MobState { mob_id: 4, template_id: 1, hp: 1000, max_hp: 1000, x: 980, y: 360, x_first: 980, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
        let list = [&m_far_solo, &m_cluster_a, &m_cluster_b, &m_cluster_c];
        // TĐLT blink -> nhảy thẳng vào cụm 3 con ở 900..980 thay vì con lẻ ở 400
        let picked = pick_best_mob(&st, &list, 140, 100, true).unwrap();
        assert!(matches!(picked.mob_id, 2 | 3 | 4));
        // Nếu có 1 con nằm ngay trong tầm -> ưu tiên dứt điểm luôn không nhảy
        let m_near = MobState { mob_id: 5, template_id: 1, hp: 500, max_hp: 1000, x: 150, y: 360, x_first: 150, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
        let list2 = [&m_far_solo, &m_cluster_a, &m_cluster_b, &m_cluster_c, &m_near];
        let picked2 = pick_best_mob(&st, &list2, 140, 100, true).unwrap();
        assert_eq!(picked2.mob_id, 5);
    }

    #[test]
    fn ks_gold_hp_threshold_and_rival_gating_rules() {
        assert!(is_mob_above_ks_threshold(1000, 1000, 50));
        assert!(is_mob_above_ks_threshold(500, 1000, 50)); // == 50% vẫn đánh tiếp
        assert!(!is_mob_above_ks_threshold(499, 1000, 50)); // < 50% bỏ qua
        assert!(is_mob_above_ks_threshold(1, 1000, 0)); // 0 = tắt

        let mut st = SessionState::default();
        st.char_id = 123;
        st.cx = 100;
        st.cy = 360;
        let m_low = MobState { mob_id: 1, template_id: 1, hp: 400, max_hp: 1000, x: 110, y: 360, x_first: 110, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
        let m_half = MobState { mob_id: 2, template_id: 1, hp: 520, max_hp: 1000, x: 115, y: 360, x_first: 115, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
        let m_fresh = MobState { mob_id: 3, template_id: 1, hp: 1000, max_hp: 1000, x: 130, y: 360, x_first: 130, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
        let all = [&m_low, &m_half, &m_fresh];

        // 1. Có đối thủ ĐỨNG NHÌN (rival_attack_until_ms = 0) -> KHÔNG kích KS, vẫn đánh bình thường
        st.others.push(crate::state::OtherCharState {
            char_id: 456, clan_id: -1, name: "Rival".into(), gender: 0, type_pk: 0, hp: 10_000, max_hp: 10_000, x: 200, y: 360, is_die: false,
        });
        let (p_afk, pool_afk, ks_afk) = select_combat_target(&st, &all, 100, 100, true, 50, 5000).unwrap();
        assert!(!ks_afk);
        assert_eq!(pool_afk.len(), 3);
        assert!(matches!(p_afk.mob_id, 1 | 2)); // normal prefers injured mob in range

        // 2. Đối thủ vừa đánh quái (cmd=54) -> kích KS: bỏ m_low (<50%), ưu tiên m_fresh (100%) trước m_half (52%)
        assert!(!st.is_rival_attacker(123));
        assert!(!st.is_rival_attacker(-123));
        assert!(st.is_rival_attacker(456));
        assert!(st.is_rival_attacker(-456));
        st.rival_attack_until_ms = 5000 + RIVAL_ATTACK_WINDOW_MS;
        let (p_ks, pool_ks, ks_on) = select_combat_target(&st, &all, 100, 100, true, 50, 6000).unwrap();
        assert!(ks_on);
        assert_eq!(pool_ks.len(), 2);
        assert!(!pool_ks.iter().any(|m| m.mob_id == 1));
        assert_eq!(p_ks.mob_id, 3);

        // 3. Toàn bộ quái đã < 50% -> fallback dứt điểm con ít máu nhất chống đứng chờ
        let m_low2 = MobState { mob_id: 4, template_id: 1, hp: 200, max_hp: 1000, x: 200, y: 360, x_first: 200, y_first: 360, status: 5, level_boss: 0, is_boss: false, is_die: false };
        let only_low = [&m_low, &m_low2];
        let (p_fb, _, ks_fb) = select_combat_target(&st, &only_low, 100, 100, true, 50, 6000).unwrap();
        assert!(ks_fb);
        assert_eq!(p_fb.mob_id, 4);
    }

    #[test]
    fn step_move_bounded_climbs_multi_tier_m10_ledge_without_y_trap() {
        use crate::world::shared::MapGrid;
        // Mô phỏng địa hình 2 tầng như Thung lũng Namếc (M10):
        // Sàn dưới y = 384 (row 16), bậc trên y = 240 (row 10, cao hơn 144px > max_hop 108px!)
        let w = 40usize;
        let h = 20usize;
        let mut tiles = vec![0i32; w * h];
        for x in 0..w {
            tiles[16 * w + x] = 2 | 4096; // T_TOP | T_SOLIDGROUND (y=384)
            for y in 17..h {
                tiles[y * w + x] = 4096;
            }
        }
        // Bậc cao ở x = 18..35, row 10 (y=240)
        for x in 18..35 {
            tiles[10 * w + x] = 2; // T_TOP one-way ledge
        }
        let mut st = SessionState::default();
        st.map_id = 10;
        st.cx = 200;
        st.cy = 384;
        st.map_grid = Some(Arc::new(MapGrid { tmw: w as u16, tmh: h as u16, maps: vec![0; w * h] }));
        st.tile_types = tiles;

        let mut last_move = 0i64;
        let mut out = Vec::new();
        for step in 0..12 {
            let now = 1000 + step * 110;
            step_move_bounded(&mut st, &mut last_move, 600, 240, 108, true, now, &mut out);
            if (st.cx - 600).abs() <= 48 && (st.cy - 240).abs() <= 48 {
                break;
            }
        }
        assert!(
            (st.cx - 600).abs() <= 48 && (st.cy - 240).abs() <= 48,
            "Up Chay must climb >108px ledge cleanly without Y-trap, ended at ({},{})",
            st.cx, st.cy
        );
    }
}
