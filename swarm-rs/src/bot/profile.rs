use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub const ITEM_GOLD_BAR: i16 = 457;
pub const ITEM_TDLT: i16 = 521;
pub const ITEM_TDLT_2: i16 = 1523;
pub const ITEM_TDLT_3: i16 = 1524;
pub const ITEM_NHO_TIM: i16 = 211;
pub const ITEM_NHO_XANH: i16 = 212;
pub const ITEM_PORATA_1: i16 = 454;
pub const ITEM_PORATA_2: i16 = 921;
pub const ITEM_PORATA_3: i16 = 1884;
pub const ICON_TDLT_BUFF: i16 = 4387;
pub const ICON_KILIS_BUFF: i16 = 15359;

fn de_null_vec<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TrainProfile {
    pub farm_map_id: u16,
    pub farm_zone_id: i8, // -1 = auto
    pub lock_zone: bool,
    pub avoid_crowded: bool,
    pub max_players_zone: usize,
    pub auto_split_zones: bool,
    pub skip_super_mob: bool,
    pub mob_kind_filter: String, // "all" | "ground" | "fly"
    pub min_mob_hp: i64,
    pub max_mob_hp: i64,
    pub target_mob_name: String,
    pub ks_skip_hp_pct: i32,
    pub switch_zone_when_empty: bool,
    pub kilis_amulet_minutes: i32,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub avoid_farm_zones: Vec<i8>,

    pub train_mode: String,        // "tdlt" | "chay"
    pub tele_to_mob_tdlt: bool,    // false = đứng 1 chỗ đánh toàn map (nhanh nhất); true = blink sát quái
    pub fast_attack_no_anim: bool,
    pub attack_pace_mode: String,  // "auto" | "safe_pc" | "turbo"
    pub attack_skill_mode: String, // "punch_only" | "melee_only" | "all" | "slots"
    pub attack_skill_slots: String,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub attack_skill_ids: Vec<i8>,
    pub game_speed: f64,
    pub char_speed: i32,

    pub goback_enabled: bool,
    pub goback_map_id: i32,
    pub goback_zone_id: i8,
    pub goback_use_coords: bool,
    pub goback_x: i16,
    pub goback_y: i16,
    pub goback_on_low_mp: bool,
    pub goback_mp_abs: i64,
    pub goback_mp_pct: i32,

    pub use_tdlt_if_have: bool,
    pub auto_buy_tdlt: bool,
    pub tdlt_item_id: i16,
    pub auto_buy_charm: bool,
    pub charm_duration: String,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub charm_item_ids: Vec<i16>,
    pub eat_bean_hp_pct: i32,
    pub eat_bean_mp_pct: i32,
    pub auto_eat_grape: bool,
    pub eat_grape_stamina_pct: i32,
    pub grape_preference: String,
    pub auto_harvest_pea: bool,
    pub auto_ask_clan_bean: bool,
    pub auto_up_potential: bool,
    pub potential_mode: String,
    pub target_hp: i64,
    pub target_ki: i64,
    pub target_sd: i64,
    pub dodge_boss_pk: bool,
    pub auto_fusion_porata: bool,

    pub auto_pick_gold: bool,
    pub auto_pick_gems: bool,
    pub keep_all_skh: bool,
    pub min_keep_stars: i32,
    pub pick_all: bool,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub pick_item_ids: Vec<i16>,
    pub auto_store_house: bool,
    pub auto_sell_trash: bool,
    pub auto_drop_items: bool,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub drop_item_ids: Vec<i16>,
    pub auto_use_items: bool,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub use_item_ids: Vec<i16>,
    pub use_item_interval_sec: i32,
    pub auto_buy_gold_bar: bool,
    pub gold_bar_threshold: i64,

    pub target_power: i64,
    pub target_gold: i64,
    pub max_online_minutes: i32,
    pub stop_on_target: bool,
    pub anti_afk_mode: String,
    pub eco_mode: String,
    pub fps_limit: i32,
    pub black_screen: bool,
}

