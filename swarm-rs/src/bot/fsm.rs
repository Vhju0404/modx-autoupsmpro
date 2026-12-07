use std::collections::VecDeque;
use std::sync::Arc;

use crate::bot::boss_radar::BossRadar;
use crate::bot::combat::{
    compute_cluster_stand_x, effective_skill_range, fire_fast_attack, is_mob_allowed,
    is_tdlt_active, pick_attack_skill, pick_best_mob, try_pick_item,
};
use crate::bot::combo::ComboRunner;
use crate::bot::goback::GobackState;
use crate::bot::profile::{TrainProfile, ITEM_GOLD_BAR};
use crate::bot::shop_bag::{count_bag_item, BagShopTask, ShopBagRunner};
use crate::bot::stats::TrainStatsTracker;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::shared::{is_offline_map, SharedWorld};
use crate::world::xmap::Navigator;

#[derive(Debug, Clone)]
pub enum OutboundEvent {
    Event { kind: String, message: String },
    Captcha { request_id: String, png_bytes: Vec<u8> },
}

pub struct BotFsm {
    pub profile: TrainProfile,
    pub stats: TrainStatsTracker,
    pub goback: GobackState,
    pub boss_radar: BossRadar,
    pub combo: ComboRunner,
    pub shop_bag: ShopBagRunner,
    pub nav: Navigator,

    pub fsm_state: String,
    pub status_text: String,
    pub paused: bool,
    pub target_reached: bool,

    active_shop_task: BagShopTask,
    was_dead: bool,
    last_alive_map: Option<u16>,
    last_alive_zone: i8,
    last_bean_ms: i64,
    last_zone_req_ms: i64,
    last_zone_switch_ms: i64,
    last_boss_report_ms: i64,
    last_anti_afk_ms: i64,
    last_attack_ms: i64,
    last_loot_ms: i64,
    last_move_ms: i64,
    session_start_ms: i64,

    // Captcha retry & char-paced sender
    captcha_last_sent_ms: i64,
    captcha_retries: u8,
    captcha_chars: VecDeque<char>,
    captcha_next_char_ms: i64,

    pub outbound: Vec<OutboundEvent>,
}

impl BotFsm {
    pub fn new(profile: TrainProfile) -> Self {
        Self {
            profile,
            stats: TrainStatsTracker::default(),
            goback: GobackState::default(),
            boss_radar: BossRadar::default(),
            combo: ComboRunner::default(),
            shop_bag: ShopBagRunner::default(),
            nav: Navigator::default(),
            fsm_state: "Init".into(),
            status_text: "Khởi động".into(),
            paused: false,
            target_reached: false,
            active_shop_task: BagShopTask::None,
            was_dead: false,
            last_alive_map: None,
            last_alive_zone: -1,
            last_bean_ms: 0,
            last_zone_req_ms: 0,
            last_zone_switch_ms: 0,
            last_boss_report_ms: 0,
            last_anti_afk_ms: 0,
            last_attack_ms: 0,
            last_loot_ms: 0,
            last_move_ms: 0,
            session_start_ms: 0,
            captcha_last_sent_ms: 0,
            captcha_retries: 0,
            captcha_chars: VecDeque::new(),
            captcha_next_char_ms: 0,
            outbound: Vec::new(),
        }
    }

    pub fn apply_profile(&mut self, profile: TrainProfile) {
        self.profile = profile;
    }

    pub fn reset_stats(&mut self, st: &SessionState, now_ms: i64) {
        let bars = count_bag_item(st, ITEM_GOLD_BAR);
        self.stats.reset(now_ms, st.power, st.potential, st.xu, bars);
    }

    pub fn capture_goback(&mut self, st: &SessionState) {
        if !st.in_world() {
            return;
        }
        self.goback.capture_explicit(&mut self.profile, st.map_id, st.zone_id, st.cx, st.cy);
        self.outbound.push(OutboundEvent::Event {
            kind: "goback_captured".into(),
            message: format!("{}|{}|{}|{}", st.map_id, st.zone_id, st.cx, st.cy),
        });
    }

    pub fn submit_captcha_answer(&mut self, answer: String) {
        self.captcha_chars.clear();
        for ch in answer.trim().chars().take(12) {
            if !ch.is_whitespace() && !ch.is_control() {
                self.captcha_chars.push_back(ch);
            }
        }
        self.captcha_next_char_ms = 0;
    }

