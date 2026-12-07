use std::collections::HashMap;

use crate::state::SessionState;

#[derive(Default)]
pub struct BossRadar {
    blocked_until: HashMap<(u16, i8), i64>,
    death_memory: HashMap<(u16, i8), (u8, i64)>,
}

impl BossRadar {
    pub fn record_boss_zone(&mut self, map_id: u16, zone_id: i8, now_ms: i64, ttl_ms: i64) {
        if zone_id < 0 {
            return;
        }
        self.blocked_until.insert((map_id, zone_id), now_ms + ttl_ms.max(30_000));
    }

    pub fn record_death(&mut self, map_id: u16, zone_id: i8, now_ms: i64) -> bool {
        if zone_id < 0 {
            return false;
        }
        let key = (map_id, zone_id);
        let entry = self.death_memory.entry(key).or_insert((0, now_ms));
        if now_ms - entry.1 > 300_000 {
            *entry = (1, now_ms);
            return false;
        }
        entry.0 = entry.0.saturating_add(1);
        if entry.0 >= 2 {
            self.record_boss_zone(map_id, zone_id, now_ms, 600_000);
            return true;
        }
        false
    }

    pub fn is_blacklisted(&mut self, map_id: u16, zone_id: i8, now_ms: i64) -> bool {
        if let Some(&exp) = self.blocked_until.get(&(map_id, zone_id)) {
            if now_ms >= exp {
                self.blocked_until.remove(&(map_id, zone_id));
                return false;
            }
            return true;
        }
        false
    }

    pub fn detect_hostile(&self, st: &SessionState) -> Option<String> {
        for c in &st.others {
            if c.char_id == st.char_id || c.is_die || c.hp <= 0 {
                continue;
            }
            if c.name.starts_with('$') || c.name.starts_with('#') || c.char_id == -st.char_id {
                continue;
            }
            if c.type_pk == 5 || c.type_pk == 3 {
                let lbl = if c.name.trim().is_empty() {
                    if c.type_pk == 5 { "Boss" } else { "PK" }.to_string()
                } else {
                    c.name.clone()
                };
                return Some(lbl);
            }
        }
        None
    }

    pub fn pick_safe_zone(&mut self, st: &SessionState, max_players: usize, avoid: &[i8], now_ms: i64) -> Option<i8> {
        let mut best: Option<(i8, i8)> = None;
        for z in &st.zones {
            if z.zone_id == st.zone_id || z.zone_id < 0 {
                continue;
            }
            if self.is_blacklisted(st.map_id, z.zone_id, now_ms) || avoid.contains(&z.zone_id) {
                continue;
            }
            if z.num_players >= z.max_players {
                continue;
            }
            if max_players > 0 && (z.num_players as usize) >= max_players {
                continue;
            }
            if best.map(|(_, c)| z.num_players < c).unwrap_or(true) {
                best = Some((z.zone_id, z.num_players));
            }
        }
        best.map(|(z, _)| z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radar_blacklists_after_two_deaths() {
        let mut r = BossRadar::default();
        assert!(!r.record_death(29, 3, 10_000));
        assert!(r.record_death(29, 3, 50_000));
        assert!(r.is_blacklisted(29, 3, 100_000));
        assert!(!r.is_blacklisted(29, 3, 700_000));
    }
}
