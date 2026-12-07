use serde::Serialize;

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
    pub hit_accuracy_pct: f64,
    pub effective_cd_ms: i64,
    pub deaths: i32,
    pub relogs: i32,
    pub loot_skh: i32,
    pub loot_star: i32,
    pub loot_gems: i32,
    pub eta_power_sec: i64,
    pub eta_gold_sec: i64,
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

        let power_per_min = (gained_power as f64 / mins * 10.0).round() / 10.0;
        let power_per_hour = (gained_power as f64 / hours * 10.0).round() / 10.0;
        let potential_per_hour = (gained_potential as f64 / hours * 10.0).round() / 10.0;
        let gold_per_hour = (eff_gold as f64 / hours * 10.0).round() / 10.0;
        let hits_per_min = (self.total_hits as f64 / mins * 10.0).round() / 10.0;
        let mobs_per_min = (self.mobs_killed as f64 / mins * 10.0).round() / 10.0;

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

        TrainStatsWire {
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
            hit_accuracy_pct: self.hit_accuracy_pct,
            effective_cd_ms: self.effective_cd_ms,
            deaths: self.deaths,
            relogs: 0,
            loot_skh: self.loot_skh,
            loot_star: self.loot_star,
            loot_gems: self.loot_gems,
            eta_power_sec,
            eta_gold_sec,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_tracker_computes_power_gold_and_eta() {
        let mut t = TrainStatsTracker::default();
        t.reset(1_000, 100_000_000, 10_000_000, 50_000_000, 0);
        t.ensure_baseline(3_601_000, 200_000_000, 60_000_000, 150_000_000, 1);
        t.total_hits = 120;
        let s = t.snapshot(3_601_000, 400_000_000, 750_000_000);
        assert_eq!(s.gained_power, 100_000_000);
        assert_eq!(s.gained_gold, 600_000_000);
        assert_eq!(s.eta_power_sec, 7200);
        assert!((s.hits_per_min - 2.0).abs() < 0.05);
    }
}
