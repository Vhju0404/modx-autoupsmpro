use std::collections::VecDeque;

use crate::bot::combat::SLOW_EXTRA_CD_IDS;
use crate::bot::stats_combat::ShotOutcome;
use crate::state::MobState;

pub const INITIAL_EXTRA_MARGIN_MS: i64 = 24;
pub const MIN_EXTRA_MARGIN_MS: i64 = 6;
pub const MAX_EXTRA_MARGIN_MS: i64 = 260;
pub const INITIAL_SERVER_FLOOR_MS: i64 = 415;
pub const HARD_MIN_AUTO_CD_MS: i64 = 385;
pub const MAX_SERVER_FLOOR_MS: i64 = 560;
pub const MULTI_SKILL_COMBO_OVERLAP_MS: i64 = 210;
pub const HIT_CONFIRM_WINDOW_MS: i64 = 1_100;
pub const WALL_LOCK_DURATION_MS: i64 = 60_000;
const MAX_PENDING_SHOTS: usize = 16;
const MISS_WINDOW_MASK: u16 = 0x03FF; // 10-shot rolling window
const MISS_WINDOW_LEN: u8 = 10;

/// Returns `true` when every mob targeted by the previous attack packet is already dead (`is_die || hp <= 0 || status == 0`).
/// Separates corpse/overkill shots (where server sends no reply) from genuine cooldown-swallow misses.
pub fn are_all_targets_dead(mobs: &[MobState], last_attack_mob_ids: &[u8]) -> bool {
    !last_attack_mob_ids.is_empty()
        && last_attack_mob_ids.iter().all(|&mid| {
            mobs.iter()
                .find(|m| m.mob_id == mid)
                .map(|m| m.is_die || m.hp <= 0 || m.status == 0)
                .unwrap_or(true)
        })
}

#[derive(Clone, Debug)]
struct PendingShot {
    sent_ms: i64,
    base_cd_ms: i64,
    eff_cd_ms: i64,
    used_floor: bool,
    mob_ids: Vec<u8>,
}

/// Adaptive AIMD Server-ACK Auto-Pacer (1-to-1 SSOT with Mod PC v2.0.5 & Up Zin v3.2.5):
/// - Dynamic server floor (`415ms` initial, `385..560ms`) prevents fast skills (`Liên Hoàn 330ms`, `Đấm 300ms`)
///   from firing below TeaMobi's real server cooldown and getting silently swallowed.
/// - 60s wall memory (`wall_floor_ms` / `wall_margin_ms`) remembers rejected thresholds to stop oscillation.
/// - 16-slot FIFO pending queue (`1100ms` window) handles high-RTT proxies (`250-750ms`) without false misses.
#[derive(Clone, Debug)]
pub struct AutoPacer {
    pub extra_margin_ms: i64,
    pub dynamic_floor_ms: i64,
    wall_floor_ms: i64,
    wall_floor_until_ms: i64,
    wall_margin_ms: i64,
    wall_margin_until_ms: i64,
    pending: VecDeque<PendingShot>,
    last_seen_confirm_count: u64,
    last_sent_ms: i64,
    pub confirmed_hits: u64,
    pub missed_hits: u64,
    pub corpse_shots: u64,
    clean_streak: u32,
    miss_streak: u32,
    recent_miss_mask: u16,
    recent_samples: u8,
    acc_ring: u64,
    acc_ring_len: u8,
    backoff_events: u32,
    pub last_effective_cd_ms: i64,
    pub last_base_cd_ms: i64,
}

impl Default for AutoPacer {
    fn default() -> Self {
        Self {
            extra_margin_ms: INITIAL_EXTRA_MARGIN_MS,
            dynamic_floor_ms: INITIAL_SERVER_FLOOR_MS,
            wall_floor_ms: 0,
            wall_floor_until_ms: 0,
            wall_margin_ms: 0,
            wall_margin_until_ms: 0,
            pending: VecDeque::with_capacity(MAX_PENDING_SHOTS),
            last_seen_confirm_count: 0,
            last_sent_ms: 0,
            confirmed_hits: 0,
            missed_hits: 0,
            corpse_shots: 0,
            clean_streak: 0,
            miss_streak: 0,
            recent_miss_mask: 0,
            recent_samples: 0,
            acc_ring: 0,
            acc_ring_len: 0,
            backoff_events: 0,
            last_effective_cd_ms: 0,
            last_base_cd_ms: 0,
        }
    }
}

