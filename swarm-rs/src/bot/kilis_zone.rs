use std::sync::Arc;

use crate::bot::boss_radar::BossRadar;
use crate::bot::combat::matches_mob_filter_ignore_alive;
use crate::bot::profile::{TrainProfile, ICON_KILIS_BUFF};
use crate::bot::shop_bag::{total_gems, GEM_FAIL_BACKOFF_MS};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{SessionState, ZoneEntry};
use crate::text::fold_vi;
use crate::world::shared::{is_offline_map, SharedWorld};

pub const KILIS_MAP_ID: u16 = 181;
pub const OSIN_NPC_ID: i8 = 44;
pub const SAME_MAP_ZONE_COOLDOWN_MS: i64 = 10_200;

pub fn normalize_kilis_minutes(minutes: i32) -> i32 {
    match minutes {
        10 | 60 | 530 => minutes,
        _ => 0,
    }
}

pub fn required_gems_for_kilis(minutes: i32) -> i32 {
    match minutes {
        10 => 5,
        60 => 28,
        530 => 250,
        _ => 0,
    }
}

pub fn is_single_zone_map(map_id: u16) -> bool {
    matches!(map_id, 21 | 22 | 23 | 45 | 46 | 47 | 48 | 50 | 111 | 154)
}

pub fn compact_text(s: &str) -> String {
    fold_vi(s).replace(' ', "")
}

pub fn parse_zone_cooldown_sec(text: &str) -> i32 {
    parse_zone_cooldown_sec_ex(text, false)
}

pub fn parse_zone_cooldown_sec_ex(text: &str, allow_generic_wait: bool) -> i32 {
    let c = compact_text(text);
    let has_zone_hint = c.contains("doikhu") || c.contains("changezone");
    let has_generic = allow_generic_wait && (c.contains("vuilongcho") || c.contains("haycho")) && c.contains("giay");
    if !has_zone_hint && !has_generic {
        return 0;
    }
    let mut val = 0i32;
    let mut in_num = false;
    for ch in text.chars() {
        if let Some(d) = ch.to_digit(10) {
            in_num = true;
            val = (val * 10 + d as i32).min(120);
        } else if in_num {
            break;
        }
    }
    if in_num { val } else { 0 }
}

pub fn is_not_enough_gems_msg(text: &str) -> bool {
    let c = compact_text(text);
    c.contains("khongdungoc")
        || c.contains("khongduhongngoc")
        || c.contains("khongduluong")
        || c.contains("hetngoc")
        || c.contains("notenoughgem")
        || c.contains("insufficientgem")
}

pub fn is_shop_blocked_msg(text: &str) -> bool {
    if is_not_enough_gems_msg(text) {
        return true;
    }
    let c = compact_text(text);
    c.contains("chucnangbaove")
        || c.contains("baovetaikhoan")
        || c.contains("batbaove")
        || c.contains("accountprotect")
        || c.contains("khongthemua")
}

pub fn match_kilis_menu_idx(options: &[String], minutes: i32) -> Option<(usize, bool)> {
    let norm = normalize_kilis_minutes(minutes);
    if norm <= 0 || options.is_empty() {
        return None;
    }
    let tier_vi = format!("{}phut", norm);
    let tier_en = format!("{}min", norm);
    for (i, opt) in options.iter().enumerate() {
        let c = compact_text(opt);
        if c.contains(&tier_vi) || c.contains(&tier_en) {
            return Some((i, true));
        }
    }
    for (i, opt) in options.iter().enumerate() {
        let c = compact_text(opt);
        if c.contains("buahotro") || c.contains("amulet") || c.contains("supportcharm") || c.contains("supportbuff") {
            return Some((i, false));
        }
    }
    None
}