    pub fn handle_boss_alert(
        &mut self,
        map_id: u16,
        zone_id: i8,
        ttl_sec: i64,
        st: &SessionState,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        self.boss_radar.record_boss_zone(map_id, zone_id, now_ms, ttl_sec * 1000);
        if st.in_world() && st.map_id == map_id && st.zone_id == zone_id && self.profile.dodge_boss_pk {
            self.request_switch_zone(None, &[], st, now_ms, out_pkts);
        }
    }

    pub fn request_switch_zone(
        &mut self,
        zone_id: Option<i8>,
        avoid: &[i8],
        st: &SessionState,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        if !avoid.is_empty() {
            self.profile.avoid_farm_zones = avoid.to_vec();
        }
        if !st.in_world() || st.is_die {
            return;
        }
        if let Some(z) = zone_id {
            if z >= 0 && z != st.zone_id {
                self.last_zone_switch_ms = now_ms;
                out_pkts.push(tx::request_change_zone(z));
                self.set_status("ZoneSwitch", format!("Đổi khu K{}", z));
                return;
            }
        }
        if let Some(safe) = self.boss_radar.pick_safe_zone(st, self.profile.max_players_zone, &self.profile.avoid_farm_zones, now_ms) {
            self.last_zone_switch_ms = now_ms;
            out_pkts.push(tx::request_change_zone(safe));
            self.set_status("ZoneSwitch", format!("Đổi khu vắng K{}", safe));
        } else if now_ms - self.last_zone_req_ms >= 2500 {
            self.last_zone_req_ms = now_ms;
            out_pkts.push(tx::open_ui_zone());
        }
    }

    pub fn on_map_loaded(&mut self, map_id: u16, zone_id: i8, now_ms: i64) {
        self.nav.on_map_loaded(map_id, now_ms);
        self.combo.reset();
        if !matches!(map_id, 21 | 22 | 23) {
            self.last_alive_map = Some(map_id);
            self.last_alive_zone = zone_id;
        }
    }

