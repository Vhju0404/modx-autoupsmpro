use std::collections::HashMap;

use crate::state::SessionState;
use crate::text::fold_vi;

/// Các NPC sự kiện có type_pk == 5 nhưng không gây sát thương (Ăn trộm, Xinbato, Ở dơ, Trọng tài, event NPC HP nhỏ).
pub fn is_benign_type_pk5(name: &str, max_hp: i64) -> bool {
    if max_hp > 0 && max_hp <= 5_000 {
        return true;
    }
    let f = fold_vi(name);
    if f.contains("antrom")
        || f.contains("xinbato")
        || f.contains("trongtai")
        || f.contains("onggianoel")
        || f.contains("lancon")
        || f.contains("thongoc")
        || f.contains("nguoituyet")
    {
        return true;
    }
    matches_exact_or_numbered(&f, "odo") || matches_exact_or_numbered(&f, "bima")
}

fn matches_exact_or_numbered(compact: &str, prefix: &str) -> bool {
    if let Some(rest) = compact.strip_prefix(prefix) {
        rest.is_empty() || rest.as_bytes()[0].is_ascii_digit()
    } else {
        false
    }
}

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
            if (c.type_pk == 5 && !is_benign_type_pk5(&c.name, c.max_hp)) || c.type_pk == 3 {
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
            // Tránh K0 mặc định (hay có người mới ra vào tranh bãi) nếu có khu K1+ bằng hoặc ít người hơn.
            let better = match best {
                None => true,
                Some((bz, bc)) => {
                    z.num_players < bc || (z.num_players == bc && bz == 0 && z.zone_id > 0)
                }
            };
            if better {
                best = Some((z.zone_id, z.num_players));
            }
        }
        best.map(|(z, _)| z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::fsm::BotFsm;
    use crate::bot::profile::TrainProfile;
    use crate::state::{ScreenPhase, ZoneEntry};
    use crate::world::graph::MapGraph;
    use crate::world::shared::SharedWorld;
    use std::path::Path;
    use std::sync::Arc;

    #[test]
    fn radar_blacklists_after_two_deaths() {
        let mut r = BossRadar::default();
        assert!(!r.record_death(29, 3, 10_000));
        assert!(r.record_death(29, 3, 50_000));
        assert!(r.is_blacklisted(29, 3, 100_000));
        assert!(!r.is_blacklisted(29, 3, 700_000));
        assert!(is_benign_type_pk5("Ăn trộm 13", 500_000));
        assert!(is_benign_type_pk5("Xinbato", 500_000));
        assert!(is_benign_type_pk5("Xin ba tô", 500_000));
        assert!(is_benign_type_pk5("Ở dơ 2", 500_000));
        assert!(is_benign_type_pk5("NPC sự kiện", 500));
        assert!(!is_benign_type_pk5("Fide đại ca", 5_000_000));
        let mut st = SessionState::default();
        st.char_id = 1;
        st.others.push(crate::state::OtherCharState {
            char_id: 99, clan_id: -1, name: "Ăn trộm 13".into(), gender: 0, type_pk: 5,
            hp: 5000, max_hp: 5000, x: 200, y: 300, is_die: false,
        });
        st.others.push(crate::state::OtherCharState {
            char_id: 98, clan_id: -1, name: "Xinbato".into(), gender: 0, type_pk: 5,
            hp: 50_000, max_hp: 50_000, x: 210, y: 300, is_die: false,
        });
        assert!(r.detect_hostile(&st).is_none());
        st.others.push(crate::state::OtherCharState {
            char_id: 100, clan_id: -1, name: "Fide đại ca".into(), gender: 0, type_pk: 5,
            hp: 5_000_000, max_hp: 5_000_000, x: 250, y: 300, is_die: false,
        });
        assert_eq!(r.detect_hostile(&st).as_deref(), Some("Fide đại ca"));
    }

    #[test]
    fn pending_zone_switch_completes_when_zone_list_arrives() {
        let world = SharedWorld::load(Path::new("."));
        let graph = Arc::new(MapGraph::nro_default());
        let mut prof = TrainProfile::default();
        prof.farm_map_id = 29;
        prof.farm_zone_id = -1;
        prof.auto_split_zones = true;
        prof.avoid_farm_zones = vec![0];
        prof.train_mode = "chay".into();
        let mut fsm = BotFsm::new(prof);

        let mut st = SessionState::default();
        st.phase = ScreenPhase::InWorld;
        st.char_name = "Tester".into();
        st.hp = 10_000;
        st.hp_max = 10_000;
        st.mp = 10_000;
        st.mp_max = 10_000;
        st.map_id = 29;
        st.zone_id = 0;
        st.map_entered_ms = 1000;
        st.zones_updated_ms = 0; // chưa có danh sách khu

        // 1. Go ra lệnh tách khu tránh K0 -> chưa có cache khu nên gửi cmd=29 (open_ui_zone) & đặt cờ pending
        let mut out = Vec::new();
        fsm.request_switch_zone(None, &[0], &st, 2000, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, 29);

        // 2. Danh sách khu về (K0: 2 người, K1: 0 người) -> tick kế tiếp phải lập tức nhảy sang K1 (cmd=21, data=[1])
        st.zones = vec![
            ZoneEntry { zone_id: 0, num_players: 2, max_players: 15 },
            ZoneEntry { zone_id: 1, num_players: 0, max_players: 15 },
        ];
        st.zones_updated_ms = 2200;
        out.clear();
        fsm.tick(&mut st, &world, &graph, 2300, &mut out);
        assert!(
            out.iter().any(|p| p.cmd == 21 && p.data == vec![1]),
            "expected immediate zone switch to K1 once zone list arrived, got {:?}",
            out
        );
    }
}