pub fn pick_empty_hop_zone(
    zones: &[ZoneEntry],
    current_zone: i8,
    radar: &mut BossRadar,
    map_id: u16,
    avoid_zones: &[i8],
    max_players: usize,
    now_ms: i64,
    rng_seed: u64,
) -> Option<i8> {
    let mut zeros = Vec::new();
    let mut min_under_cap = i32::MAX;
    let mut min_preferred = i32::MAX;

    for z in zones {
        if z.zone_id < 0 || z.zone_id == current_zone {
            continue;
        }
        if radar.is_blacklisted(map_id, z.zone_id, now_ms) || avoid_zones.contains(&z.zone_id) {
            continue;
        }
        let pl = z.num_players as i32;
        let cap = if z.max_players > 0 { z.max_players as i32 } else { 15 };
        if pl >= cap {
            continue;
        }
        if pl == 0 {
            zeros.push(z.zone_id);
        } else {
            if pl < min_under_cap {
                min_under_cap = pl;
            }
            if max_players > 0 && pl < max_players as i32 && pl < min_preferred {
                min_preferred = pl;
            }
        }
    }
    if !zeros.is_empty() {
        let non_zero: Vec<i8> = zeros.iter().copied().filter(|&z| z > 0).collect();
        let pool = if !non_zero.is_empty() { &non_zero } else { &zeros };
        return Some(pool[(rng_seed as usize) % pool.len()]);
    }
    let target_pl = if min_preferred < i32::MAX { min_preferred } else { min_under_cap };
    if target_pl == i32::MAX {
        return None;
    }
    let least: Vec<i8> = zones
        .iter()
        .filter(|z| {
            z.zone_id >= 0
                && z.zone_id != current_zone
                && !radar.is_blacklisted(map_id, z.zone_id, now_ms)
                && !avoid_zones.contains(&z.zone_id)
                && (z.num_players as i32) == target_pl
                && (z.num_players as i32) < (if z.max_players > 0 { z.max_players as i32 } else { 15 })
        })
        .map(|z| z.zone_id)
        .collect();
    if least.is_empty() {
        None
    } else {
        let non_zero: Vec<i8> = least.iter().copied().filter(|&z| z > 0).collect();
        let pool = if !non_zero.is_empty() { &non_zero } else { &least };
        Some(pool[(rng_seed as usize) % pool.len()])
    }
}

#[derive(Default)]
pub struct KilisZoneController {
    prev_map_id: Option<u16>,
    prev_zone_id: i8,
    zone_cooldown_until_ms: i64,
    empty_hop_not_before_ms: i64,
    last_empty_scan_req_ms: i64,
    pending_empty_scan_ms: i64,
    last_empty_switch_sent_ms: i64,

    kilis_attempt_start_ms: i64,
    kilis_last_action_ms: i64,
    kilis_buy_sent_ms: i64,
    kilis_fail_until_ms: i64,
    kilis_open_tries: u8,
    kilis_last_luong: i32,
    kilis_last_luong_khoa: i32,
    kilis_fail_luong: Option<(i32, i32)>,
}

impl KilisZoneController {
    pub fn clear_fail_backoff(&mut self) {
        self.kilis_fail_until_ms = 0;
        self.kilis_fail_luong = None;
    }

    pub fn has_pending_empty_scan(&self) -> bool {
        self.pending_empty_scan_ms > 0
    }

    pub fn on_map_loaded(&mut self, map_id: u16, zone_id: i8, now_ms: i64) {
        // Chuẩn Mod PC: không ép cứng chờ 10.2s mù sau khi vào khu — chỉ ổn định 600ms, cooldown thật lấy từ phản hồi server.
        if self.prev_map_id == Some(map_id) && self.prev_zone_id >= 0 && zone_id >= 0 && self.prev_zone_id != zone_id {
            self.empty_hop_not_before_ms = self.empty_hop_not_before_ms.max(now_ms + 600);
        }
        self.prev_map_id = Some(map_id);
        self.prev_zone_id = zone_id;
        self.pending_empty_scan_ms = 0;
        self.reset_kilis_attempt();
    }

    pub fn on_server_text(&mut self, text: &str, now_ms: i64) {
        let recent_zone = self.pending_empty_scan_ms > 0
            || (self.last_empty_switch_sent_ms > 0 && now_ms - self.last_empty_switch_sent_ms < 3000);
        let secs = parse_zone_cooldown_sec_ex(text, recent_zone);
        if secs > 0 {
            let until = now_ms + (secs as i64) * 1000 + 350;
            self.zone_cooldown_until_ms = self.zone_cooldown_until_ms.max(until);
            self.empty_hop_not_before_ms = self.empty_hop_not_before_ms.max(until);
            self.pending_empty_scan_ms = 0;
        }
        if self.kilis_attempt_start_ms > 0 && is_shop_blocked_msg(text) {
            self.reset_kilis_attempt();
            self.kilis_fail_luong = Some((self.kilis_last_luong, self.kilis_last_luong_khoa));
            self.kilis_fail_until_ms = now_ms + GEM_FAIL_BACKOFF_MS;
        }
    }

    fn reset_kilis_attempt(&mut self) {
        self.kilis_attempt_start_ms = 0;
        self.kilis_last_action_ms = 0;
        self.kilis_buy_sent_ms = 0;
        self.kilis_open_tries = 0;
    }

