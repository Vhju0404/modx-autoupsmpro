use serde::Serialize;

use crate::bot::stats_combat::{CombatAnalytics, MobTypeStatWire};

#[derive(Clone, Debug, Default, Serialize)]
pub struct TrainStatsWire {
    pub start_time_ms: i64,
    pub elapsed_sec: i64,
    pub start_power: i64,
    pub gained_power: i64,
    pub power_per_min: f64,
    pub power_per_hour: f64,
    pub start_potential: i64,
    pub gained_potential: i64,
    pub potential_per_hour: f64,
    pub start_gold: i64,
    pub gained_gold: i64,
    pub gold_per_hour: f64,
    pub start_gold_bars: i32,
    pub gained_gold_bars: i32,
    pub total_hits: i64,
    pub hits_per_min: f64,
    pub mobs_killed: i64,
    pub mobs_per_min: f64,
    pub mobs_per_hour: f64,
    pub hit_accuracy_pct: f64,
    pub effective_cd_ms: i64,
    pub pace_mode: String,
    pub deaths: i32,
    pub relogs: i32,
    pub loot_skh: i32,
    pub loot_star: i32,
    pub loot_gems: i32,
    pub items_picked: i64,
    pub eta_power_sec: i64,
    pub eta_gold_sec: i64,
    // Detailed server-authoritative combat breakdown (Tab Thông Tin Úp)
    pub shots_sent: i64,
    pub shots_per_min: f64,
    pub mob_touches: i64,
    pub touches_per_min: f64,
    pub mob_lasthits: i64,
    pub lasthits_per_min: f64,
    pub pet_touches: i64,
    pub pet_touches_per_min: f64,
    pub pet_lasthits: i64,
    pub pet_lasthits_per_min: f64,
    pub hits_per_mob: f64,
    pub shots_per_mob: f64,
    pub one_shot_kills: i64,
    pub one_shot_pct: f64,
    pub hit_not_dead_pct: f64,
    pub miss_pct: f64,
    pub corpse_shot_pct: f64,
    pub unack_pct: f64,
    pub recent_5m_mobs_per_min: f64,
    pub recent_5m_shots_per_min: f64,
    pub recent_5m_ack_pct: f64,
    pub mob_breakdown: Vec<MobTypeStatWire>,
}

#[derive(Clone, Debug, Default)]
pub struct TrainStatsTracker {
    pub initialized: bool,
    pub start_mono_ms: i64,
    pub start_unix_ms: i64,
    pub start_power: i64,
    pub start_potential: i64,
    pub start_gold: i64,
    pub start_gold_bars: i32,
    pub last_power: i64,
    pub last_potential: i64,
    pub last_gold: i64,
    pub last_gold_bars: i32,
    pub total_hits: i64,
    pub mobs_killed: i64,
    pub hit_accuracy_pct: f64,
    pub effective_cd_ms: i64,
    pub deaths: i32,
    pub loot_skh: i32,
    pub loot_star: i32,
    pub loot_gems: i32,
}

fn r1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

impl TrainStatsTracker {
    pub fn ensure_baseline(&mut self, now_ms: i64, power: i64, potential: i64, gold: i64, gold_bars: i32) {
        if !self.initialized && power > 0 {
            self.reset(now_ms, power, potential, gold, gold_bars);
            return;
        }
        self.last_power = power;
        self.last_potential = potential;
        self.last_gold = gold;
        self.last_gold_bars = gold_bars;
    }

    pub fn reset(&mut self, now_ms: i64, power: i64, potential: i64, gold: i64, gold_bars: i32) {
        let unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        self.initialized = true;
        self.start_mono_ms = now_ms;
        self.start_unix_ms = unix_ms;
        self.start_power = power;
        self.start_potential = potential;
        self.start_gold = gold;
        self.start_gold_bars = gold_bars;
        self.last_power = power;
        self.last_potential = potential;
        self.last_gold = gold;
        self.last_gold_bars = gold_bars;
        self.total_hits = 0;
        self.mobs_killed = 0;
        self.hit_accuracy_pct = 100.0;
        self.effective_cd_ms = 0;
        self.deaths = 0;
        self.loot_skh = 0;
        self.loot_star = 0;
        self.loot_gems = 0;
    }

    pub fn snapshot(&self, now_ms: i64, target_power: i64, target_gold: i64) -> TrainStatsWire {
        self.snapshot_detailed(now_ms, target_power, target_gold, None, "auto")
    }

