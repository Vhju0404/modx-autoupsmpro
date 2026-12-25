using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Cấu hình đồng bộ 1-1 với Go Web QLTK (NativeAOT-safe, không dùng reflection).
    /// </summary>
    public sealed class UpSmProConfig
    {
        public const int ItemGoldBar = 457;
        public const int ItemTdlt = 521;
        public const int ItemTdlt2 = 1523;
        public const int ItemTdlt3 = 1524;
        public const int ItemNhoTim = 211;
        public const int ItemNhoXanh = 212;
        public const int ItemPorata1 = 454;
        public const int ItemPorata2 = 921;
        public const int ItemPorata3 = 1884;

        // 1. Bản đồ & Khu vực
        public int FarmMapId = 29;
        public int FarmZoneId = -1;
        public bool LockZone;
        public bool AvoidCrowded = true;
        public int MaxPlayersZone = 3;
        public bool AutoSplitZones = true;
        public bool SkipSuperMob = true;
        public string MobKindFilter = "all";         // "all" | "ground" | "fly"
        public long MinMobHp;
        public long MaxMobHp;
        public string TargetMobName = "";
        public int KsSkipHpPct;                      // 0 = tắt; 1..99 = bỏ qua quái < % HP khi có đối thủ đang đánh
        public bool SwitchZoneWhenEmpty;             // Tự đổi khu 0 người / ít người nhất khi hết quái sống
        public int KilisAmuletMinutes;               // Map 181 Ôsin: 0 = tắt | 10 | 60 | 530 phút
        public HashSet<int> AvoidFarmZones = new HashSet<int>();

        // 2. Train mượt & Combo 27 Skill
        public string TrainMode = "tdlt";            // "tdlt" | "chay"
        public bool TeleToMobTdlt = false;           // false = đứng 1 chỗ đánh toàn map (nhanh nhất); true = blink sát quái
        public bool FastAttackNoAnim = true;         // Xóa hoạt ảnh skillPaint, xả gói trực tiếp
        public string AttackPaceMode = "auto";       // "auto" | "safe_pc" | "turbo"
        public string AttackSkillMode = "melee_only";// "punch_only" | "melee_only" | "all" | "slots"
        public string AttackSkillSlots = "1";
        public HashSet<int> AttackSkillIds = new HashSet<int> { 0, 2, 4, 17 };
        public double GameSpeed = 1.0;
        public int CharSpeed = 9;

        // 3. Goback chuẩn Mod PC
        public bool GobackEnabled = true;
        public int GobackMapId = -1;
        public int GobackZoneId = -1;
        public bool GobackUseCoords;
        public int GobackX = -1;
        public int GobackY = -1;
        public bool GobackOnLowMp;
        public long GobackMpAbs = 10;
        public int GobackMpPct = 5;

        // 4. TĐLT, Bùa, Sinh tồn & Cộng Tiềm Năng
        public bool UseTdltIfHave = true;
        public bool AutoBuyTdlt = true;
        public int TdltItemId = ItemTdlt;
        public bool AutoBuyCharm;
        public string CharmDuration = "1h";
        public List<int> CharmItemIds = new List<int> { 213, 214, 219 };
        public int EatBeanHpPct = 25;
        public int EatBeanMpPct = 20;
        public bool AutoEatGrape = true;
        public int EatGrapeStaminaPct = 20;
        public string GrapePreference = "auto";
        public bool AutoHarvestPea = true;
        public bool AutoAskClanBean;
        public bool AutoUpPotential;
        public string PotentialMode = "balanced";
        public long TargetHp;
        public long TargetKi;
        public long TargetSd;
        public bool DodgeBossPk = true;
        public bool AutoFusionPorata;

        // 5. Nhặt đồ, Up Vàng & Hành trang
        public bool AutoPickGold = true;
        public bool AutoPickGems = true;
        public bool KeepAllSkh = true;
        public int MinKeepStars = 3;
        public bool PickAll;
        public HashSet<int> PickItemIds = new HashSet<int> { 77, 190, 457, 861 };
        public bool AutoStoreHouse = true;
        public bool AutoSellTrash;
        public bool AutoDropItems;
        public HashSet<int> DropItemIds = new HashSet<int>();
        public bool AutoUseItems;
        public List<int> UseItemIds = new List<int>();
        public int UseItemIntervalSec = 600;
        public bool AutoBuyGoldBar;
        public long GoldBarThreshold = 1_900_000_000L;

        // 6. Mục tiêu dừng & Tối ưu
        public long TargetPower;
        public long TargetGold;
        public int MaxOnlineMinutes;
        public bool StopOnTarget = true;
        public string AntiAfkMode = "nudge";
        public string EcoMode = "maponly";
        public int FpsLimit = 20;
        public bool BlackScreen;

        public void LoadFromFile(string path)
        {
            if (string.IsNullOrWhiteSpace(path) || !File.Exists(path)) return;
            try
            {
                string raw = File.ReadAllText(path);
                using var doc = JsonDocument.Parse(raw);
                ApplyWrapper(doc.RootElement);
            }
            catch { }
        }

        public void ApplyWrapper(JsonElement root)
        {
            if (root.ValueKind != JsonValueKind.Object) return;
            if (root.TryGetProperty("settings", out var s) && s.ValueKind == JsonValueKind.Object)
                ApplySettings(s);
            else
                ApplySettings(root);

            // Ghi đè riêng từng acc (-1 = giữ mặc định từ settings)
            int accMap = GetInt(root, "farm_map_id", -1);
            if (accMap >= 0) FarmMapId = accMap;
            int accZone = GetInt(root, "farm_zone_id", -1);
            if (accZone >= 0) FarmZoneId = accZone;

            if (root.TryGetProperty("goback_enabled", out var ge) && (ge.ValueKind == JsonValueKind.True || ge.ValueKind == JsonValueKind.False))
                GobackEnabled = ge.GetBoolean();
            int gm = GetInt(root, "goback_map_id", -1);
            if (gm >= 0) GobackMapId = gm;
            int gz = GetInt(root, "goback_zone_id", -1);
            if (gz >= 0) GobackZoneId = gz;
            int gx = GetInt(root, "goback_x", -1);
            int gy = GetInt(root, "goback_y", -1);
            if (gx >= 0 && gy >= 0) { GobackX = gx; GobackY = gy; }
            bool accHasExplicitGb = gm >= 0 || gx > 0;
            if (root.TryGetProperty("goback_use_coords", out var guc) && (guc.ValueKind == JsonValueKind.True || guc.ValueKind == JsonValueKind.False))
            {
                bool b = guc.GetBoolean();
                if (b || accHasExplicitGb) GobackUseCoords = b;
            }

            long tp = GetLong(root, "target_power", 0);
            if (tp > 0) TargetPower = tp;
            long tg = GetLong(root, "target_gold", 0);
            if (tg > 0) TargetGold = tg;

            if (root.TryGetProperty("avoid_farm_zones", out var av) && av.ValueKind == JsonValueKind.Array)
            {
                AvoidFarmZones.Clear();
                foreach (var el in av.EnumerateArray())
                    if (el.TryGetInt32(out int z) && z >= 0) AvoidFarmZones.Add(z);
            }

            ApplyEngineRuntimeKnobs();
        }

        private void ApplySettings(JsonElement s)
        {
            FarmMapId = GetInt(s, "farm_map_id", FarmMapId);
            FarmZoneId = GetInt(s, "farm_zone_id", FarmZoneId);
            LockZone = GetBool(s, "lock_zone", LockZone);
            AvoidCrowded = GetBool(s, "avoid_crowded", AvoidCrowded);
            MaxPlayersZone = System.Math.Clamp(GetInt(s, "max_players_zone", MaxPlayersZone), 1, 30);
            AutoSplitZones = GetBool(s, "auto_split_zones", AutoSplitZones);
            SkipSuperMob = GetBool(s, "skip_super_mob", SkipSuperMob);
            MobKindFilter = GetStr(s, "mob_kind_filter", MobKindFilter).Trim().ToLowerInvariant();
            if (MobKindFilter != "all" && MobKindFilter != "ground" && MobKindFilter != "fly") MobKindFilter = "all";
            MinMobHp = System.Math.Max(0, GetLong(s, "min_mob_hp", MinMobHp));
            MaxMobHp = System.Math.Max(0, GetLong(s, "max_mob_hp", MaxMobHp));
            TargetMobName = GetStr(s, "target_mob_name", TargetMobName).Trim();
            KsSkipHpPct = System.Math.Clamp(GetInt(s, "ks_skip_hp_pct", KsSkipHpPct), 0, 99);
            SwitchZoneWhenEmpty = GetBool(s, "switch_zone_when_empty", SwitchZoneWhenEmpty);
            KilisAmuletMinutes = UpSmProKilisZone.NormalizeKilisMinutes(GetInt(s, "kilis_amulet_minutes", KilisAmuletMinutes));

            TrainMode = GetStr(s, "train_mode", TrainMode).Trim().ToLowerInvariant();
            if (TrainMode != "tdlt" && TrainMode != "chay") TrainMode = "tdlt";
            TeleToMobTdlt = GetBool(s, "tele_to_mob_tdlt", TeleToMobTdlt);
            FastAttackNoAnim = GetBool(s, "fast_attack_no_anim", FastAttackNoAnim);
            AttackPaceMode = GetStr(s, "attack_pace_mode", AttackPaceMode).Trim().ToLowerInvariant();
            if (AttackPaceMode != "auto" && AttackPaceMode != "safe_pc" && AttackPaceMode != "turbo") AttackPaceMode = "safe_pc";
            AttackSkillMode = GetStr(s, "attack_skill_mode", AttackSkillMode).Trim().ToLowerInvariant();
            AttackSkillSlots = GetStr(s, "attack_skill_slots", AttackSkillSlots);
            ReadIntSet(s, "attack_skill_ids", AttackSkillIds);
            GameSpeed = System.Math.Clamp(GetDouble(s, "game_speed", GameSpeed), 1.0, 2.0);
            CharSpeed = System.Math.Clamp(GetInt(s, "char_speed", CharSpeed), 4, 15);

            GobackEnabled = GetBool(s, "goback_enabled", GobackEnabled);
            GobackMapId = GetInt(s, "goback_map_id", GobackMapId);
            GobackZoneId = GetInt(s, "goback_zone_id", GobackZoneId);
            GobackUseCoords = GetBool(s, "goback_use_coords", GobackUseCoords);
            GobackX = GetInt(s, "goback_x", GobackX);
            GobackY = GetInt(s, "goback_y", GobackY);
            GobackOnLowMp = GetBool(s, "goback_on_low_mp", GobackOnLowMp);
            GobackMpAbs = System.Math.Max(0, GetLong(s, "goback_mp_abs", GobackMpAbs));
            GobackMpPct = System.Math.Clamp(GetInt(s, "goback_mp_pct", GobackMpPct), 0, 95);

            UseTdltIfHave = GetBool(s, "use_tdlt_if_have", UseTdltIfHave);
            AutoBuyTdlt = GetBool(s, "auto_buy_tdlt", AutoBuyTdlt);
            TdltItemId = GetInt(s, "tdlt_item_id", TdltItemId);
            if (TdltItemId <= 0) TdltItemId = ItemTdlt;
            AutoBuyCharm = GetBool(s, "auto_buy_charm", AutoBuyCharm);
            CharmDuration = GetStr(s, "charm_duration", CharmDuration).Trim().ToLowerInvariant();
            ReadIntList(s, "charm_item_ids", CharmItemIds);
            EatBeanHpPct = System.Math.Clamp(GetInt(s, "eat_bean_hp_pct", EatBeanHpPct), 0, 95);
            EatBeanMpPct = System.Math.Clamp(GetInt(s, "eat_bean_mp_pct", EatBeanMpPct), 0, 95);
            AutoEatGrape = GetBool(s, "auto_eat_grape", AutoEatGrape);
            EatGrapeStaminaPct = System.Math.Clamp(GetInt(s, "eat_grape_stamina_pct", EatGrapeStaminaPct), 5, 95);
            GrapePreference = GetStr(s, "grape_preference", GrapePreference).Trim().ToLowerInvariant();
            AutoHarvestPea = GetBool(s, "auto_harvest_pea", AutoHarvestPea);
            AutoAskClanBean = GetBool(s, "auto_ask_clan_bean", AutoAskClanBean);
            AutoUpPotential = GetBool(s, "auto_up_potential", AutoUpPotential);
            PotentialMode = GetStr(s, "potential_mode", PotentialMode).Trim().ToLowerInvariant();
            TargetHp = System.Math.Max(0, GetLong(s, "target_hp", TargetHp));
            TargetKi = System.Math.Max(0, GetLong(s, "target_ki", TargetKi));
            TargetSd = System.Math.Max(0, GetLong(s, "target_sd", TargetSd));
            DodgeBossPk = GetBool(s, "dodge_boss_pk", DodgeBossPk);
            AutoFusionPorata = GetBool(s, "auto_fusion_porata", AutoFusionPorata);

            AutoPickGold = GetBool(s, "auto_pick_gold", AutoPickGold);
            AutoPickGems = GetBool(s, "auto_pick_gems", AutoPickGems);
            KeepAllSkh = GetBool(s, "keep_all_skh", KeepAllSkh);
            MinKeepStars = System.Math.Clamp(GetInt(s, "min_keep_stars", MinKeepStars), 1, 8);
            PickAll = GetBool(s, "pick_all", PickAll);
            ReadIntSet(s, "pick_item_ids", PickItemIds);
            AutoStoreHouse = GetBool(s, "auto_store_house", AutoStoreHouse);
            AutoSellTrash = GetBool(s, "auto_sell_trash", AutoSellTrash);
            AutoDropItems = GetBool(s, "auto_drop_items", AutoDropItems);
            ReadIntSet(s, "drop_item_ids", DropItemIds);
            AutoUseItems = GetBool(s, "auto_use_items", AutoUseItems);
            ReadIntList(s, "use_item_ids", UseItemIds);
            UseItemIntervalSec = System.Math.Clamp(GetInt(s, "use_item_interval_sec", UseItemIntervalSec), 5, 7200);
            AutoBuyGoldBar = GetBool(s, "auto_buy_gold_bar", AutoBuyGoldBar);
            GoldBarThreshold = System.Math.Max(500_000_000L, GetLong(s, "gold_bar_threshold", GoldBarThreshold));

            TargetPower = System.Math.Max(0, GetLong(s, "target_power", TargetPower));
            TargetGold = System.Math.Max(0, GetLong(s, "target_gold", TargetGold));
            MaxOnlineMinutes = System.Math.Max(0, GetInt(s, "max_online_minutes", MaxOnlineMinutes));
            StopOnTarget = GetBool(s, "stop_on_target", StopOnTarget);

            AntiAfkMode = GetStr(s, "anti_afk_mode", AntiAfkMode).Trim().ToLowerInvariant();
            EcoMode = GetStr(s, "eco_mode", EcoMode).Trim().ToLowerInvariant();
            FpsLimit = System.Math.Clamp(GetInt(s, "fps_limit", FpsLimit), 8, 60);
            BlackScreen = GetBool(s, "black_screen", BlackScreen);
        }

        private void ApplyEngineRuntimeKnobs()
        {
            ModConfig.GameSpeed = GameSpeed;
            ModConfig.TargetFps = FpsLimit;
            if (BlackScreen)
                EcoRender.Apply(ModKit.EcoMode.Blackout);
            else if (!string.IsNullOrEmpty(EcoMode))
                EcoRender.Apply(EcoRender.Parse(EcoMode, EcoRender.Mode));
        }

        private static int GetInt(JsonElement o, string k, int fb)
            => o.TryGetProperty(k, out var p) && p.TryGetInt32(out int v) ? v : fb;
        private static long GetLong(JsonElement o, string k, long fb)
            => o.TryGetProperty(k, out var p) && p.TryGetInt64(out long v) ? v : fb;
        private static double GetDouble(JsonElement o, string k, double fb)
            => o.TryGetProperty(k, out var p) && p.TryGetDouble(out double v) ? v : fb;
        private static bool GetBool(JsonElement o, string k, bool fb)
            => o.TryGetProperty(k, out var p) && (p.ValueKind == JsonValueKind.True || p.ValueKind == JsonValueKind.False) ? p.GetBoolean() : fb;
        private static string GetStr(JsonElement o, string k, string fb)
            => o.TryGetProperty(k, out var p) && p.ValueKind == JsonValueKind.String ? (p.GetString() ?? fb) : fb;

        private static void ReadIntSet(JsonElement o, string k, HashSet<int> dst)
        {
            if (!o.TryGetProperty(k, out var p) || p.ValueKind != JsonValueKind.Array) return;
            dst.Clear();
            foreach (var el in p.EnumerateArray())
                if (el.TryGetInt32(out int v)) dst.Add(v);
        }

        private static void ReadIntList(JsonElement o, string k, List<int> dst)
        {
            if (!o.TryGetProperty(k, out var p) || p.ValueKind != JsonValueKind.Array) return;
            dst.Clear();
            foreach (var el in p.EnumerateArray())
                if (el.TryGetInt32(out int v)) dst.Add(v);
        }
    }
}