impl Default for TrainProfile {
    fn default() -> Self {
        Self {
            farm_map_id: 29,
            farm_zone_id: -1,
            lock_zone: false,
            avoid_crowded: true,
            max_players_zone: 3,
            auto_split_zones: true,
            skip_super_mob: true,
            mob_kind_filter: "all".into(),
            min_mob_hp: 0,
            max_mob_hp: 0,
            target_mob_name: String::new(),
            ks_skip_hp_pct: 0,
            switch_zone_when_empty: false,
            kilis_amulet_minutes: 0,
            avoid_farm_zones: Vec::new(),

            train_mode: "tdlt".into(),
            tele_to_mob_tdlt: false,
            fast_attack_no_anim: true,
            attack_pace_mode: "auto".into(),
            attack_skill_mode: "melee_only".into(),
            attack_skill_slots: "1".into(),
            attack_skill_ids: vec![0, 2, 4, 17],
            game_speed: 1.0,
            char_speed: 9,

            goback_enabled: true,
            goback_map_id: -1,
            goback_zone_id: -1,
            goback_use_coords: false,
            goback_x: -1,
            goback_y: -1,
            goback_on_low_mp: false,
            goback_mp_abs: 10,
            goback_mp_pct: 5,

            use_tdlt_if_have: true,
            auto_buy_tdlt: true,
            tdlt_item_id: ITEM_TDLT,
            auto_buy_charm: false,
            charm_duration: "1h".into(),
            charm_item_ids: vec![213, 214, 219],
            eat_bean_hp_pct: 25,
            eat_bean_mp_pct: 20,
            auto_eat_grape: true,
            eat_grape_stamina_pct: 20,
            grape_preference: "auto".into(),
            auto_harvest_pea: true,
            auto_ask_clan_bean: false,
            auto_up_potential: false,
            potential_mode: "balanced".into(),
            target_hp: 0,
            target_ki: 0,
            target_sd: 0,
            dodge_boss_pk: true,
            auto_fusion_porata: false,

            auto_pick_gold: true,
            auto_pick_gems: true,
            keep_all_skh: true,
            min_keep_stars: 3,
            pick_all: false,
            pick_item_ids: vec![77, 190, 457, 861],
            auto_store_house: true,
            auto_sell_trash: false,
            auto_drop_items: false,
            drop_item_ids: Vec::new(),
            auto_use_items: false,
            use_item_ids: Vec::new(),
            use_item_interval_sec: 600,
            auto_buy_gold_bar: false,
            gold_bar_threshold: 1_900_000_000,

            target_power: 0,
            target_gold: 0,
            max_online_minutes: 0,
            stop_on_target: true,
            anti_afk_mode: "nudge".into(),
            eco_mode: "maponly".into(),
            fps_limit: 20,
            black_screen: false,
        }
    }
}

impl TrainProfile {
    /// Parse `config_sync`, `SwarmStartReq`, hoặc `--stdin-launch` JSON (settings + ghi đè riêng từng acc).
    pub fn from_wrapper_value(root: &Value) -> Self {
        let mut p = Self::default();
        p.apply_wrapper(root);
        p
    }

