use std::collections::VecDeque;
use std::sync::Arc;

use crate::bot::boss_radar::BossRadar;
use crate::bot::combat::{
    compute_cluster_stand_x, effective_skill_range, fire_fast_attack, has_any_mob_in_range,
    is_fly_mob, is_mob_allowed, is_tdlt_active, pick_attack_skill, pick_range_reference_skill,
    select_combat_target, step_move_bounded, step_tdlt_blink, try_pick_item,
};
use crate::bot::combo::ComboRunner;
use crate::bot::goback::GobackState;
use crate::bot::kilis_zone::KilisZoneController;
use crate::bot::profile::{TrainProfile, ITEM_GOLD_BAR};
use crate::bot::shop_bag::{count_bag_item, BagShopTask, ShopBagRunner};
use crate::bot::stats::TrainStatsTracker;
use crate::bot::tuner::AutoPacer;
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
    pub pacer: AutoPacer,
    pub goback: GobackState,
    pub boss_radar: BossRadar,
    pub combo: ComboRunner,
    pub shop_bag: ShopBagRunner,
    pub kilis_zone: KilisZoneController,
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
    pending_zone_switch: bool,
    pending_zone_switch_ms: i64,
    last_map_load_ms: i64,
    last_boss_report_ms: i64,
    last_maint_report_ms: i64,
    last_anti_afk_ms: i64,
    last_attack_ms: i64,
    last_loot_ms: i64,
    last_move_ms: i64,
    last_target_mob_id: Option<u8>,
    same_mob_miss_count: u8,
    wait_mob_since_ms: i64,
    wrong_zone_since_ms: i64,
    entered_target_farm: bool,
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
            pacer: AutoPacer::default(),
            goback: GobackState::default(),
            boss_radar: BossRadar::default(),
            combo: ComboRunner::default(),
            shop_bag: ShopBagRunner::default(),
            kilis_zone: KilisZoneController::default(),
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
            pending_zone_switch: false,
            pending_zone_switch_ms: 0,
            last_map_load_ms: 0,
            last_boss_report_ms: 0,
            last_maint_report_ms: 0,
            last_anti_afk_ms: 0,
            last_attack_ms: 0,
            last_loot_ms: 0,
            last_move_ms: 0,
            last_target_mob_id: None,
            same_mob_miss_count: 0,
            wait_mob_since_ms: 0,
            wrong_zone_since_ms: 0,
            entered_target_farm: false,
            session_start_ms: 0,
            captcha_last_sent_ms: 0,
            captcha_retries: 0,
            captcha_chars: VecDeque::new(),
            captcha_next_char_ms: 0,
            outbound: Vec::new(),
        }
    }

    pub fn apply_profile(&mut self, profile: TrainProfile) {
        let (old_map, old_zone) = (self.goback.resolve_target_map(&self.profile), self.goback.resolve_target_zone(&self.profile));
        let (old_kilis, old_tdlt, old_tid) = (self.profile.kilis_amulet_minutes, self.profile.auto_buy_tdlt, self.profile.tdlt_item_id);
        let (old_ch, old_ch_dur, old_ch_ids) = (self.profile.auto_buy_charm, self.profile.charm_duration.clone(), self.profile.charm_item_ids.clone());
        self.profile = profile;
        if self.profile.kilis_amulet_minutes != old_kilis { self.kilis_zone.clear_fail_backoff(); }
        if self.profile.auto_buy_tdlt != old_tdlt || self.profile.tdlt_item_id != old_tid { self.shop_bag.clear_tdlt_fail_backoff(); }
        if self.profile.auto_buy_charm != old_ch || self.profile.charm_duration != old_ch_dur || self.profile.charm_item_ids != old_ch_ids { self.shop_bag.clear_charm_backoff(); }
        let (new_map, new_zone) = (self.goback.resolve_target_map(&self.profile), self.goback.resolve_target_zone(&self.profile));
        if new_map != old_map {
            self.nav.cancel();
            self.goback.need_return_coords = false;
            self.last_zone_switch_ms = 0; self.wrong_zone_since_ms = 0; self.pacer.clear_pending();
        } else if new_zone != old_zone {
            self.last_zone_switch_ms = 0; self.wrong_zone_since_ms = 0; self.pacer.clear_pending();
        }
    }

    pub fn reset_stats(&mut self, st: &mut SessionState, now_ms: i64) {
        st.total_hits = 0;
        st.mobs_killed = 0;
        self.pacer.reset_stats();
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

    pub fn report_maintenance_if_detected(&mut self, text: &str, now_ms: i64) {
        if !crate::text::is_system_maintenance_notice(text) {
            return;
        }
        if self.last_maint_report_ms != 0 && now_ms - self.last_maint_report_ms < 60_000 {
            return;
        }
        self.last_maint_report_ms = now_ms;
        let short: String = text.trim().chars().take(120).collect();
        self.outbound.push(OutboundEvent::Event {
            kind: "server_maintenance".into(),
            message: short,
        });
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
        let fresh_zones = st.zones_updated_ms >= st.map_entered_ms
            && st.zones_updated_ms > 0
            && now_ms - st.zones_updated_ms < 15_000;
        if !fresh_zones {
            self.pending_zone_switch = true;
            self.pending_zone_switch_ms = now_ms;
            if now_ms - self.last_zone_req_ms >= 1800 {
                self.last_zone_req_ms = now_ms;
                out_pkts.push(tx::open_ui_zone());
                self.set_status("ZoneScan", "Quét danh sách khu vắng...");
            }
            return;
        }
        self.pending_zone_switch = false;
        let picked = self
            .boss_radar
            .pick_safe_zone(st, self.profile.max_players_zone, &self.profile.avoid_farm_zones, now_ms)
            .or_else(|| {
                let cur_pl = st.count_other_players();
                self.boss_radar.pick_safe_zone(st, cur_pl, &self.profile.avoid_farm_zones, now_ms)
            });
        if let Some(safe) = picked {
            self.last_zone_switch_ms = now_ms;
            out_pkts.push(tx::request_change_zone(safe));
            self.set_status("ZoneSwitch", format!("Đổi khu vắng K{}", safe));
        } else if now_ms - self.last_zone_req_ms >= 8000 {
            self.last_zone_req_ms = now_ms;
            out_pkts.push(tx::open_ui_zone());
        }
    }

    pub fn on_server_text(&mut self, text: &str, st: &SessionState, now_ms: i64) {
        self.kilis_zone.on_server_text(text, now_ms);
        self.shop_bag.on_server_text(text, st, now_ms);
    }

    pub fn on_map_loaded(&mut self, map_id: u16, zone_id: i8, now_ms: i64) {
        self.nav.on_map_loaded(map_id, now_ms);
        self.kilis_zone.on_map_loaded(map_id, zone_id, now_ms);
        self.combo.reset();
        self.pacer.on_zone_change();
        self.last_map_load_ms = now_ms;
        self.pending_zone_switch = false;
        self.wait_mob_since_ms = 0;
        self.wrong_zone_since_ms = 0;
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
            if st.has_entered_world() && st.is_loading_map {
                self.set_status("LoadingMap", "Đang tải bản đồ");
                return;
            }
            let msg = match &st.last_dialog {
                Some(d) if !d.is_empty() => {
                    let short: String = d.chars().take(72).collect();
                    format!("Đang vào game · {}", short)
                }
                _ => "Đang vào game".into(),
            };
            self.set_status("Connecting", msg);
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
        // Dùng số đòn server xác nhận thật (-9/-12/45) cho hits_per_min — không bao giờ hiện số đòn gửi ảo
        self.stats.total_hits = self.pacer.confirmed_hits as i64;
        self.stats.mobs_killed = st.mobs_killed as i64;
        self.stats.hit_accuracy_pct = self.pacer.accuracy_pct();
        self.stats.effective_cd_ms = self.pacer.last_effective_cd_ms;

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
            self.pacer.clear_pending();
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

        // P0.5: Namek khẩn cấp (HP <= 45%) — tự buff Trị thương ngay cả khi đang chạy map / né Boss / chờ ổn định khu
        if self.combo.try_emergency_namek_heal(st, &self.profile, world, now_ms, out_pkts) {
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            if self.combo.last_was_namek_self_heal {
                self.outbound.push(OutboundEvent::Event {
                    kind: "namek_heal".into(),
                    message: format!("Tự hồi sinh NM (HP {}% / KI {}%)", st.hp_percent(), st.mp_percent()),
                });
            }
            self.set_status("SupportSkill", "Tự hồi sinh NM");
            return;
        }

        // Tiện ích thụ động (Nho, Xin đậu bang, Cây đậu, Tiềm năng, Bông tai Porata, Vứt/Dùng item theo ID)
        self.shop_bag.tick_passive(st, &self.profile, world, now_ms, out_pkts);

        // Chạy Navigator nếu đang di chuyển sang map khác
        if self.nav.is_busy() {
            self.pacer.clear_pending();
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

        // Hết KI + bật Goback khi hết KI (và không còn đậu) — Namek có #7 tự hồi KI nên không cần về nhà ăn gà nếu HP > 40%
        let namek_can_self_recover_mp =
            ComboRunner::has_namek_self_heal_learned(st, world) && st.hp_percent() > 40;
        if !namek_can_self_recover_mp
            && GobackState::should_recover_home_for_low_mp(
                self.profile.goback_enabled,
                self.profile.goback_on_low_mp,
                st.mp,
                st.mp_max,
                self.profile.goback_mp_abs,
                self.profile.goback_mp_pct,
            )
            && !st.has_bean_in_bag()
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
        let desired_zone = self.goback.resolve_target_zone(&self.profile);
        if !is_offline_map(st.map_id) {
            if desired_zone >= 0 && st.zone_id != desired_zone && !self.boss_radar.is_blacklisted(st.map_id, desired_zone, now_ms) {
                if self.wrong_zone_since_ms == 0 {
                    self.wrong_zone_since_ms = now_ms;
                }
                let retry_gap = if now_ms - self.wrong_zone_since_ms < 15_000 { 2200 } else { 8000 };
                if self.last_zone_switch_ms == 0 || now_ms - self.last_zone_switch_ms >= retry_gap {
                    self.last_zone_switch_ms = now_ms;
                    self.pacer.clear_pending();
                    out_pkts.push(tx::request_change_zone(desired_zone));
                    self.set_status("ZoneSelect", format!("Vào khu K{}", desired_zone));
                    return;
                }
                // Đợi vào đúng khu mục tiêu trong 15s đầu (không spam đòn & làm nhiễu thống kê ở khu K0 cũ)
                if now_ms - self.wrong_zone_since_ms < 15_000 {
                    self.pacer.clear_pending();
                    self.set_status("ZoneSelect", format!("Đợi vào khu K{}", desired_zone));
                    return;
                }
            } else {
                self.wrong_zone_since_ms = 0;
                if self.pending_zone_switch && desired_zone < 0 && !self.profile.lock_zone {
                    if now_ms - self.pending_zone_switch_ms > 12_000 {
                        self.pending_zone_switch = false;
                    } else if st.zones_updated_ms >= st.map_entered_ms && st.zones_updated_ms > 0 && now_ms - st.zones_updated_ms < 15_000 {
                        self.pacer.clear_pending();
                        self.request_switch_zone(None, &[], st, now_ms, out_pkts);
                        return;
                    }
                }
                if desired_zone < 0 && !self.profile.lock_zone && (self.last_zone_switch_ms == 0 || now_ms - self.last_zone_switch_ms >= 5000) {
                    let in_avoid = self.profile.auto_split_zones && self.profile.avoid_farm_zones.contains(&st.zone_id);
                    let bad = self.boss_radar.is_blacklisted(st.map_id, st.zone_id, now_ms)
                        || in_avoid
                        || (self.profile.avoid_crowded && st.count_other_players() >= self.profile.max_players_zone);
                    if bad {
                        self.pacer.clear_pending();
                        self.request_switch_zone(None, &[], st, now_ms, out_pkts);
                        return;
                    }
                }
            }
        }

        // Lần đầu đặt chân đúng Map + Khu mục tiêu -> chốt mốc đo sạch từ 0 (không lẫn thời gian chạy đường/K0)
        if !self.entered_target_farm && (desired_zone < 0 || st.zone_id == desired_zone) {
            self.entered_target_farm = true;
            self.reset_stats(st, now_ms);
        }

        // Về đúng tọa độ Goback nếu cần
        if self.goback.need_return_coords {
            if let Some((gx, gy)) = self.goback.return_coords(&self.profile) {
                if (st.cx - gx).abs() > 36 || (st.cy - gy).abs() > 48 {
                    step_move_bounded(st, &mut self.last_move_ms, gx, gy, 108, true, now_ms, out_pkts);
                    self.set_status("GobackCoord", format!("Về điểm ({},{})", gx, gy));
                    return;
                }
            }
            self.goback.need_return_coords = false;
        }
        self.goback.remember_farm_pos(st.map_id, st.zone_id, st.cx, st.cy);
        if self.profile.kilis_amulet_minutes > 0 {
            if let Some(lbl) = self.kilis_zone.try_step_kilis_amulet(st, &self.profile, self.last_map_load_ms, now_ms, out_pkts) { self.set_status("KilisAmulet", lbl); return; }
        }

        let mobs_snap: Vec<_> = st
            .mobs
            .iter()
            .filter(|m| is_mob_allowed(m, &self.profile, world))
            .cloned()
            .collect();
        let mob_refs_pre: Vec<&_> = mobs_snap.iter().collect();
        let ref_skill = pick_range_reference_skill(st, &self.profile, world);
        let (ref_rx, ref_ry) = ref_skill.as_ref().map(effective_skill_range).unwrap_or((48, 48));
        let has_mob_in_range = has_any_mob_in_range(st, &mob_refs_pre, ref_rx, ref_ry);

        // P5: Hút đồ rơi thông minh (đang dọn cụm quái chỉ hút <= 180px + đồ hiếm; dọn xong hút toàn map TĐLT)
        let mut picked_loot = false;
        if now_ms - self.last_loot_ms >= 380 {
            let prev_pkts = out_pkts.len();
            if let Some(rare) = try_pick_item(st, &self.profile, world, &mut self.stats, tdlt_active, has_mob_in_range, out_pkts) {
                self.last_loot_ms = now_ms;
                self.outbound.push(OutboundEvent::Event {
                    kind: "loot_rare".into(),
                    message: format!("{} tại M{} K{}", rare, st.map_id, st.zone_id),
                });
            }
            if out_pkts.len() > prev_pkts { picked_loot = true; self.last_loot_ms = now_ms; }
        }

        // P5b: Chiêu hỗ trợ / buff (gồm cơ chế ẩn Namek tự hồi sinh hồi HP/KI — đợi vào đúng khu & ổn định 1.2s)
        let desired_zone_now = self.goback.resolve_target_zone(&self.profile);
        let settling_zone = (self.last_map_load_ms > 0 && now_ms - self.last_map_load_ms < 1200)
            || (desired_zone_now >= 0 && st.zone_id != desired_zone_now && self.last_zone_switch_ms > 0 && now_ms - self.last_zone_switch_ms < 7500);
        if !settling_zone && self.combo.try_step(st, &self.profile, world, now_ms, out_pkts) {
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            if self.combo.last_was_namek_self_heal {
                self.outbound.push(OutboundEvent::Event {
                    kind: "namek_heal".into(),
                    message: format!("Tự hồi sinh NM (HP {}% / KI {}%)", st.hp_percent(), st.mp_percent()),
                });
            }
            let sup_text = if self.combo.charging_ttnl {
                "Gồng TTNL"
            } else if self.combo.last_was_namek_self_heal {
                "Tự hồi sinh NM"
            } else {
                "Buff hỗ trợ"
            };
            self.set_status("SupportSkill", sup_text);
            return;
        }

        // P5c: Tàn sát cả khu mượt chuẩn TeaMobi v250 (Blink 0 hoạt ảnh + đánh ngay cùng tick)
        self.step_combat(st, world, &mobs_snap, ref_skill.as_ref(), tdlt_active, picked_loot, now_ms, out_pkts);
    }

    fn step_combat(
        &mut self,
        st: &mut SessionState,
        world: &Arc<SharedWorld>,
        mobs_snap: &[crate::state::MobState],
        ref_skill: Option<&crate::world::shared::SkillMeta>,
        tdlt_active: bool,
        picked_loot: bool,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) {
        if mobs_snap.is_empty() {
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            self.same_mob_miss_count = 0;
            if self.wait_mob_since_ms == 0 {
                self.wait_mob_since_ms = now_ms;
            } else if now_ms - self.wait_mob_since_ms >= 16_000
                && !is_offline_map(st.map_id)
                && !st.mobs.is_empty()
                && st.mobs.iter().all(|m| m.is_die || m.hp <= 0 || m.status == 0)
            {
                // Anti-stuck WaitMob watchdog: quái NRO hồi sinh 5-8s; nếu kẹt chết giả >16s do mất gói -13 -> tự hồi để quét lại!
                self.wait_mob_since_ms = now_ms;
                for m in &mut st.mobs {
                    m.is_die = false;
                    m.status = 5;
                    if m.hp <= 0 {
                        m.hp = m.max_hp.max(1);
                    }
                }
                return;
            }
            if self.profile.switch_zone_when_empty {
                let (acted, switched, lbl) = self.kilis_zone.try_step_empty_zone_switch(st, &self.profile, world, &mut self.boss_radar, self.goback.resolve_target_zone(&self.profile), picked_loot, self.last_map_load_ms, now_ms, out_pkts);
                if acted { if switched { self.last_zone_switch_ms = now_ms; self.pacer.clear_pending(); } self.set_status("EmptyZone", lbl); return; }
                if !lbl.is_empty() { self.set_status("WaitMob", lbl); return; }
            }
            self.set_status("WaitMob", "Đợi quái hồi sinh");
            if self.profile.anti_afk_mode != "off" && now_ms - self.last_anti_afk_ms >= 45_000 {
                self.last_anti_afk_ms = now_ms;
                let nx = (st.cx + if st.cx > 100 { -18 } else { 18 }).max(24);
                step_move_bounded(st, &mut self.last_move_ms, nx, st.cy, 48, true, now_ms, out_pkts);
            }
            return;
        }
        self.wait_mob_since_ms = 0;

        let skill = pick_attack_skill(st, &self.profile, world, &self.pacer, now_ms);
        let (rx, ry) = skill
            .as_ref()
            .or(ref_skill)
            .map(effective_skill_range)
            .unwrap_or((48, 48));

        let tdlt_blink = tdlt_active && self.profile.tele_to_mob_tdlt;
        let tdlt_stand_still = self.profile.train_mode == "tdlt" && tdlt_active && !self.profile.tele_to_mob_tdlt;
        // TĐLT Blink chuẩn Mod PC (< 51px): luôn áp sát <= 50px quanh quái để chống hụt do quái đi bộ lệch tâm
        let (pick_rx, pick_ry) = if tdlt_blink {
            ((rx - 52).clamp(36, 50), (ry - 24).clamp(36, 50))
        } else {
            (rx, ry)
        };

        let mob_refs: Vec<&_> = mobs_snap.iter().collect();
        let Some((primary, attack_pool, ks_active)) = select_combat_target(
            st, &mob_refs, pick_rx, pick_ry, tdlt_blink, self.profile.ks_skip_hp_pct, now_ms,
        ) else { return };

        let same_mob = self.last_target_mob_id == Some(primary.mob_id);
        if !same_mob || (st.last_hit_confirm_ms >= self.last_attack_ms && self.last_attack_ms > 0) {
            self.same_mob_miss_count = 0;
        }
        let dist_center_x = (st.cx - primary.x).abs();
        let dist_center_y = (st.cy - primary.y).abs();
        let force_snap_center = tdlt_blink && same_mob && self.same_mob_miss_count >= 1 && (dist_center_x > 24 || dist_center_y > 24);
        if same_mob && self.same_mob_miss_count >= 4 {
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            self.same_mob_miss_count = 0;
        }

        if !tdlt_stand_still {
            if force_snap_center || dist_center_x > pick_rx || dist_center_y > pick_ry {
                let is_fly = is_fly_mob(primary, world);
                // TĐLT Blink: nhảy THẲNG vào tâm (primary.x, primary.y) giống GameScr.cs để 0% miss vì quái đi bộ lệch tâm
                let stand_x = if tdlt_blink || is_fly {
                    primary.x
                } else {
                    compute_cluster_stand_x(primary, &mob_refs, rx)
                };
                let moved = if tdlt_blink {
                    step_tdlt_blink(st, &mut self.last_move_ms, stand_x, primary.y, !is_fly, now_ms, out_pkts)
                } else {
                    step_move_bounded(st, &mut self.last_move_ms, stand_x, primary.y, 108, !is_fly, now_ms, out_pkts)
                };
                // Nếu chưa blink được (cooldown 90ms) hoặc vẫn ngoài tầm thật -> đợi tick kế, cấm xả đòn hụt!
                if !moved || (st.cx - primary.x).abs() > rx || (st.cy - primary.y).abs() > ry {
                    self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
                    self.set_status("MoveMob", if tdlt_blink { "Blink tàn sát" } else { "Lướt tới cụm quái" });
                    return;
                }
            }
        }

        let Some(skill) = skill else {
            if now_ms - self.last_attack_ms >= 1800 {
                self.set_status("Cooldown", "Hồi chiêu");
            }
            return;
        };

        let is_auto = self.profile.attack_pace_mode.eq_ignore_ascii_case("auto");
        let min_gap = if is_auto || self.profile.attack_pace_mode.eq_ignore_ascii_case("turbo") { 180 } else { 240 };
        if now_ms - self.last_attack_ms < min_gap {
            return;
        }

        let eff_cd = self.pacer.compute_cooldown_ms(skill.template_id, skill.cooldown_ms, &self.profile.attack_pace_mode);
        let solo_zone = st.count_other_players() == 0;
        let in_warmup = now_ms - st.map_entered_ms < 2000;
        let prev_confirmed = self.pacer.confirmed_hits;
        let prev_missed = self.pacer.missed_hits;
        self.pacer.on_attack_sent(now_ms, st.last_hit_confirm_ms, eff_cd, is_auto, solo_zone, in_warmup);
        if same_mob && self.last_attack_ms > 0 {
            if self.pacer.confirmed_hits > prev_confirmed {
                self.same_mob_miss_count = 0;
            } else if self.pacer.missed_hits > prev_missed {
                self.same_mob_miss_count = self.same_mob_miss_count.saturating_add(1);
            }
        } else {
            self.same_mob_miss_count = 0;
        }
        fire_fast_attack(st, &skill, primary, &attack_pool, tdlt_stand_still, now_ms, out_pkts);
        self.last_target_mob_id = Some(primary.mob_id);
        self.last_attack_ms = now_ms;
        let tag = if tdlt_blink { "TĐLT Tàn sát" } else if tdlt_active { "TĐLT Đứng im" } else { "Up Chay" };
        let ks_tag = if ks_active { format!(" · KS<{}%", self.profile.ks_skip_hp_pct) } else { String::new() };
        self.set_status("TrainCombat", format!("{}{} · {} ({}ms)", tag, ks_tag, skill.name, eff_cd));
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