    pub fn try_step_kilis_amulet(
        &mut self,
        st: &mut SessionState,
        p: &TrainProfile,
        last_map_load_ms: i64,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> Option<String> {
        let mins = normalize_kilis_minutes(p.kilis_amulet_minutes);
        if mins <= 0 || st.map_id != KILIS_MAP_ID {
            self.reset_kilis_attempt();
            return None;
        }
        if st.has_item_time(ICON_KILIS_BUFF, now_ms) {
            self.reset_kilis_attempt();
            return None;
        }
        if last_map_load_ms <= 0 || now_ms - last_map_load_ms < 1000 {
            return None;
        }
        if let Some((fl, flk)) = self.kilis_fail_luong {
            if st.luong > fl || st.luong_khoa > flk {
                self.kilis_fail_luong = None;
                self.kilis_fail_until_ms = 0;
            }
        }
        if now_ms < self.kilis_fail_until_ms {
            return None;
        }
        let need_gems = required_gems_for_kilis(mins);
        if total_gems(st) < need_gems {
            self.reset_kilis_attempt();
            self.kilis_fail_luong = Some((st.luong, st.luong_khoa));
            self.kilis_fail_until_ms = now_ms + GEM_FAIL_BACKOFF_MS;
            return None;
        }
        self.kilis_last_luong = st.luong;
        self.kilis_last_luong_khoa = st.luong_khoa;
        if self.kilis_attempt_start_ms == 0 {
            self.kilis_attempt_start_ms = now_ms;
        }
        if now_ms - self.kilis_attempt_start_ms >= 25_000 {
            self.reset_kilis_attempt();
            self.kilis_fail_until_ms = now_ms + 30_000;
            return None;
        }

        let lbl = format!("Mua Bùa Kilis ({}p)", mins);
        if self.kilis_buy_sent_ms > 0 {
            if now_ms - self.kilis_buy_sent_ms < 2500 {
                return Some(lbl);
            }
            self.reset_kilis_attempt();
            self.kilis_fail_luong = Some((st.luong, st.luong_khoa));
            self.kilis_fail_until_ms = now_ms + GEM_FAIL_BACKOFF_MS;
            return None;
        }

        if let Some(menu) = st.menu.take() {
            if let Some((idx, is_tier)) = match_kilis_menu_idx(&menu.options, mins) {
                self.kilis_last_action_ms = now_ms;
                if menu.use_cmd22 {
                    out_pkts.push(tx::menu(menu.npc_id as i8, idx as i8, 0));
                } else {
                    out_pkts.push(tx::confirm_menu(menu.npc_id, idx as i8));
                }
                if is_tier {
                    self.kilis_buy_sent_ms = now_ms;
                }
                return Some(lbl);
            }
            self.kilis_last_action_ms = now_ms;
            return Some(lbl);
        }

        let Some(osin) = st.npcs.iter().find(|n| n.template_id == OSIN_NPC_ID).cloned() else {
            self.reset_kilis_attempt();
            self.kilis_fail_until_ms = now_ms + 30_000;
            return None;
        };
        if now_ms - self.kilis_last_action_ms < 650 {
            return Some(lbl);
        }
        if self.kilis_open_tries < 2 || (st.cx - osin.x).abs() <= 55 {
            self.kilis_open_tries = self.kilis_open_tries.saturating_add(1);
            self.kilis_last_action_ms = now_ms;
            st.last_opened_npc_id = OSIN_NPC_ID as i16;
            out_pkts.push(tx::open_menu(OSIN_NPC_ID as i16));
            return Some(lbl);
        }
        self.kilis_last_action_ms = now_ms;
        let hop = if st.reset_point_count >= 2 { 48 } else { 96 };
        let _ = crate::world::nav_move::teleport_to_capped(st, osin.x, osin.y, true, hop, out_pkts);
        Some(lbl)
    }

    pub fn try_step_empty_zone_switch(
        &mut self,
        st: &SessionState,
        p: &TrainProfile,
        world: &Arc<SharedWorld>,
        radar: &mut BossRadar,
        desired_zone: i8,
        just_picked_loot: bool,
        last_map_load_ms: i64,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (bool, bool, String) {
        if !p.switch_zone_when_empty || p.lock_zone || desired_zone >= 0 {
            return (false, false, String::new());
        }
        if is_offline_map(st.map_id) || is_single_zone_map(st.map_id) {
            return (false, false, String::new());
        }
        if !st.mobs.iter().any(|m| matches_mob_filter_ignore_alive(m, p, world)) {
            return (false, false, String::new());
        }
        if last_map_load_ms > 0 && now_ms - last_map_load_ms < 600 {
            return (false, false, String::new());
        }
        if just_picked_loot {
            return (false, false, String::new());
        }

        let wait_until = self.zone_cooldown_until_ms.max(self.empty_hop_not_before_ms);
        if now_ms < wait_until {
            let rem = ((wait_until - now_ms + 999) / 1000).max(1);
            return (false, false, format!("Hết quái · chờ đổi khu ({}s)", rem));
        }

        let fresh_list = self.pending_empty_scan_ms > 0
            && st.zones_updated_ms >= self.pending_empty_scan_ms
            && now_ms - st.zones_updated_ms < 6000;
        if fresh_list {
            let seed = (now_ms as u64) ^ ((st.char_id as u64).wrapping_mul(31)) ^ ((st.zone_id as u64).wrapping_mul(17));
            let picked = pick_empty_hop_zone(
                &st.zones,
                st.zone_id,
                radar,
                st.map_id,
                &p.avoid_farm_zones,
                p.max_players_zone,
                now_ms,
                seed,
            ).or_else(|| if st.zones.len() > 1 { Some(-1) } else { None });
            if let Some(target_zone) = picked {
                self.pending_empty_scan_ms = 0;
                self.last_empty_switch_sent_ms = now_ms;
                self.empty_hop_not_before_ms = now_ms + 1200;
                out_pkts.push(tx::request_change_zone(target_zone));
                let lbl = if target_zone >= 0 { format!("Hết quái → đổi K{}", target_zone) } else { "Hết quái → đổi khu".into() };
                return (true, true, lbl);
            }
            self.pending_empty_scan_ms = 0;
            self.empty_hop_not_before_ms = now_ms + 4000;
            return (false, false, String::new());
        }

        if self.last_empty_scan_req_ms == 0 || now_ms - self.last_empty_scan_req_ms >= 1000 {
            self.last_empty_scan_req_ms = now_ms;
            self.pending_empty_scan_ms = now_ms;
            out_pkts.push(tx::open_ui_zone());
            return (true, false, "Hết quái · đổi khu trống...".into());
        }
        (false, false, String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::profile::{ITEM_TDLT, ITEM_TDLT_2, ITEM_TDLT_3};
    use crate::bot::shop_bag::{find_any_tdlt_slot, is_protected_drop_item, is_tdlt_item_id, BagShopTask, ShopBagRunner};
    use crate::state::{ItemSlot, MenuState, NpcState};
    use crate::world::xmap::Navigator;
    use std::path::Path;

    #[test]
    fn kilis_menu_tier_and_empty_hop_and_cooldown() {
        assert_eq!(normalize_kilis_minutes(10), 10);
        assert_eq!(normalize_kilis_minutes(60), 60);
        assert_eq!(normalize_kilis_minutes(530), 530);
        assert_eq!(normalize_kilis_minutes(45), 0);
        assert_eq!(required_gems_for_kilis(10), 5);
        assert_eq!(required_gems_for_kilis(60), 28);
        assert_eq!(required_gems_for_kilis(530), 250);

        let root_opts = vec!["Về nhà".into(), "Bùa hỗ trợ".into(), "Từ chối".into()];
        assert_eq!(match_kilis_menu_idx(&root_opts, 10), Some((1, false)));
        let tier_opts = vec![
            "Đồng ý 5 ngọc 10 phút".into(),
            "Đồng ý 28 ngọc 60 phút".into(),
            "Đồng ý 250 ngọc 530 phút".into(),
            "Từ chối".into(),
        ];
        assert_eq!(match_kilis_menu_idx(&tier_opts, 10), Some((0, true)));
        assert_eq!(match_kilis_menu_idx(&tier_opts, 60), Some((1, true)));
        assert_eq!(match_kilis_menu_idx(&tier_opts, 530), Some((2, true)));

        assert_eq!(parse_zone_cooldown_sec("Bạn chỉ có thể đổi khu vực sau 7 giây nữa"), 7);
        assert_eq!(parse_zone_cooldown_sec_ex("Vui lòng chờ 5 giây nữa", true), 5);
        assert!(is_not_enough_gems_msg("Bạn không đủ ngọc để mua"));
        assert!(is_shop_blocked_msg("Chức năng bảo vệ đã được bật"));

        let bhm_root: Vec<String> = vec![
            "Thưởng Bùa 1h ngẫu nhiên".into(),
            "Kiểm tra Giao dịch 1 ngọc".into(),
            "Sách Tuyệt Kỹ".into(),
            "Cửa hàng Bùa".into(),
        ];
        let bhm_dur: Vec<String> = vec![
            "Bùa Dùng 1 giờ".into(),
            "Bùa Dùng 8 giờ".into(),
            "Bùa Dùng 1 tháng".into(),
            "Đóng".into(),
        ];
        assert_eq!(crate::bot::shop_bag::find_charm_menu_idx(&bhm_root, "1h"), Some(3));
        assert_eq!(crate::bot::shop_bag::find_charm_menu_idx(&bhm_dur, "1h"), Some(0));
        assert_eq!(crate::bot::shop_bag::find_charm_menu_idx(&bhm_dur, "8h"), Some(1));
        assert_eq!(crate::bot::shop_bag::find_charm_menu_idx(&bhm_dur, "1m"), Some(2));

        // Rust now_ms starts from 0 -> BuyCharm must trigger at now_ms=5000 (not wait 58 min) and latch on account protection
        let world_bhm = SharedWorld::load(Path::new("."));
        let mut st_bhm = SessionState::default();
        st_bhm.map_id = 43;
        st_bhm.gender = 1;
        st_bhm.luong = 20;
        st_bhm.shop_open = true;
        let mut p_bhm = TrainProfile::default();
        p_bhm.auto_buy_charm = true;
        p_bhm.charm_item_ids = vec![218];
        let mut sb_bhm = ShopBagRunner::default();
        let mut out_bhm = Vec::new();
        assert_eq!(sb_bhm.detect_task(&st_bhm, &p_bhm, &world_bhm, true, 5000, &mut out_bhm), BagShopTask::BuyCharm);
        let mut nav_bhm = Navigator::default();
        let (done_bhm1, _) = sb_bhm.step_task(BagShopTask::BuyCharm, &mut st_bhm, &p_bhm, &world_bhm, &mut nav_bhm, 5000, &mut out_bhm);
        assert!(!done_bhm1);
        sb_bhm.on_server_text("Chức năng bảo vệ đã được bật", &st_bhm, 5200);
        let (done_bhm2, _) = sb_bhm.step_task(BagShopTask::BuyCharm, &mut st_bhm, &p_bhm, &world_bhm, &mut nav_bhm, 5300, &mut out_bhm);
        assert!(done_bhm2);
        assert_eq!(sb_bhm.detect_task(&st_bhm, &p_bhm, &world_bhm, true, 10_000, &mut out_bhm), BagShopTask::None);

        let mut radar = BossRadar::default();
        radar.record_boss_zone(181, 1, 1000, 60_000);
        let zones = vec![
            ZoneEntry { zone_id: 0, num_players: 2, max_players: 15 },
            ZoneEntry { zone_id: 1, num_players: 0, max_players: 15 },
            ZoneEntry { zone_id: 2, num_players: 1, max_players: 15 },
            ZoneEntry { zone_id: 3, num_players: 0, max_players: 15 },
        ];
        assert_eq!(pick_empty_hop_zone(&zones, 0, &mut radar, 181, &[], 3, 2000, 9), Some(3));
        let busy = vec![
            ZoneEntry { zone_id: 0, num_players: 2, max_players: 15 },
            ZoneEntry { zone_id: 1, num_players: 4, max_players: 15 },
            ZoneEntry { zone_id: 2, num_players: 1, max_players: 15 },
        ];
        assert_eq!(pick_empty_hop_zone(&busy, 0, &mut BossRadar::default(), 181, &[], 3, 2000, 0), Some(2));
    }

    #[test]
    fn kilis_buy_flow_and_gem_fail_latch() {
        let mut st = SessionState::default();
        st.map_id = KILIS_MAP_ID;
        st.luong = 10;
        st.npcs.push(NpcState { template_id: OSIN_NPC_ID, status: 1, x: 200, y: 300 });
        let mut p = TrainProfile::default();
        p.kilis_amulet_minutes = 10;
        let mut kz = KilisZoneController::default();
        let mut out = Vec::new();

        assert!(kz.try_step_kilis_amulet(&mut st, &p, 1000, 3000, &mut out).is_some());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, 33); // open_menu(44)

        out.clear();
        st.menu = Some(MenuState {
            npc_id: 44,
            chat: String::new(),
            options: vec!["Về nhà".into(), "Bùa hỗ trợ".into(), "Từ chối".into()],
            is_magic_tree: false,
            use_cmd22: false,
        });
        assert!(kz.try_step_kilis_amulet(&mut st, &p, 1000, 4000, &mut out).is_some());
        assert_eq!(out[0].cmd, 32); // confirm_menu(44, 1)

        out.clear();
        st.menu = Some(MenuState {
            npc_id: 44,
            chat: String::new(),
            options: vec!["Đồng ý 5 ngọc 10 phút".into(), "Từ chối".into()],
            is_magic_tree: false,
            use_cmd22: false,
        });
        assert!(kz.try_step_kilis_amulet(&mut st, &p, 1000, 5000, &mut out).is_some());
        assert_eq!(out[0].cmd, 32); // confirm_menu(44, 0)

        // Sau 2.5s không nhận buff -> khóa gem backoff, không mở Ôsin nữa cho tới khi ngọc tăng
        out.clear();
        assert!(kz.try_step_kilis_amulet(&mut st, &p, 1000, 8000, &mut out).is_none());
        assert!(kz.try_step_kilis_amulet(&mut st, &p, 1000, 9000, &mut out).is_none());
        assert!(out.is_empty());

        // Ngọc tăng -> mở khóa ngay
        st.luong = 20;
        assert!(kz.try_step_kilis_amulet(&mut st, &p, 1000, 10_000, &mut out).is_some());
    }

    #[test]
    fn tdlt_variants_wait_for_bag_and_gem_backoff() {
        assert!(is_tdlt_item_id(ITEM_TDLT) && is_tdlt_item_id(ITEM_TDLT_2) && is_tdlt_item_id(ITEM_TDLT_3));
        assert!(is_protected_drop_item(ITEM_TDLT_2, 27) && is_protected_drop_item(ITEM_TDLT_3, 27));

        let world = SharedWorld::load(Path::new("."));
        let mut st = SessionState::default();
        st.map_id = 5;
        st.luong = 5;
        st.bag = vec![None, None, Some(ItemSlot { index_ui: 2, template_id: ITEM_TDLT_2, quantity: 1, options: vec![] })];
        assert_eq!(find_any_tdlt_slot(&st, ITEM_TDLT), Some(2));

        let mut p = TrainProfile::default();
        p.train_mode = "tdlt".into();
        p.use_tdlt_if_have = true;
        p.auto_buy_tdlt = true;
        let mut sb = ShopBagRunner::default();
        let mut out = Vec::new();
        // Dùng TĐLT 1523 trong túi & không spam trong 2.5s
        assert_eq!(sb.detect_task(&st, &p, &world, false, 5000, &mut out), BagShopTask::None);
        assert_eq!(out.len(), 1);
        out.clear();
        assert_eq!(sb.detect_task(&st, &p, &world, false, 6000, &mut out), BagShopTask::None);
        assert!(out.is_empty());

        // Không có TĐLT trong túi -> mua ở Santa phải gửi buy_type=1 (Ngọc, khớp Panel.cs:9472) và đợi túi có hàng rồi mới cắn
        st.bag = vec![None, None];
        st.shop_open = true;
        let mut nav = Navigator::default();
        let (done1, _) = sb.step_task(BagShopTask::BuyTdlt, &mut st, &p, &world, &mut nav, 10_000, &mut out);
        assert!(!done1);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, 6); // buy_item
        assert_eq!(out[0].data, vec![1, 0x02, 0x09]); // buyType=1 (Ngọc), id=521 (0x0209)
        // Server trả item 521 vào túi ở tick sau -> cắn & kết thúc
        out.clear();
        st.bag[0] = Some(ItemSlot { index_ui: 0, template_id: ITEM_TDLT, quantity: 1, options: vec![] });
        let (done2, _) = sb.step_task(BagShopTask::BuyTdlt, &mut st, &p, &world, &mut nav, 10_800, &mut out);
        assert!(done2);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -43); // use_item

        // Đổi cấu hình nóng clear_fail_backoff -> mở khóa ngay cả khi ngọc chưa đổi
        let mut kz = KilisZoneController::default();
        kz.kilis_fail_until_ms = 999_999;
        kz.kilis_fail_luong = Some((10, 0));
        kz.clear_fail_backoff();
        assert_eq!(kz.kilis_fail_until_ms, 0);
        assert_eq!(kz.kilis_fail_luong, None);
    }
}