    pub fn apply_wrapper(&mut self, root: &Value) {
        let s = root.get("settings").filter(|v| v.is_object()).unwrap_or(root);
        self.apply_settings(s);

        if let Some(m) = root.get("farm_map_id").and_then(|v| v.as_i64()) {
            if (0..=250).contains(&m) {
                self.farm_map_id = m as u16;
            }
        }
        if let Some(z) = root.get("farm_zone_id").and_then(|v| v.as_i64()) {
            if (0..=99).contains(&z) {
                self.farm_zone_id = z as i8;
            }
        }
        if let Some(b) = root.get("goback_enabled").and_then(|v| v.as_bool()) {
            self.goback_enabled = b;
        }
        if let Some(m) = root.get("goback_map_id").and_then(|v| v.as_i64()) {
            if m >= 0 {
                self.goback_map_id = m as i32;
            }
        }
        if let Some(z) = root.get("goback_zone_id").and_then(|v| v.as_i64()) {
            if z >= 0 {
                self.goback_zone_id = z as i8;
            }
        }
        let acc_has_explicit_gb = root
            .get("goback_map_id")
            .and_then(|v| v.as_i64())
            .map(|m| m >= 0)
            .unwrap_or(false)
            || root
                .get("goback_x")
                .and_then(|v| v.as_i64())
                .map(|x| x > 0)
                .unwrap_or(false);
        if let Some(b) = root.get("goback_use_coords").and_then(|v| v.as_bool()) {
            if b || acc_has_explicit_gb {
                self.goback_use_coords = b;
            }
        }
        if let (Some(gx), Some(gy)) = (
            root.get("goback_x").and_then(|v| v.as_i64()),
            root.get("goback_y").and_then(|v| v.as_i64()),
        ) {
            if gx > 0 && gy > 0 {
                self.goback_x = gx as i16;
                self.goback_y = gy as i16;
            }
        }
        if let Some(tp) = root.get("target_power").and_then(|v| v.as_i64()) {
            if tp > 0 {
                self.target_power = tp;
            }
        }
        if let Some(tg) = root.get("target_gold").and_then(|v| v.as_i64()) {
            if tg > 0 {
                self.target_gold = tg;
            }
        }
        if let Some(arr) = root.get("avoid_farm_zones").and_then(|v| v.as_array()) {
            self.avoid_farm_zones = arr
                .iter()
                .filter_map(|v| v.as_i64())
                .filter(|&z| (0..=99).contains(&z))
                .map(|z| z as i8)
                .collect();
        }
        if let Some(eco) = root.get("eco_mode").and_then(|v| v.as_str()) {
            let trimmed = eco.trim().to_ascii_lowercase();
            if !trimmed.is_empty() {
                self.eco_mode = trimmed;
            }
        }
    }