    pub fn tick(
        &mut self,
        st: &mut SessionState,
        world: &Arc<SharedWorld>,
        graph: &Arc<MapGraph>,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        if self.session_start_ms == 0 {
            self.session_start_ms = now_ms;
        }
        if self.paused || self.target_reached {
            return;
        }
        if !st.in_world() {
            self.set_status("Connecting", "Đang vào game");
            return;
        }

        // Xử lý tàu vũ trụ tự động hoàn tất
        if st.transport_pending {
            if !st.transport_sent && now_ms >= st.transport_ready_at_ms {
                st.transport_sent = true;
                out_pkts.push(tx::transport_now());
            } else if now_ms >= st.transport_expire_at_ms {
                st.transport_pending = false;
            }
            self.set_status("Transport", "Đang đi tàu vũ trụ");
            return;
        }

        let bars = count_bag_item(st, ITEM_GOLD_BAR);
        self.stats.ensure_baseline(now_ms, st.power, st.potential, st.xu, bars);
        self.stats.total_hits = st.total_hits as i64;

        // Kiểm tra mục tiêu dừng
        if let Some(reason) = self.check_targets_reached(st, now_ms) {
            self.target_reached = true;
            self.set_status("TargetDone", reason.clone());
            self.outbound.push(OutboundEvent::Event { kind: "target_reached".into(), message: reason });
            return;
        }

        // P0: Captcha
        if let Some(cap) = &st.captcha {
            if let Some(ch) = self.captcha_chars.front().copied() {
                if now_ms >= self.captcha_next_char_ms {
                    self.captcha_chars.pop_front();
                    self.captcha_next_char_ms = now_ms + 150;
                    out_pkts.push(tx::mob_captcha_char(ch));
                }
            } else if self.captcha_retries < 6 && (self.captcha_last_sent_ms == 0 || now_ms - self.captcha_last_sent_ms >= 8000) {
                self.captcha_last_sent_ms = now_ms;
                self.captcha_retries += 1;
                self.outbound.push(OutboundEvent::Captcha {
                    request_id: format!("cap_{}_{}", now_ms, self.captcha_retries),
                    png_bytes: cap.png_bytes.clone(),
                });
            }
            self.set_status("Captcha", "Đang giải Captcha");
            return;
        } else {
            self.captcha_retries = 0;
            self.captcha_last_sent_ms = 0;
            self.captcha_chars.clear();
        }

        // P0b: Chết -> Hồi sinh về nhà + kích hoạt Goback
        if st.is_die || st.hp <= 0 {
            if !self.was_dead {
                self.was_dead = true;
                self.stats.deaths += 1;
                if let Some(lm) = self.last_alive_map {
                    if self.boss_radar.record_death(lm, self.last_alive_zone, now_ms) {
                        self.outbound.push(OutboundEvent::Event {
                            kind: "boss_spotted".into(),
                            message: format!("{}|{}|Chết lặp", lm, self.last_alive_zone),
                        });
                    }
                }
                if self.profile.goback_enabled {
                    self.goback.trigger_home_recover("dead");
                }
            }
            self.set_status("Dead", "Hồi sinh về nhà");
            out_pkts.push(tx::return_town_from_dead());
            return;
        }
        self.was_dead = false;

        // Ăn đậu sinh tồn
        if now_ms - self.last_bean_ms >= 10_000 {
            let need_hp = self.profile.eat_bean_hp_pct > 0 && st.hp_percent() <= self.profile.eat_bean_hp_pct;
            let need_mp = self.profile.eat_bean_mp_pct > 0 && st.mp_percent() <= self.profile.eat_bean_mp_pct;
            if (need_hp || need_mp) && st.has_bean_in_bag() {
                if let Some(tpl) = st.find_bean_template_id(world) {
                    self.last_bean_ms = now_ms;
                    out_pkts.push(tx::use_item(0, 1, -1, tpl));
                }
            }
        }

        // Tiện ích thụ động (Nho, Xin đậu bang, Cây đậu ở nhà, Cộng tiềm năng)
        self.shop_bag.tick_passive(st, &self.profile, now_ms, out_pkts);

        // Chạy Navigator nếu đang di chuyển sang map khác
        if self.nav.is_busy() {
            let nav_pkts = self.nav.tick(st, graph, world, now_ms);
            out_pkts.extend(nav_pkts);
            if self.nav.is_busy() {
                return;
            }
        }

        // P1: Goback về nhà ăn Đùi Gà
        let home_map = GobackState::home_map_for_gender(st.gender);
        if self.goback.need_home_recover {
            if st.map_id != home_map {
                self.set_status("GobackHome", format!("Về nhà ({})", self.goback.recover_reason));
                self.nav.goto(home_map, st.map_id);
                return;
            }
            if st.hp_percent() < 85 || st.mp_percent() < 85 {
                self.set_status("GobackHome", "Ăn Đùi Gà hồi đầy");
                if now_ms - self.goback.last_chicken_ms >= 1100 {
                    self.goback.last_chicken_ms = now_ms;
                    out_pkts.push(tx::pick_item(-1));
                }
                return;
            }
            self.goback.need_home_recover = false;
            self.goback.recover_reason.clear();
        }

        // Hết KI + bật Goback khi hết KI (và không còn đậu)
        if GobackState::should_recover_home_for_low_mp(
            self.profile.goback_enabled,
            self.profile.goback_on_low_mp,
            st.mp,
            st.mp_max,
            self.profile.goback_mp_abs,
            self.profile.goback_mp_pct,
        ) && !st.has_bean_in_bag()
        {
            self.goback.remember_farm_pos(st.map_id, st.zone_id, st.cx, st.cy);
            self.goback.trigger_home_recover("low_mp");
            self.set_status("GobackHome", "Hết KI -> Về nhà ăn Đùi Gà");
            return;
        }

        // P3: Tác vụ Shop / Rương
        let tdlt_active = is_tdlt_active(st, now_ms);
        if self.active_shop_task == BagShopTask::None {
            self.active_shop_task = self.shop_bag.detect_task(st, &self.profile, world, tdlt_active, now_ms, out_pkts);
        }
        if self.active_shop_task != BagShopTask::None {
            let (done, lbl) = self.shop_bag.step_task(
                self.active_shop_task,
                st,
                &self.profile,
                world,
                &mut self.nav,
                now_ms,
                out_pkts,
            );
            self.set_status("ShopBag", lbl);
            if done {
                self.active_shop_task = BagShopTask::None;
                if self.profile.goback_enabled {
                    self.goback.need_return_coords = true;
                }
            }
            return;
        }

        // P4: Điều hướng tới Map Farm / Goback
        let target_map = self.goback.resolve_target_map(&self.profile);
        if st.map_id != target_map {
            self.set_status("NavigateFarm", format!("Đi tới Map {}", target_map));
            self.nav.goto(target_map, st.map_id);
            return;
        }
        self.last_alive_map = Some(st.map_id);
        self.last_alive_zone = st.zone_id;

        // P2: Radar Boss / PK
        if self.profile.dodge_boss_pk && !is_offline_map(st.map_id) {
            if let Some(hostile) = self.boss_radar.detect_hostile(st) {
                self.boss_radar.record_boss_zone(st.map_id, st.zone_id, now_ms, 600_000);
                if now_ms - self.last_boss_report_ms >= 10_000 {
                    self.last_boss_report_ms = now_ms;
                    self.outbound.push(OutboundEvent::Event {
                        kind: "boss_spotted".into(),
                        message: format!("{}|{}|{}", st.map_id, st.zone_id, hostile),
                    });
                }
                if now_ms - self.last_zone_switch_ms >= 3000 {
                    self.request_switch_zone(None, &[], st, now_ms, out_pkts);
                }
                self.set_status("DodgeBoss", format!("Né {} K{}", hostile, st.zone_id));
                return;
            }
        }

        // P4b: Chọn khu mục tiêu / né khu đông / né khu Boss
        if !is_offline_map(st.map_id) && now_ms - self.last_zone_switch_ms >= 5000 {
            let desired_zone = self.goback.resolve_target_zone(&self.profile);
            if desired_zone >= 0 && st.zone_id != desired_zone && !self.boss_radar.is_blacklisted(st.map_id, desired_zone, now_ms) {
                self.last_zone_switch_ms = now_ms;
                out_pkts.push(tx::request_change_zone(desired_zone));
                self.set_status("ZoneSelect", format!("Vào khu K{}", desired_zone));
                return;
            } else if desired_zone < 0 && !self.profile.lock_zone {
                let bad = self.boss_radar.is_blacklisted(st.map_id, st.zone_id, now_ms)
                    || (self.profile.avoid_crowded && st.count_other_players() >= self.profile.max_players_zone);
                if bad {
                    self.request_switch_zone(None, &[], st, now_ms, out_pkts);
                    return;
                }
            }
        }

        // Về đúng tọa độ Goback nếu cần
        if self.goback.need_return_coords {
            if let Some((gx, gy)) = self.goback.return_coords(&self.profile) {
                if (st.cx - gx).abs() > 36 || (st.cy - gy).abs() > 48 {
                    self.step_move_bounded(st, gx, gy, 108, now_ms, out_pkts);
                    self.set_status("GobackCoord", format!("Về điểm ({},{})", gx, gy));
                    return;
                }
            }
            self.goback.need_return_coords = false;
        }
        self.goback.remember_farm_pos(st.map_id, st.zone_id, st.cx, st.cy);

        // P5: Hút đồ rơi
        if now_ms - self.last_loot_ms >= 380 {
            if let Some(rare) = try_pick_item(st, &self.profile, world, &mut self.stats, tdlt_active, out_pkts) {
                self.last_loot_ms = now_ms;
                self.outbound.push(OutboundEvent::Event {
                    kind: "loot_rare".into(),
                    message: format!("{} tại M{} K{}", rare, st.map_id, st.zone_id),
                });
            }
        }

        // P5b: Chiêu hỗ trợ / buff
        if self.combo.try_step(st, &self.profile, world, now_ms, out_pkts) {
            self.set_status("SupportSkill", if self.combo.charging_ttnl { "Gồng TTNL" } else { "Buff hỗ trợ" });
            return;
        }

        // P5c: Combat mượt chuẩn Mod PC
        self.step_combat(st, world, tdlt_active, now_ms, out_pkts);
    }