impl AutoPacer {
    pub fn reset_stats(&mut self) {
        self.pending.clear();
        self.last_sent_ms = 0;
        self.confirmed_hits = 0;
        self.missed_hits = 0;
        self.corpse_shots = 0;
        self.clean_streak = 0;
        self.miss_streak = 0;
        self.recent_miss_mask = 0;
        self.recent_samples = 0;
        self.acc_ring = 0;
        self.acc_ring_len = 0;
    }

    pub fn clear_pending(&mut self) {
        self.pending.clear();
        self.last_sent_ms = 0;
    }

    /// Xóa pending khi chuyển pha (Move/Wait/Combo) nhưng vẫn ghi nhận nếu đòn cuối ĐÃ được server xác nhận!
    pub fn clear_pending_preserve_confirmed(&mut self, last_confirm_ms: i64) -> Option<ShotOutcome> {
        let mut last_hit = None;
        while let Some(prev) = self.pending.pop_front() {
            if last_confirm_ms >= prev.sent_ms {
                self.apply_hit(&prev, last_confirm_ms, true);
                last_hit = Some(ShotOutcome::Confirmed);
            }
        }
        last_hit
    }

    pub fn reset_miss_streak(&mut self) {
        self.miss_streak = 0;
    }

    /// Called when the zero-hit anti-hop circuit breaker fires (3 consecutive mobs yielded 0 hits).
    /// Bumps the floor/margin cleanly so the next burst doesn't immediately re-hit the same swallow wall.
    pub fn on_zero_hit_breaker(&mut self, now_ms: i64) {
        self.pending.clear();
        self.last_sent_ms = 0;
        self.clean_streak = 0;
        self.miss_streak = 0;
        let bumped_floor = (self.dynamic_floor_ms + 20).min(MAX_SERVER_FLOOR_MS);
        self.dynamic_floor_ms = bumped_floor;
        self.wall_floor_ms = bumped_floor;
        self.wall_floor_until_ms = now_ms + WALL_LOCK_DURATION_MS;
        let bumped_mg = (self.extra_margin_ms + 12).min(MAX_EXTRA_MARGIN_MS);
        self.extra_margin_ms = bumped_mg;
        self.wall_margin_ms = bumped_mg;
        self.wall_margin_until_ms = now_ms + WALL_LOCK_DURATION_MS;
    }

    pub fn on_zone_change(&mut self) {
        self.pending.clear();
        self.last_sent_ms = 0;
        self.clean_streak = 0;
        self.miss_streak = 0;
        self.recent_miss_mask = 0;
        self.recent_samples = 0;
        self.backoff_events = 0;
        if self.extra_margin_ms > 72 {
            self.extra_margin_ms = 56;
        }
        if self.dynamic_floor_ms > 450 {
            self.dynamic_floor_ms = 425;
        }
    }

    pub fn compute_cooldown_ms(&self, tpl_id: i8, base_cd_ms: i32, pace_mode: &str) -> i64 {
        let cd = base_cd_ms.max(0) as i64;
        if SLOW_EXTRA_CD_IDS.contains(&tpl_id) {
            return cd + 500;
        }
        if pace_mode.eq_ignore_ascii_case("auto") {
            (cd + self.extra_margin_ms)
                .max(self.dynamic_floor_ms)
                .max(HARD_MIN_AUTO_CD_MS)
        } else if pace_mode.eq_ignore_ascii_case("turbo") {
            (cd * 11 / 10).max(INITIAL_SERVER_FLOOR_MS)
        } else {
            (cd * 6 / 5).max(INITIAL_SERVER_FLOOR_MS)
        }
    }

