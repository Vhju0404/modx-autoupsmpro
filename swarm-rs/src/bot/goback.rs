use crate::bot::profile::TrainProfile;

#[derive(Clone, Debug)]
pub struct GobackState {
    pub runtime_map_id: Option<u16>,
    pub runtime_zone_id: i8,
    pub runtime_x: i16,
    pub runtime_y: i16,
    pub need_home_recover: bool,
    pub need_return_coords: bool,
    pub recover_reason: String,
    pub last_chicken_ms: i64,
}

impl Default for GobackState {
    fn default() -> Self {
        Self {
            runtime_map_id: None,
            runtime_zone_id: -1,
            runtime_x: 0,
            runtime_y: 0,
            need_home_recover: false,
            need_return_coords: false,
            recover_reason: String::new(),
            last_chicken_ms: 0,
        }
    }
}

impl GobackState {
    pub fn home_map_for_gender(gender: i8) -> u16 {
        21 + (gender.clamp(0, 2) as u16)
    }

    pub fn should_recover_home_for_low_mp(
        enabled: bool,
        on_low_mp: bool,
        mp: i64,
        mp_full: i64,
        mp_abs: i64,
        mp_pct: i32,
    ) -> bool {
        if !enabled || !on_low_mp || mp_full <= 0 {
            return false;
        }
        if mp_abs > 0 && mp <= mp_abs {
            return true;
        }
        if mp_pct > 0 && (mp.max(0) * 100 / mp_full) <= (mp_pct as i64) {
            return true;
        }
        false
    }

    pub fn remember_farm_pos(&mut self, map_id: u16, zone_id: i8, x: i16, y: i16) {
        if matches!(map_id, 21 | 22 | 23) {
            return;
        }
        self.runtime_map_id = Some(map_id);
        if zone_id >= 0 {
            self.runtime_zone_id = zone_id;
        }
        if x > 0 && y > 0 {
            self.runtime_x = x;
            self.runtime_y = y;
        }
    }

    pub fn capture_explicit(&mut self, p: &mut TrainProfile, map_id: u16, zone_id: i8, x: i16, y: i16) {
        p.goback_enabled = true;
        p.goback_map_id = map_id as i32;
        p.goback_zone_id = zone_id;
        p.goback_use_coords = true;
        p.goback_x = x;
        p.goback_y = y;
        self.remember_farm_pos(map_id, zone_id, x, y);
    }

    pub fn trigger_home_recover(&mut self, reason: &str) {
        self.need_home_recover = true;
        self.need_return_coords = true;
        self.recover_reason = reason.to_string();
    }

    pub fn resolve_target_map(&self, p: &TrainProfile) -> u16 {
        if p.goback_enabled && p.goback_map_id >= 0 {
            return p.goback_map_id as u16;
        }
        p.farm_map_id
    }

    pub fn resolve_target_zone(&self, p: &TrainProfile) -> i8 {
        if p.goback_enabled && p.goback_zone_id >= 0 {
            return p.goback_zone_id;
        }
        if p.farm_zone_id >= 0 {
            return p.farm_zone_id;
        }
        if p.goback_enabled && p.lock_zone && self.runtime_map_id.is_some() && self.runtime_zone_id >= 0 {
            return self.runtime_zone_id;
        }
        -1
    }

    pub fn return_coords(&self, p: &TrainProfile) -> Option<(i16, i16)> {
        if !p.goback_enabled || !p.goback_use_coords {
            return None;
        }
        if p.goback_x > 0 && p.goback_y > 0 {
            return Some((p.goback_x, p.goback_y));
        }
        if self.runtime_x > 0 && self.runtime_y > 0 {
            return Some((self.runtime_x, self.runtime_y));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goback_low_mp_and_capture() {
        let mut p = TrainProfile::default();
        let mut g = GobackState::default();
        g.capture_explicit(&mut p, 105, 4, 620, 312);
        assert_eq!(g.resolve_target_map(&p), 105);
        assert_eq!(g.resolve_target_zone(&p), 4);
        assert_eq!(g.return_coords(&p), Some((620, 312)));
        assert!(GobackState::should_recover_home_for_low_mp(true, true, 5, 10000, 10, 5));
        assert!(GobackState::should_recover_home_for_low_mp(true, true, 400, 10000, 10, 5));
        assert!(!GobackState::should_recover_home_for_low_mp(true, true, 5000, 10000, 10, 5));
    }
}