    fn step_combat(
        &mut self,
        st: &mut SessionState,
        world: &Arc<SharedWorld>,
        tdlt_active: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        let mobs_snap: Vec<_> = st
            .mobs
            .iter()
            .filter(|m| is_mob_allowed(m, &self.profile, world))
            .cloned()
            .collect();
        if mobs_snap.is_empty() {
            self.set_status("WaitMob", "Đợi quái hồi sinh");
            if self.profile.anti_afk_mode != "off" && now_ms - self.last_anti_afk_ms >= 45_000 {
                self.last_anti_afk_ms = now_ms;
                let nx = (st.cx + if st.cx > 100 { -18 } else { 18 }).max(24);
                self.step_move_bounded(st, nx, st.cy, 48, now_ms, out_pkts);
            }
            return;
        }

        let mob_refs: Vec<&_> = mobs_snap.iter().collect();
        let Some(primary) = pick_best_mob(st, &mob_refs) else { return };
        let Some(skill) = pick_attack_skill(st, &self.profile, world, now_ms) else {
            self.set_status("Cooldown", "Hồi chiêu");
            return;
        };

        let tdlt_wide = self.profile.train_mode == "tdlt" && tdlt_active && !self.profile.tele_to_mob_tdlt;
        if !tdlt_wide {
            let (rx, ry) = effective_skill_range(&skill);
            if (st.cx - primary.x).abs() > rx || (st.cy - primary.y).abs() > ry {
                let stand_x = compute_cluster_stand_x(primary, &mob_refs, rx);
                let hop = if tdlt_active && self.profile.tele_to_mob_tdlt { 220 } else { 108 };
                self.step_move_bounded(st, stand_x, primary.y, hop, now_ms, out_pkts);
                self.set_status("MoveMob", if tdlt_active { "Áp sát (TĐLT)" } else { "Lướt tới cụm quái" });
                return;
            }
        }

        let min_gap = if self.profile.attack_pace_mode == "turbo" { 180 } else { 240 };
        if now_ms - self.last_attack_ms < min_gap {
            return;
        }

        fire_fast_attack(st, &skill, primary, &mob_refs, tdlt_wide, now_ms, out_pkts);
        self.last_attack_ms = now_ms;
        let tag = if tdlt_wide { "TĐLT Max" } else if tdlt_active { "TĐLT Tele" } else { "Up Chay" };
        self.set_status("TrainCombat", format!("{} · {}", tag, skill.name));
    }