    fn apply_hit(&mut self, prev: &PendingShot, now_ms: i64, auto_mode: bool) {
        self.confirmed_hits += 1;
        self.clean_streak += 1;
        self.miss_streak = 0;
        self.recent_miss_mask = (self.recent_miss_mask << 1) & MISS_WINDOW_MASK;
        self.recent_samples = self.recent_samples.saturating_add(1).min(MISS_WINDOW_LEN);
        self.acc_ring = (self.acc_ring << 1) | 1;
        self.acc_ring_len = self.acc_ring_len.saturating_add(1).min(64);
        if !auto_mode {
            return;
        }
        if prev.used_floor {
            let min_floor = if self.wall_floor_ms > HARD_MIN_AUTO_CD_MS && now_ms < self.wall_floor_until_ms {
                self.wall_floor_ms
            } else {
                HARD_MIN_AUTO_CD_MS
            };
            if self.clean_streak >= 20 && self.dynamic_floor_ms > min_floor {
                self.clean_streak = 0;
                self.dynamic_floor_ms = (self.dynamic_floor_ms - 4).max(min_floor);
            }
            return;
        }
        let min_margin = if self.wall_margin_ms > MIN_EXTRA_MARGIN_MS && now_ms < self.wall_margin_until_ms {
            self.wall_margin_ms
        } else {
            MIN_EXTRA_MARGIN_MS
        };
        let (needed, step) = if self.extra_margin_ms > 44 {
            (10, 4)
        } else if self.extra_margin_ms <= 18 {
            (16, 2)
        } else {
            match self.backoff_events {
                0 => (8, 4),
                1 => (12, 3),
                _ => (16, 2),
            }
        };
        if self.clean_streak >= needed && self.extra_margin_ms > min_margin {
            self.clean_streak = 0;
            self.extra_margin_ms = (self.extra_margin_ms - step).max(min_margin);
            if self.backoff_events > 0 {
                self.backoff_events -= 1;
            }
        }
    }

    fn apply_miss(&mut self, prev: &PendingShot, now_ms: i64, auto_mode: bool, in_warmup: bool) {
        self.missed_hits += 1;
        self.clean_streak = 0;
        self.miss_streak = self.miss_streak.saturating_add(1);
        self.recent_miss_mask = ((self.recent_miss_mask << 1) | 1) & MISS_WINDOW_MASK;
        self.recent_samples = self.recent_samples.saturating_add(1).min(MISS_WINDOW_LEN);
        self.acc_ring <<= 1;
        self.acc_ring_len = self.acc_ring_len.saturating_add(1).min(64);
        let window_misses = (self.recent_miss_mask & MISS_WINDOW_MASK).count_ones();
        let should_backoff = !in_warmup
            && (self.miss_streak >= 2 || (self.recent_samples >= 3 && window_misses >= 2));
        if !auto_mode || !should_backoff {
            return;
        }
        self.backoff_events = self.backoff_events.saturating_add(1).min(3);
        self.miss_streak = 0;
        if prev.used_floor || (prev.eff_cd_ms > 0 && prev.eff_cd_ms <= self.dynamic_floor_ms + 4) {
            let rej_floor = if prev.eff_cd_ms > 0 { prev.eff_cd_ms } else { self.dynamic_floor_ms };
            self.wall_floor_ms = (rej_floor + 10).min(MAX_SERVER_FLOOR_MS);
            self.wall_floor_until_ms = now_ms + WALL_LOCK_DURATION_MS;
            self.dynamic_floor_ms = (self.dynamic_floor_ms + 10)
                .max(self.wall_floor_ms)
                .min(MAX_SERVER_FLOOR_MS);
        } else {
            let rej_margin = if prev.base_cd_ms > 0 && prev.eff_cd_ms >= prev.base_cd_ms {
                prev.eff_cd_ms - prev.base_cd_ms
            } else {
                self.extra_margin_ms
            };
            let step = if self.extra_margin_ms > 44 { 6 } else { 8 };
            self.wall_margin_ms = (rej_margin + 8).min(MAX_EXTRA_MARGIN_MS);
            self.wall_margin_until_ms = now_ms + WALL_LOCK_DURATION_MS;
            self.extra_margin_ms = (self.extra_margin_ms + step)
                .max(self.wall_margin_ms)
                .min(MAX_EXTRA_MARGIN_MS);
        }
    }