    pub fn snapshot_detailed(
        &self,
        now_ms: i64,
        target_power: i64,
        target_gold: i64,
        analytics: Option<&CombatAnalytics>,
        pace_mode: &str,
    ) -> TrainStatsWire {
        if !self.initialized || self.start_mono_ms <= 0 {
            return TrainStatsWire::default();
        }
        let elapsed_ms = (now_ms - self.start_mono_ms).max(1000);
        let elapsed_sec = elapsed_ms / 1000;
        let mins = elapsed_ms as f64 / 60_000.0;
        let hours = elapsed_ms as f64 / 3_600_000.0;

        let gained_power = (self.last_power - self.start_power).max(0);
        let gained_potential = (self.last_potential - self.start_potential).max(0);
        let gained_gold_xu = (self.last_gold - self.start_gold).max(0);
        let gained_bars = (self.last_gold_bars - self.start_gold_bars).max(0);
        let eff_gold = gained_gold_xu + (gained_bars as i64) * 500_000_000;

        let power_per_min = r1(gained_power as f64 / mins);
        let power_per_hour = r1(gained_power as f64 / hours);
        let potential_per_hour = r1(gained_potential as f64 / hours);
        let gold_per_hour = r1(eff_gold as f64 / hours);
        let hits_per_min = r1(self.total_hits as f64 / mins);
        let mobs_per_min = r1(self.mobs_killed as f64 / mins);
        let mobs_per_hour = r1(self.mobs_killed as f64 / hours);

        let eta_power_sec = if target_power > self.last_power && power_per_hour > 1.0 {
            (((target_power - self.last_power) as f64 / power_per_hour) * 3600.0) as i64
        } else {
            0
        };
        let eta_gold_sec = if target_gold > self.last_gold && gold_per_hour > 1.0 {
            (((target_gold - self.last_gold) as f64 / gold_per_hour) * 3600.0) as i64
        } else {
            0
        };

        let mut wire = TrainStatsWire {
            start_time_ms: self.start_unix_ms,
            elapsed_sec,
            start_power: self.start_power,
            gained_power,
            power_per_min,
            power_per_hour,
            start_potential: self.start_potential,
            gained_potential,
            potential_per_hour,
            start_gold: self.start_gold,
            gained_gold: eff_gold,
            gold_per_hour,
            start_gold_bars: self.start_gold_bars,
            gained_gold_bars: gained_bars,
            total_hits: self.total_hits,
            hits_per_min,
            mobs_killed: self.mobs_killed,
            mobs_per_min,
            mobs_per_hour,
            hit_accuracy_pct: self.hit_accuracy_pct,
            effective_cd_ms: self.effective_cd_ms,
            pace_mode: pace_mode.to_string(),
            deaths: self.deaths,
            relogs: 0,
            loot_skh: self.loot_skh,
            loot_star: self.loot_star,
            loot_gems: self.loot_gems,
            items_picked: 0,
            eta_power_sec,
            eta_gold_sec,
            ..Default::default()
        };

        if let Some(a) = analytics {
            let shots = a.shots_sent as i64;
            let shots_f = (a.shots_sent.max(1)) as f64;
            let last_f = (a.mob_lasthits.max(1)) as f64;
            let landed_hits = a.hit_not_dead.saturating_add(a.killing_hits) as f64;

            wire.items_picked = a.items_picked as i64;
            wire.shots_sent = shots;
            wire.shots_per_min = r1(shots as f64 / mins);
            wire.mob_touches = a.mob_touches as i64;
            wire.touches_per_min = r1(a.mob_touches as f64 / mins);
            wire.mob_lasthits = a.mob_lasthits as i64;
            wire.lasthits_per_min = r1(a.mob_lasthits as f64 / mins);
            wire.pet_touches = a.pet_touches as i64;
            wire.pet_touches_per_min = r1(a.pet_touches as f64 / mins);
            wire.pet_lasthits = a.pet_lasthits as i64;
            wire.pet_lasthits_per_min = r1(a.pet_lasthits as f64 / mins);
            wire.hits_per_mob = if a.mob_lasthits > 0 { r1(landed_hits / last_f) } else { 0.0 };
            wire.shots_per_mob = if a.mob_lasthits > 0 { r1(shots as f64 / last_f) } else { 0.0 };
            wire.one_shot_kills = a.one_shot_kills as i64;
            wire.one_shot_pct = if a.mob_lasthits > 0 {
                r1((a.one_shot_kills as f64 * 100.0 / last_f).clamp(0.0, 100.0))
            } else {
                0.0
            };
            if a.shots_sent > 0 {
                wire.hit_not_dead_pct = r1((a.hit_not_dead as f64 * 100.0 / shots_f).clamp(0.0, 100.0));
                wire.miss_pct = r1((a.miss_hits as f64 * 100.0 / shots_f).clamp(0.0, 100.0));
                wire.corpse_shot_pct = r1((a.corpse_shots as f64 * 100.0 / shots_f).clamp(0.0, 100.0));
                wire.unack_pct = r1((a.unack_shots as f64 * 100.0 / shots_f).clamp(0.0, 100.0));
            }
            let (k5, s5, ack5) = a.recent_5m_rates(now_ms, elapsed_sec);
            wire.recent_5m_mobs_per_min = k5;
            wire.recent_5m_shots_per_min = s5;
            wire.recent_5m_ack_pct = ack5;
            wire.mob_breakdown = a.mob_breakdown();
        }
        wire
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::stats_combat::ShotOutcome;

    #[test]
    fn stats_tracker_computes_power_gold_eta_and_combat_breakdown() {
        let mut t = TrainStatsTracker::default();
        t.reset(1_000, 100_000_000, 10_000_000, 50_000_000, 0);
        t.ensure_baseline(3_601_000, 200_000_000, 60_000_000, 150_000_000, 1);
        t.total_hits = 120;
        t.mobs_killed = 60;
        let mut a = CombatAnalytics::default();
        a.on_shot_sent(3_600_000);
        a.on_mob_die(0, 55, "Khỉ giáp sắt", 350_000, 350_000, true, false, 3_600_100);
        a.on_shot_settled(ShotOutcome::Confirmed, 3_600_500);
        a.on_item_picked();
        let s = t.snapshot_detailed(3_601_000, 400_000_000, 750_000_000, Some(&a), "auto");
        assert_eq!(s.gained_power, 100_000_000);
        assert_eq!(s.gained_gold, 600_000_000);
        assert_eq!(s.eta_power_sec, 7200);
        assert!((s.hits_per_min - 2.0).abs() < 0.05);
        assert_eq!(s.one_shot_kills, 1);
        assert_eq!(s.one_shot_pct, 100.0);
        assert_eq!(s.items_picked, 1);
        assert_eq!(s.mob_breakdown.len(), 1);
    }
}