    fn step_move_bounded(&mut self, st: &mut SessionState, dst_x: i16, dst_y: i16, max_hop: i16, now_ms: i64, out_pkts: &mut Vec<Packet>) {
        if now_ms - self.last_move_ms < 140 {
            return;
        }
        self.last_move_ms = now_ms;
        let dx = (dst_x - st.cx).clamp(-max_hop, max_hop);
        let dy = (dst_y - st.cy).clamp(-max_hop, max_hop);
        let nx = (st.cx + dx).max(24);
        let mut ny = (st.cy + dy).max(24);
        if let Some(grid) = &st.map_grid {
            ny = grid.find_floor_y(&st.tile_types, nx, ny);
        }
        st.cdir = if nx >= st.cx { 1 } else { -1 };
        st.cx = nx;
        st.cy = ny;
        st.cx_send = nx;
        st.cy_send = ny;
        out_pkts.push(tx::char_move(false, nx, Some(ny)));
    }

    fn check_targets_reached(&self, st: &SessionState, now_ms: i64) -> Option<String> {
        if self.profile.target_power > 0 && st.power >= self.profile.target_power {
            return Some(format!("Đạt SM {} >= {}", st.power, self.profile.target_power));
        }
        if self.profile.target_gold > 0 && st.xu >= self.profile.target_gold {
            return Some(format!("Đạt Vàng {} >= {}", st.xu, self.profile.target_gold));
        }
        if self.profile.max_online_minutes > 0 {
            let limit_ms = (self.profile.max_online_minutes as i64) * 60_000;
            if now_ms - self.session_start_ms >= limit_ms {
                return Some(format!("Đạt thời gian treo {} phút", self.profile.max_online_minutes));
            }
        }
        None
    }

    fn set_status(&mut self, state: &str, text: impl Into<String>) {
        self.fsm_state = state.to_string();
        self.status_text = text.into();
    }
}