    /// Reconcile real server ACK counter (`st.hit_confirm_count`) against the 16-slot FIFO pending queue.
    #[allow(clippy::too_many_arguments)]
    pub fn sync_confirmations(
        &mut self,
        now_ms: i64,
        confirm_count: u64,
        last_confirm_ms: i64,
        mobs: &[MobState],
        auto_mode: bool,
        in_warmup: bool,
    ) -> Vec<ShotOutcome> {
        let mut outcomes = Vec::new();
        if confirm_count < self.last_seen_confirm_count {
            self.last_seen_confirm_count = confirm_count;
        }
        let mut new_acks = confirm_count.saturating_sub(self.last_seen_confirm_count);
        self.last_seen_confirm_count = confirm_count;

        while new_acks > 0 {
            let Some(front) = self.pending.front() else {
                break;
            };
            if last_confirm_ms > 0 && front.sent_ms > last_confirm_ms {
                break;
            }
            let shot = self.pending.pop_front().unwrap();
            self.apply_hit(&shot, now_ms, auto_mode);
            outcomes.push(ShotOutcome::Confirmed);
            new_acks -= 1;
        }

        while let Some(front) = self.pending.front() {
            if now_ms - front.sent_ms < HIT_CONFIRM_WINDOW_MS {
                break;
            }
            let expired = self.pending.pop_front().unwrap();
            if !expired.mob_ids.is_empty() && are_all_targets_dead(mobs, &expired.mob_ids) {
                self.corpse_shots += 1;
                self.miss_streak = 0;
                outcomes.push(ShotOutcome::Corpse);
            } else {
                self.apply_miss(&expired, now_ms, auto_mode, in_warmup);
                outcomes.push(ShotOutcome::Unack);
            }
        }
        outcomes
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_attack_queued(
        &mut self,
        now_ms: i64,
        base_cd_ms: i32,
        effective_cd_ms: i64,
        mob_ids: Vec<u8>,
        mobs: &[MobState],
        auto_mode: bool,
        in_warmup: bool,
    ) -> Option<ShotOutcome> {
        let mut overflow = None;
        if self.pending.len() >= MAX_PENDING_SHOTS {
            if let Some(old) = self.pending.pop_front() {
                if !old.mob_ids.is_empty() && are_all_targets_dead(mobs, &old.mob_ids) {
                    self.corpse_shots += 1;
                    overflow = Some(ShotOutcome::Corpse);
                } else {
                    self.apply_miss(&old, now_ms, auto_mode, in_warmup);
                    overflow = Some(ShotOutcome::Unack);
                }
            }
        }
        let base_cd = base_cd_ms.max(0) as i64;
        self.last_base_cd_ms = base_cd;
        self.last_effective_cd_ms = effective_cd_ms;
        let prev_gap_ms = if self.last_sent_ms > 0 { now_ms - self.last_sent_ms } else { 0 };
        self.last_sent_ms = now_ms;
        let switch_floor_bound = prev_gap_ms >= MULTI_SKILL_COMBO_OVERLAP_MS
            && prev_gap_ms <= self.dynamic_floor_ms + 16;
        let used_floor = switch_floor_bound
            || if base_cd > 0 {
                (base_cd + self.extra_margin_ms) < self.dynamic_floor_ms
                    || effective_cd_ms <= HARD_MIN_AUTO_CD_MS
            } else {
                effective_cd_ms > 0 && effective_cd_ms <= self.dynamic_floor_ms + 4
            };
        self.pending.push_back(PendingShot {
            sent_ms: now_ms,
            base_cd_ms: base_cd,
            eff_cd_ms: if switch_floor_bound { prev_gap_ms } else { effective_cd_ms },
            used_floor,
            mob_ids,
        });
        overflow
    }

    /// Legacy single-step API preserved for deterministic tests.
    #[allow(clippy::too_many_arguments)]
    pub fn on_attack_sent(
        &mut self,
        now_ms: i64,
        last_confirm_ms: i64,
        effective_cd_ms: i64,
        auto_mode: bool,
        _solo_zone: bool,
        in_warmup: bool,
        prev_targets_dead: bool,
    ) -> Option<ShotOutcome> {
        self.last_effective_cd_ms = effective_cd_ms;
        let mut outcome = None;
        if let Some(prev) = self.pending.pop_front() {
            if now_ms - prev.sent_ms >= MULTI_SKILL_COMBO_OVERLAP_MS {
                if last_confirm_ms >= prev.sent_ms {
                    self.apply_hit(&prev, now_ms, auto_mode);
                    outcome = Some(ShotOutcome::Confirmed);
                } else if prev_targets_dead {
                    self.corpse_shots += 1;
                    self.miss_streak = 0;
                    outcome = Some(ShotOutcome::Corpse);
                } else {
                    self.apply_miss(&prev, now_ms, auto_mode, in_warmup);
                    outcome = Some(ShotOutcome::Unack);
                }
            }
        }
        let used_floor = effective_cd_ms > 0 && effective_cd_ms <= self.dynamic_floor_ms + 4;
        self.last_sent_ms = now_ms;
        self.pending.push_back(PendingShot {
            sent_ms: now_ms,
            base_cd_ms: 0,
            eff_cd_ms: effective_cd_ms,
            used_floor,
            mob_ids: Vec::new(),
        });
        outcome
    }

    pub fn accuracy_pct(&self) -> f64 {
        if self.acc_ring_len == 0 {
            100.0
        } else {
            let mask = if self.acc_ring_len >= 64 {
                u64::MAX
            } else {
                (1u64 << self.acc_ring_len) - 1
            };
            let ok = (self.acc_ring & mask).count_ones() as f64;
            ((ok * 100.0 / self.acc_ring_len as f64) * 10.0).round() / 10.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_mob(id: u8, hp: i64, dead: bool) -> MobState {
        MobState {
            mob_id: id,
            template_id: 1,
            hp,
            max_hp: 1000,
            x: 200,
            y: 336,
            x_first: 200,
            y_first: 336,
            status: if dead { 0 } else { 5 },
            level_boss: 0,
            is_boss: false,
            is_die: dead,
        }
    }

    #[test]
    fn pacer_enforces_415ms_server_floor_and_adapts_without_swallow() {
        let mut p = AutoPacer::default();
        assert_eq!(p.compute_cooldown_ms(17, 330, "auto"), INITIAL_SERVER_FLOOR_MS);
        assert_eq!(p.compute_cooldown_ms(0, 300, "auto"), INITIAL_SERVER_FLOOR_MS);
        assert_eq!(p.compute_cooldown_ms(0, 300, "turbo"), INITIAL_SERVER_FLOOR_MS);
        assert_eq!(p.compute_cooldown_ms(0, 300, "safe_pc"), INITIAL_SERVER_FLOOR_MS);
        assert_eq!(p.compute_cooldown_ms(7, 5000, "auto"), 5500);
        assert_eq!(p.compute_cooldown_ms(1, 600, "auto"), 600 + INITIAL_EXTRA_MARGIN_MS);

        // High-RTT 650ms proxy: FIFO queue preserves 100% accuracy and never falsely inflates floor
        let mobs = vec![mk_mob(0, 10_000, false)];
        let mut replies: VecDeque<i64> = VecDeque::new();
        let mut confirm_count = 0u64;
        let mut last_confirm_ms = 0i64;
        let mut next_shot = 5_000i64;
        for now in (5_000..=25_000).step_by(20) {
            while let Some(&arr) = replies.front() {
                if arr <= now {
                    replies.pop_front();
                    confirm_count += 1;
                    last_confirm_ms = now;
                } else {
                    break;
                }
            }
            p.sync_confirmations(now, confirm_count, last_confirm_ms, &mobs, true, false);
            if now >= next_shot {
                let eff = p.compute_cooldown_ms(4, 500, "auto");
                p.record_attack_queued(now, 500, eff, vec![0], &mobs, true, false);
                replies.push_back(now + 650);
                next_shot = now + eff;
            }
        }
        assert_eq!(p.missed_hits, 0);
        assert_eq!(p.accuracy_pct(), 100.0);
    }

    #[test]
    fn zero_hit_breaker_raises_floor_and_locks_wall_for_60s() {
        let mut p = AutoPacer::default();
        let f0 = p.dynamic_floor_ms;
        p.on_zero_hit_breaker(10_000);
        assert_eq!(p.dynamic_floor_ms, f0 + 20);
        assert!(p.compute_cooldown_ms(17, 330, "auto") >= f0 + 20);
    }
}