    fn apply_settings(&mut self, s: &Value) {
        if let Some(v) = s.get("farm_map_id").and_then(|v| v.as_i64()) {
            if (0..=250).contains(&v) {
                self.farm_map_id = v as u16;
            }
        }
        if let Some(v) = s.get("farm_zone_id").and_then(|v| v.as_i64()) {
            self.farm_zone_id = v.clamp(-1, 99) as i8;
        }
        set_bool(s, "lock_zone", &mut self.lock_zone);
        set_bool(s, "avoid_crowded", &mut self.avoid_crowded);
        if let Some(v) = s.get("max_players_zone").and_then(|v| v.as_i64()) {
            self.max_players_zone = v.clamp(1, 30) as usize;
        }
        set_bool(s, "auto_split_zones", &mut self.auto_split_zones);
        set_bool(s, "skip_super_mob", &mut self.skip_super_mob);
        set_str_low(s, "mob_kind_filter", &mut self.mob_kind_filter);
        if !matches!(self.mob_kind_filter.as_str(), "all" | "ground" | "fly") {
            self.mob_kind_filter = "all".into();
        }
        set_i64(s, "min_mob_hp", &mut self.min_mob_hp);
        set_i64(s, "max_mob_hp", &mut self.max_mob_hp);
        set_str(s, "target_mob_name", &mut self.target_mob_name);
        if let Some(v) = s.get("ks_skip_hp_pct").and_then(|v| v.as_i64()) {
            self.ks_skip_hp_pct = v.clamp(0, 99) as i32;
        }
        set_bool(s, "switch_zone_when_empty", &mut self.switch_zone_when_empty);
        if let Some(v) = s.get("kilis_amulet_minutes").and_then(|v| v.as_i64()) {
            self.kilis_amulet_minutes = crate::bot::kilis_zone::normalize_kilis_minutes(v as i32);
        }

        set_str_low(s, "train_mode", &mut self.train_mode);
        if self.train_mode != "chay" && self.train_mode != "tdlt" {
            self.train_mode = "tdlt".into();
        }
        set_bool(s, "tele_to_mob_tdlt", &mut self.tele_to_mob_tdlt);
        set_bool(s, "fast_attack_no_anim", &mut self.fast_attack_no_anim);
        set_str_low(s, "attack_pace_mode", &mut self.attack_pace_mode);
        if !matches!(self.attack_pace_mode.as_str(), "auto" | "safe_pc" | "turbo") {
            self.attack_pace_mode = "auto".into();
        }
        set_str_low(s, "attack_skill_mode", &mut self.attack_skill_mode);
        set_str(s, "attack_skill_slots", &mut self.attack_skill_slots);
        if let Some(arr) = s.get("attack_skill_ids").and_then(|v| v.as_array()) {
            self.attack_skill_ids = arr.iter().filter_map(|v| v.as_i64()).map(|v| v as i8).collect();
        }
        if let Some(v) = s.get("game_speed").and_then(|v| v.as_f64()) {
            self.game_speed = v.clamp(1.0, 2.0);
        }
        if let Some(v) = s.get("char_speed").and_then(|v| v.as_i64()) {
            self.char_speed = v.clamp(4, 15) as i32;
        }

        set_bool(s, "goback_enabled", &mut self.goback_enabled);
        if let Some(v) = s.get("goback_map_id").and_then(|v| v.as_i64()) {
            self.goback_map_id = v as i32;
        }
        if let Some(v) = s.get("goback_zone_id").and_then(|v| v.as_i64()) {
            self.goback_zone_id = v as i8;
        }
        set_bool(s, "goback_use_coords", &mut self.goback_use_coords);
        if let Some(v) = s.get("goback_x").and_then(|v| v.as_i64()) {
            self.goback_x = v as i16;
        }
        if let Some(v) = s.get("goback_y").and_then(|v| v.as_i64()) {
            self.goback_y = v as i16;
        }
        set_bool(s, "goback_on_low_mp", &mut self.goback_on_low_mp);
        set_i64(s, "goback_mp_abs", &mut self.goback_mp_abs);
        set_i32(s, "goback_mp_pct", &mut self.goback_mp_pct);

        set_bool(s, "use_tdlt_if_have", &mut self.use_tdlt_if_have);
        set_bool(s, "auto_buy_tdlt", &mut self.auto_buy_tdlt);
        if let Some(v) = s.get("tdlt_item_id").and_then(|v| v.as_i64()) {
            if v > 0 {
                self.tdlt_item_id = v as i16;
            }
        }
        set_bool(s, "auto_buy_charm", &mut self.auto_buy_charm);
        set_str_low(s, "charm_duration", &mut self.charm_duration);
        if let Some(arr) = s.get("charm_item_ids").and_then(|v| v.as_array()) {
            self.charm_item_ids = arr.iter().filter_map(|v| v.as_i64()).map(|v| v as i16).collect();
        }
        set_i32(s, "eat_bean_hp_pct", &mut self.eat_bean_hp_pct);
        set_i32(s, "eat_bean_mp_pct", &mut self.eat_bean_mp_pct);
        set_bool(s, "auto_eat_grape", &mut self.auto_eat_grape);
        set_i32(s, "eat_grape_stamina_pct", &mut self.eat_grape_stamina_pct);
        set_str_low(s, "grape_preference", &mut self.grape_preference);
        set_bool(s, "auto_harvest_pea", &mut self.auto_harvest_pea);
        set_bool(s, "auto_ask_clan_bean", &mut self.auto_ask_clan_bean);
        set_bool(s, "auto_up_potential", &mut self.auto_up_potential);
        set_str_low(s, "potential_mode", &mut self.potential_mode);
        set_i64(s, "target_hp", &mut self.target_hp);
        set_i64(s, "target_ki", &mut self.target_ki);
        set_i64(s, "target_sd", &mut self.target_sd);
        set_bool(s, "dodge_boss_pk", &mut self.dodge_boss_pk);
        set_bool(s, "auto_fusion_porata", &mut self.auto_fusion_porata);

        set_bool(s, "auto_pick_gold", &mut self.auto_pick_gold);
        set_bool(s, "auto_pick_gems", &mut self.auto_pick_gems);
        set_bool(s, "keep_all_skh", &mut self.keep_all_skh);
        if let Some(v) = s.get("min_keep_stars").and_then(|v| v.as_i64()) {
            self.min_keep_stars = v.clamp(1, 8) as i32;
        }
        set_bool(s, "pick_all", &mut self.pick_all);
        if let Some(arr) = s.get("pick_item_ids").and_then(|v| v.as_array()) {
            self.pick_item_ids = arr.iter().filter_map(|v| v.as_i64()).map(|v| v as i16).collect();
        }
        set_bool(s, "auto_store_house", &mut self.auto_store_house);
        set_bool(s, "auto_sell_trash", &mut self.auto_sell_trash);
        set_bool(s, "auto_drop_items", &mut self.auto_drop_items);
        if let Some(arr) = s.get("drop_item_ids").and_then(|v| v.as_array()) {
            self.drop_item_ids = arr
                .iter()
                .filter_map(|v| v.as_i64())
                .filter(|&v| (1..=9999).contains(&v))
                .map(|v| v as i16)
                .collect();
        }
        set_bool(s, "auto_use_items", &mut self.auto_use_items);
        if let Some(arr) = s.get("use_item_ids").and_then(|v| v.as_array()) {
            self.use_item_ids = arr
                .iter()
                .filter_map(|v| v.as_i64())
                .filter(|&v| (1..=9999).contains(&v))
                .map(|v| v as i16)
                .collect();
        }
        if let Some(v) = s.get("use_item_interval_sec").and_then(|v| v.as_i64()) {
            self.use_item_interval_sec = v.clamp(5, 7200) as i32;
        }
        set_bool(s, "auto_buy_gold_bar", &mut self.auto_buy_gold_bar);
        if let Some(v) = s.get("gold_bar_threshold").and_then(|v| v.as_i64()) {
            self.gold_bar_threshold = v.max(500_000_000);
        }

        set_i64(s, "target_power", &mut self.target_power);
        set_i64(s, "target_gold", &mut self.target_gold);
        set_i32(s, "max_online_minutes", &mut self.max_online_minutes);
        set_bool(s, "stop_on_target", &mut self.stop_on_target);
        set_str_low(s, "anti_afk_mode", &mut self.anti_afk_mode);
        set_str_low(s, "eco_mode", &mut self.eco_mode);
        if let Some(v) = s.get("fps_limit").and_then(|v| v.as_i64()) {
            self.fps_limit = v.clamp(8, 60) as i32;
        }
        set_bool(s, "black_screen", &mut self.black_screen);
    }
}

fn set_bool(o: &Value, k: &str, dst: &mut bool) {
    if let Some(v) = o.get(k).and_then(|x| x.as_bool()) {
        *dst = v;
    }
}
fn set_i32(o: &Value, k: &str, dst: &mut i32) {
    if let Some(v) = o.get(k).and_then(|x| x.as_i64()) {
        *dst = v as i32;
    }
}
fn set_i64(o: &Value, k: &str, dst: &mut i64) {
    if let Some(v) = o.get(k).and_then(|x| x.as_i64()) {
        *dst = v;
    }
}
fn set_str(o: &Value, k: &str, dst: &mut String) {
    if let Some(v) = o.get(k).and_then(|x| x.as_str()) {
        *dst = v.trim().to_string();
    }
}
fn set_str_low(o: &Value, k: &str, dst: &mut String) {
    if let Some(v) = o.get(k).and_then(|x| x.as_str()) {
        *dst = v.trim().to_ascii_lowercase();
    }
}
