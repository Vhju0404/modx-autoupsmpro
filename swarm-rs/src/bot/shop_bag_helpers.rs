use std::collections::HashMap;
use std::sync::Arc;

use crate::bot::combat::{is_skh_slot, item_star_count};
use crate::bot::kilis_zone::compact_text;
use crate::bot::profile::{
    TrainProfile, ITEM_GOLD_BAR, ITEM_NHO_TIM, ITEM_NHO_XANH, ITEM_PORATA_1, ITEM_PORATA_2,
    ITEM_PORATA_3, ITEM_TDLT, ITEM_TDLT_2, ITEM_TDLT_3,
};
use crate::state::{ItemSlot, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;

pub const OPT_USE_MINUTES: i16 = 1;
pub const OPT_EFFECT_MINUTES: i16 = 9;
pub const UNDROPPABLE_BLACKLIST_MS: i64 = 300_000;
pub const DROP_CONFIRM_TIMEOUT_MS: i64 = 1_800;
pub const DROP_POST_CONFIRM_VERIFY_MS: i64 = 1_800;

/// Trả về số phút còn lại của vật phẩm TĐLT theo option thật (OPT 1 / OPT 9).
/// Nếu item không mang option thời gian nào -> trả None (phán đoán qua kết quả dùng thực tế).
pub fn tdlt_remaining_minutes(slot: &ItemSlot) -> Option<i32> {
    if slot.quantity <= 0 || !is_tdlt_item_id(slot.template_id) {
        return Some(0);
    }
    let mut best: Option<i32> = None;
    for opt in &slot.options {
        if opt.id == OPT_USE_MINUTES || opt.id == OPT_EFFECT_MINUTES {
            best = Some(best.map(|b| b.max(opt.param)).unwrap_or(opt.param));
        }
    }
    best
}

pub fn total_tdlt_minutes(st: &SessionState) -> i32 {
    let mut total = 0i32;
    for it in st.bag.iter().flatten() {
        if !is_tdlt_item_id(it.template_id) {
            continue;
        }
        if let Some(m) = tdlt_remaining_minutes(it) {
            if m > 0 {
                total = total.saturating_add(m);
            }
        }
    }
    total
}

/// SSOT: item TĐLT dùng được chỉ khi không cạn phút (`!= Some(0)`) và chưa quá 2 lần cắn thất bại.
pub fn is_tdlt_slot_usable(slot: &ItemSlot, exhausted_by_failed_use: bool) -> bool {
    if slot.quantity <= 0 || !is_tdlt_item_id(slot.template_id) {
        return false;
    }
    match tdlt_remaining_minutes(slot) {
        Some(0) => false,
        Some(m) if m > 0 => true,
        Some(_) => false,
        None => !exhausted_by_failed_use,
    }
}

pub fn find_usable_tdlt_slot(
    st: &SessionState,
    preferred: i16,
    fail_slot: Option<i8>,
    fail_count: u8,
) -> Option<i8> {
    let order = [preferred, ITEM_TDLT, ITEM_TDLT_2, ITEM_TDLT_3];
    for &tid in &order {
        if tid <= 0 {
            continue;
        }
        for it in st.bag.iter().flatten() {
            if it.template_id != tid {
                continue;
            }
            let exhausted = fail_slot == Some(it.index_ui) && fail_count >= 2;
            if is_tdlt_slot_usable(it, exhausted) {
                return Some(it.index_ui);
            }
        }
    }
    None
}

pub fn has_alternate_spec_buy(st: &SessionState, item_id: i16) -> bool {
    st.shop_items
        .iter()
        .any(|x| x.template_id == item_id && (x.is_buy_spec || x.buy_spec > 0))
}

pub fn is_drop_rejected_msg(text: &str) -> bool {
    let c = compact_text(text);
    c.contains("khongthevut")
        || c.contains("khongvutduoc")
        || c.contains("khongthebo")
        || c.contains("khongthehuy")
        || c.contains("vatphamsukien")
        || c.contains("cannotdrop")
}

pub fn is_slot_blacklisted(
    map: &mut HashMap<(i8, i16), i64>,
    slot_idx: i8,
    tpl_id: i16,
    now_ms: i64,
) -> bool {
    if let Some(&until) = map.get(&(slot_idx, tpl_id)) {
        if now_ms >= until {
            map.remove(&(slot_idx, tpl_id));
            return false;
        }
        return true;
    }
    false
}

pub fn find_next_droppable_slot(
    st: &SessionState,
    p: &TrainProfile,
    world: &Arc<SharedWorld>,
    undroppable: &mut HashMap<(i8, i16), i64>,
    now_ms: i64,
) -> Option<(i8, i16, i32)> {
    for it in st.bag.iter().flatten() {
        if !is_slot_allowed_to_drop(st, it.index_ui, p, world) {
            continue;
        }
        if is_slot_blacklisted(undroppable, it.index_ui, it.template_id, now_ms) {
            continue;
        }
        return Some((it.index_ui, it.template_id, it.quantity));
    }
    None
}

/// Quét toàn bộ tab shop Santa/BHM để chọn đúng `buyType` (0=Vàng, 1=Ngọc xanh, 3=Hồng Ngọc/Spec)
/// khớp Panel.cs:7837-7879 & ưu tiên Hồng Ngọc khi acc hết Ngọc xanh hoặc không đủ giá Ngọc xanh.
pub fn resolve_shop_buy_type(st: &SessionState, item_id: i16, fallback: i8) -> i8 {
    let mut has_spec = false;
    let mut has_gold = false;
    let mut has_coin = false;
    let mut min_gold = i32::MAX;
    let mut min_spec = i32::MAX;
    for it in st.shop_items.iter().filter(|x| x.template_id == item_id) {
        if it.is_buy_spec || it.buy_spec > 0 {
            has_spec = true;
            if it.buy_spec > 0 {
                min_spec = min_spec.min(it.buy_spec);
            }
        }
        if it.buy_gold > 0 {
            has_gold = true;
            min_gold = min_gold.min(it.buy_gold);
        }
        if it.buy_coin > 0 {
            has_coin = true;
        }
    }
    if has_spec || has_gold || has_coin {
        if fallback == 0 {
            if has_coin {
                return 0;
            }
            if has_gold {
                return 1;
            }
            if has_spec {
                return 3;
            }
        } else {
            let gold_short = has_gold && min_gold < i32::MAX && st.luong < min_gold;
            let spec_ok = min_spec == i32::MAX || st.luong_khoa >= min_spec;
            if has_spec && (!has_gold || ((st.luong <= 0 || gold_short) && st.luong_khoa > 0 && spec_ok)) {
                return 3;
            }
            if has_gold {
                return 1;
            }
            if has_spec {
                return 3;
            }
            if has_coin {
                return 0;
            }
        }
    }
    if fallback == 1 && st.luong <= 0 && st.luong_khoa > 0 {
        return 3;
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

pub fn pick_grape_slot(st: &SessionState, pref: &str) -> Option<i8> {
    match pref {
        "purple" => find_bag_slot(st, ITEM_NHO_TIM).or_else(|| find_bag_slot(st, ITEM_NHO_XANH)),
        "green" => find_bag_slot(st, ITEM_NHO_XANH).or_else(|| find_bag_slot(st, ITEM_NHO_TIM)),
        _ => find_bag_slot(st, ITEM_NHO_XANH).or_else(|| find_bag_slot(st, ITEM_NHO_TIM)),
    }
}

pub fn find_storable_slot(st: &SessionState, p: &TrainProfile) -> Option<i8> {
    for it in st.bag.iter().flatten() {
        let skh = p.keep_all_skh && is_skh_slot(it);
        let star = p.min_keep_stars > 0 && item_star_count(it) >= p.min_keep_stars;
        if skh || star {
            return Some(it.index_ui);
        }
    }
    None
}

pub fn find_storable_slot_filtered(
    st: &SessionState,
    p: &TrainProfile,
    blacklist: &mut HashMap<(i8, i16), i64>,
    now_ms: i64,
) -> Option<(i8, i16, i32)> {
    for it in st.bag.iter().flatten() {
        let skh = p.keep_all_skh && is_skh_slot(it);
        let star = p.min_keep_stars > 0 && item_star_count(it) >= p.min_keep_stars;
        if !(skh || star) {
            continue;
        }
        if is_slot_blacklisted(blacklist, it.index_ui, it.template_id, now_ms) {
            continue;
        }
        return Some((it.index_ui, it.template_id, it.quantity));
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

pub fn is_slot_allowed_to_drop(
    st: &SessionState,
    slot_idx: i8,
    p: &TrainProfile,
    world: &Arc<SharedWorld>,
) -> bool {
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

pub fn find_droppable_slot(
    st: &SessionState,
    p: &TrainProfile,
    world: &Arc<SharedWorld>,
) -> Option<i8> {
    for it in st.bag.iter().flatten() {
        if is_slot_allowed_to_drop(st, it.index_ui, p, world) {
            return Some(it.index_ui);
        }
    }
    None
}

pub fn find_trash_slot(
    st: &SessionState,
    p: &TrainProfile,
    world: &Arc<SharedWorld>,
) -> Option<i8> {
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

pub fn find_trash_slot_filtered(
    st: &SessionState,
    p: &TrainProfile,
    world: &Arc<SharedWorld>,
    blacklist: &mut HashMap<(i8, i16), i64>,
    now_ms: i64,
) -> Option<(i8, i16, i32)> {
    for it in st.bag.iter().flatten() {
        let t = world.item_type(it.template_id);
        if !(0..=4).contains(&t) {
            continue;
        }
        if is_skh_slot(it) || item_star_count(it) >= p.min_keep_stars {
            continue;
        }
        if is_slot_blacklisted(blacklist, it.index_ui, it.template_id, now_ms) {
            continue;
        }
        return Some((it.index_ui, it.template_id, it.quantity));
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
        if c.contains("thuong")
            || c.contains("ngaunhien")
            || c.contains("mienphi")
            || c.contains("free")
            || c.contains("random")
        {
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

pub fn find_menu_idx(options: &[String], hints: &[&str]) -> Option<usize> {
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
