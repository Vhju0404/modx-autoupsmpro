using System;
using System.Collections.Generic;
using System.Text.Json;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Bộ tự kiểm tra logic thuần (T1/DST) cho Auto Up SM & Vàng Pro chạy qua NroClient250.exe --selftest.
    /// </summary>
    public static class UpSmProSelfTest
    {
        public static void Run(Action<string, bool> check)
        {
            // 1. Pacing safe_pc vs turbo vs auto khớp chuẩn Mod PC
            long safePunch = UpSmProCombatHelper.ComputeSkillCooldownMs(0, 300, "safe_pc");
            long safeLong = UpSmProCombatHelper.ComputeSkillCooldownMs(1, 1000, "safe_pc");
            long safeHeal = UpSmProCombatHelper.ComputeSkillCooldownMs(7, 5000, "safe_pc");
            long turboPunch = UpSmProCombatHelper.ComputeSkillCooldownMs(0, 300, "turbo");
            check("UpSmPro pacing safe_pc (max 415ms, cd*6/5, +500ms) va turbo (max 390ms, cd*1.1)",
                safePunch == 415 && safeLong == 1200 && safeHeal == 5500 && turboPunch == 390);

            // 1b. Balanced AIMD Auto-Tuner: khởi đầu +28ms, bỏ qua đòn thừa xác chết & 1 nhịp nhiễu đơn lẻ, nới +8ms khi trượt >=2 liên tiếp, giữ margin qua đổi khu
            var tuner = new UpSmProAutoTuner();
            long tNow = 5000;
            for (int i = 0; i < 9; i++)
            {
                long eff = tuner.ComputeCooldownMs(17, 330, "auto");
                tuner.OnAttackSent(tNow, tNow - 10, eff, true, true, false);
                tNow += eff;
            }
            long expectedTight = UpSmProAutoTuner.InitialExtraMarginMs - 4L;
            bool tightened = tuner.ConfirmedHits == 8 && tuner.ExtraMarginMs == expectedTight
                && tuner.ComputeCooldownMs(17, 330, "auto") == 330L + expectedTight
                && System.Math.Abs(tuner.AccuracyPct - 100.0) < 0.1;
            tuner.OnAttackSent(tNow, 0, 330L + expectedTight, true, true, false, prevTargetsDead: true); // đòn thừa xác chết -> 0 phạt
            bool corpseSafe = tuner.CorpseShots == 1 && tuner.MissedHits == 0 && tuner.ExtraMarginMs == expectedTight;
            tNow += 330L + expectedTight;
            tuner.OnAttackSent(tNow, 0, 330L + expectedTight, true, false, false); // 1 phát KS đơn lẻ không phạt
            bool crowdedSafe = tuner.ExtraMarginMs == expectedTight;
            tNow += 330L + expectedTight;
            tuner.OnAttackSent(tNow, 0, 330L + expectedTight, true, false, false); // trượt phát thứ 2 liên tiếp -> nới +8ms
            bool backedOff = tuner.MissedHits == 2 && tuner.ExtraMarginMs == expectedTight + 8L;
            long learned = tuner.ExtraMarginMs;
            tuner.OnZoneChange();
            bool zoneKept = tuner.ExtraMarginMs == learned;
            tuner.ExtraMarginMs = 120;
            tuner.OnZoneChange();
            bool zoneClamped = tuner.ExtraMarginMs == 56;
            tuner.ExtraMarginMs = UpSmProAutoTuner.MinExtraMarginMs;
            bool clamped = tuner.ComputeCooldownMs(0, 300, "auto") == 306 && tuner.ComputeCooldownMs(7, 5000, "auto") == 5500;
            bool flyHelpersOk = UpSmProCombatHelper.ComputeFlyingStandX(300, 900, 1440, false) == 880
                && UpSmProCombatHelper.ComputeFlyingStandX(880, 900, 1440, true) == 920
                && UpSmProCombatHelper.ComputeEffectiveVerticalRange(54, true) == 20
                && UpSmProCombatHelper.ShouldHoverKeepNudge(true, 880, 192, 880, 192, 1000, 3600)
                && !UpSmProCombatHelper.ShouldHoverKeepNudge(false, 880, 336, 880, 336, 1000, 3600)
                && UpSmProKilisZone.PickEmptyHopZone(new[] { 0, 1, 2 }, new[] { 0, 0, 2 }, new[] { 15, 15, 15 }, 2, null, new HashSet<int>(), 1, 0) == 1;
            check("UpSmProAutoTuner AIMD + quai bay ±20px/hoverKeep + tranh K0",
                tightened && corpseSafe && crowdedSafe && backedOff && zoneKept && zoneClamped && clamped && flyHelpersOk);

            // 2. Stats & ETA calculator
            var stats = new UpSmProStats();
            stats.Reset(1000, 100_000_000L, 10_000_000L, 50_000_000L, 1);
            stats.EnsureBaseline(3_601_000, 200_000_000L, 110_000_000L, 150_000_000L, 2); // +1h: +100M SM, +100M xu + 1 TV (+500M) = +600M vàng
            for (int i = 0; i < 120; i++) stats.RecordHit();
            var snap = stats.Compute(3_601_000, 400_000_000L, 750_000_000L);
            check("UpSmPro Stats +SM/h +Vang/h (gom Thoi Vang) va ETA chinh xac",
                snap.GainedPower == 100_000_000L
                && System.Math.Abs(snap.PowerPerHour - 100_000_000.0) < 1000.0
                && snap.GainedGold == 600_000_000L
                && snap.EtaPowerSec == 7200
                && System.Math.Abs(snap.HitsPerMin - 2.0) < 0.05);

            // 3. Goback low-MP trigger & explicit coordinate override
            var cfg = new UpSmProConfig { FarmMapId = 29, GobackEnabled = true, GobackOnLowMp = true, GobackMpAbs = 10, GobackMpPct = 5 };
            var gb = new UpSmProGoback();
            gb.CaptureExplicit(cfg, 92, 6, 540, 336);
            bool hasCoords = gb.TryGetReturnCoords(cfg, out int gx, out int gy);
            bool lowMpAbs = UpSmProGoback.ShouldRecoverHomeForLowMp(true, true, 8, 10000, 10, 5);
            bool lowMpPct = UpSmProGoback.ShouldRecoverHomeForLowMp(true, true, 400, 10000, 10, 5);
            bool okMp = !UpSmProGoback.ShouldRecoverHomeForLowMp(true, true, 5000, 10000, 10, 5);
            check("UpSmPro Goback luu toa do va nguong het KI chuan Mod PC",
                gb.ResolveTargetMap(cfg) == 92 && gb.ResolveTargetZone(cfg) == 6
                && hasCoords && gx == 540 && gy == 336 && lowMpAbs && lowMpPct && okMp);

            // 4. BossRadar blacklist + death memory (>=2 lan trong 5p)
            var radar = new UpSmProBossRadar();
            bool d1 = radar.RecordDeathInZone(29, 4, 10_000);
            bool d2 = radar.RecordDeathInZone(29, 4, 60_000);
            bool blocked = radar.IsZoneBlacklisted(29, 4, 120_000);
            bool expired = !radar.IsZoneBlacklisted(29, 4, 700_000);
            check("UpSmPro BossRadar nho khu chet lap >=2/5p va tu mo khoa sau 10p",
                !d1 && d2 && blocked && expired);

            // 5. AutoUpPotential batching (balanced / sd_first / custom)
            var pBal = UpSmProShopAndBag.DecideNextPotentialUpgrade("balanced", 80_000_000L, 1000, 50000, 2000, 0, 0, 0);
            var pSd = UpSmProShopAndBag.DecideNextPotentialUpgrade("sd_first", 5_000_000L, 50000, 50000, 2000, 0, 0, 0);
            var pCustDone = UpSmProShopAndBag.DecideNextPotentialUpgrade("custom", 5_000_000L, 200000, 200000, 10000, 100000, 100000, 5000);
            check("UpSmPro AutoUpPotential chia lo 100/10/1 dung chien luoc",
                pBal.HasValue && pBal.Value.statType == 0 && pBal.Value.batch == 100
                && pSd.HasValue && pSd.Value.statType == 2 && pSd.Value.batch == 10
                && !pCustDone.HasValue);

            // 6. Session signature khớp SHA256("modx_upsmpro_v250:" + accId)[:8] hex
            string sig = UpSmProBridge.ComputeSessionSig("acc_demo");
            check("UpSmProBridge ComputeSessionSig 16-hex on dinh",
                sig.Length == 16 && sig == UpSmProBridge.ComputeSessionSig("acc_demo") && sig != UpSmProBridge.ComputeSessionSig("acc_other"));

            // 7. Config JSON parse NativeAOT-safe + account override + mob_kind_filter
            var parsedCfg = new UpSmProConfig();
            using (var doc = JsonDocument.Parse("{\"farm_map_id\":105,\"goback_enabled\":true,\"goback_map_id\":105,\"goback_zone_id\":3,\"goback_use_coords\":true,\"goback_x\":420,\"goback_y\":312,\"settings\":{\"train_mode\":\"chay\",\"attack_pace_mode\":\"turbo\",\"mob_kind_filter\":\"fly\",\"tele_to_mob_tdlt\":true,\"attack_skill_ids\":[0,1,24],\"skip_super_mob\":true}}"))
            {
                parsedCfg.ApplyWrapper(doc.RootElement);
            }
            check("UpSmProConfig doc JSON profile + ghi de tung acc + mob_kind_filter",
                parsedCfg.FarmMapId == 105 && parsedCfg.TrainMode == "chay" && parsedCfg.AttackPaceMode == "turbo"
                && parsedCfg.MobKindFilter == "fly" && parsedCfg.TeleToMobTdlt
                && parsedCfg.AttackSkillIds.Contains(24) && parsedCfg.GobackX == 420 && parsedCfg.GobackZoneId == 3);

            // 7b. Lọc quái bay (TYPE_BAY=4, TYPE_BAY_DAU=5) vs quái đất (0..3) & tầm skill chuẩn
            bool flyMatch = UpSmProCombatHelper.IsFlyMobType(Mob.TYPE_BAY)
                && UpSmProCombatHelper.IsFlyMobType(Mob.TYPE_BAY_DAU)
                && !UpSmProCombatHelper.IsFlyMobType(Mob.TYPE_DI)
                && UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_BAY, "fly")
                && !UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_DI, "fly")
                && UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_DI, "ground")
                && !UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_BAY, "ground")
                && UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_BAY, "all")
                && UpSmProCombatHelper.MatchesMobKind(Mob.TYPE_DI, "all");
            check("UpSmPro loc quai bay (4/5) vs quai dat (0..3) va tan sat ca 2", flyMatch);

            // 7c. Cơ chế ẩn Namek (gender == 1) tự buff Trị thương hồi HP/KI <= 80% + khẩn cấp <= 45% + bảo toàn goback_use_coords
            bool nmHealOk = !UpSmProComboRunner.ShouldNamekSelfHeal(0, 50, 100, 50, 100)
                && !UpSmProComboRunner.ShouldNamekSelfHeal(2, 50, 100, 50, 100)
                && !UpSmProComboRunner.ShouldNamekSelfHeal(1, 0, 100, 50, 100)
                && !UpSmProComboRunner.ShouldNamekSelfHeal(1, 90, 100, 90, 100)
                && UpSmProComboRunner.ShouldNamekSelfHeal(1, 80, 100, 95, 100)
                && UpSmProComboRunner.ShouldNamekSelfHeal(1, 95, 100, 75, 100)
                && UpSmProComboRunner.ShouldNamekEmergencyHeal(1, 45, 100)
                && !UpSmProComboRunner.ShouldNamekEmergencyHeal(1, 46, 100);
            var gbPreserveCfg = new UpSmProConfig();
            using (var doc2 = JsonDocument.Parse("{\"farm_map_id\":-1,\"goback_map_id\":-1,\"goback_use_coords\":false,\"goback_x\":-1,\"settings\":{\"goback_use_coords\":true}}"))
            {
                gbPreserveCfg.ApplyWrapper(doc2.RootElement);
            }
            check("UpSmPro co che an Namek <=80%/khan<=45% va bao toan goback_use_coords", nmHealOk && gbPreserveCfg.GobackUseCoords);

            // 7d. Xoay đa skill C# không nghẽn CD chiêu dài, clear pending không tạo miss ảo, xác nhận sớm Trị thương
            bool multiSkillOk = UpSmProEngine.IsAttackPacedMono(200, 0, -1, 180, 1064) // chiêu dài (Kamejoko/Antomic) xả ngay sau 200ms khi chưa dùng
                && !UpSmProEngine.IsAttackPacedMono(150, 0, -1, 180, 1064)            // vẫn giữ gap toàn cục 180ms
                && !UpSmProEngine.IsAttackPacedMono(900, 400, 200, 180, 1064)         // chặn chiêu dài khi chưa đủ effCd của chính nó
                && UpSmProEngine.IsAttackPacedMono(1264, 900, 200, 180, 1064);        // đủ effCd của chính nó -> xả
            var t2 = new UpSmProAutoTuner();
            t2.OnAttackSent(1000, 0, 400, true, true, false);
            t2.ClearPendingPreserveConfirmed(1050);
            long beforeMiss = t2.MissedHits;
            t2.OnAttackSent(1500, 1050, 400, true, true, false);
            bool noFalseMiss = t2.ConfirmedHits == 1 && t2.MissedHits == beforeMiss;
            bool healVerifyOk = UpSmProComboRunner.EvaluateHealVerify(1_000_000, 1_000_000, 950_000, 1_000_000, 980_000, 750_000, 10_080, 11_800) == 1
                && UpSmProComboRunner.EvaluateHealVerify(980_000, 1_000_000, 750_000, 1_000_000, 980_000, 750_000, 10_500, 11_800) == 0
                && UpSmProComboRunner.EvaluateHealVerify(980_000, 1_000_000, 750_000, 1_000_000, 980_000, 750_000, 11_800, 11_800) == -1;
            check("UpSmPro da-skill mono, khong miss ao sau clear pending, va xac nhan som NM #7",
                multiSkillOk && noFalseMiss && healVerifyOk);

            // 8. EcoRender MapOnly -> Blackout -> Full restore & 120x90 clamp check
            EcoRender.Apply(EcoMode.MapOnly);
            bool isMapOnly = EcoRender.IsMapOnly && !EcoRender.DrawMapArt;
            EcoRender.Apply(EcoMode.Blackout);
            EcoRender.Apply(EcoMode.Full);
            bool restoredFull = EcoRender.Mode == EcoMode.Full && EcoRender.DrawMapArt && EcoRender.AllowAudio;
            check("EcoRender chuyen vong MapOnly -> Blackout -> Full khoi phuc sach", isMapOnly && restoredFull);

            // 9. Porata (454/921/1884), khoa an toan vut item, auto use item config & HandleItemRequest gate
            var v252Cfg = new UpSmProConfig();
            using (var doc3 = JsonDocument.Parse("{\"settings\":{\"auto_fusion_porata\":true,\"auto_drop_items\":true,\"drop_item_ids\":[225,190],\"auto_use_items\":true,\"use_item_ids\":[381,382],\"use_item_interval_sec\":300}}"))
            {
                v252Cfg.ApplyWrapper(doc3.RootElement);
            }
            bool porataOk = UpSmProShopAndBag.IsPorataId(454) && UpSmProShopAndBag.IsPorataId(921)
                && UpSmProShopAndBag.IsPorataId(1884) && !UpSmProShopAndBag.IsPorataId(381);
            bool dropGuardOk = UpSmProShopAndBag.IsProtectedDropItem(454, 27)
                && UpSmProShopAndBag.IsProtectedDropItem(457, 27)
                && UpSmProShopAndBag.IsProtectedDropItem(521, 27)
                && UpSmProShopAndBag.IsProtectedDropItem(194, 27)
                && UpSmProShopAndBag.IsProtectedDropItem(13, 6)
                && !UpSmProShopAndBag.IsProtectedDropItem(225, 27);
            var sbGate = new UpSmProShopAndBag();
            bool manualSafe = !sbGate.HandleItemRequest(1, 1, 2, v252Cfg, 1000L);
            bool maintStrict = UpSmProEngine.IsSystemMaintenanceNotice("Server sẽ bảo trì sau 5 phút")
                && UpSmProEngine.IsSystemMaintenanceNotice("Hệ thống đang bảo trì định kỳ")
                && !UpSmProEngine.IsSystemMaintenanceNotice("mấy giờ bảo trì vậy ae");
            check("UpSmPro v2.5.2 Porata, khoa vut do hiem, auto use item, gate cmd=-43 va loc bao tri chat",
                v252Cfg.AutoFusionPorata && v252Cfg.AutoDropItems && v252Cfg.DropItemIds.Contains(225)
                && v252Cfg.AutoUseItems && v252Cfg.UseItemIds.Count == 2 && v252Cfg.UseItemIntervalSec == 300
                && porataOk && dropGuardOk && manualSafe && maintStrict);

            // 10. KS vàng theo % HP: strict <, ưu tiên 100% trước 55%, bỏ qua mình/đệ mình/Boss, nhận đối thủ + đệ đối thủ, anti-idle fallback
            var ksCfg = new UpSmProConfig();
            using (var doc4 = JsonDocument.Parse("{\"settings\":{\"ks_skip_hp_pct\":50}}"))
                ksCfg.ApplyWrapper(doc4.RootElement);
            bool ksThreshOk = UpSmProCombatHelper.IsMobAboveKsThreshold(1000, 1000, 50)
                && UpSmProCombatHelper.IsMobAboveKsThreshold(500, 1000, 50)    // == 50% vẫn đánh tiếp!
                && !UpSmProCombatHelper.IsMobAboveKsThreshold(499, 1000, 50)   // < 50% bỏ qua
                && UpSmProCombatHelper.IsMobAboveKsThreshold(1, 1000, 0);      // 0 = tắt
            bool rivalOk = !UpSmProCombatHelper.IsRivalAttacker(123, 123, 0)
                && !UpSmProCombatHelper.IsRivalAttacker(-123, 123, 0)          // đệ mình
                && !UpSmProCombatHelper.IsRivalAttacker(999, 123, 5)           // Boss
                && UpSmProCombatHelper.IsRivalAttacker(456, 123, 0)            // đối thủ
                && UpSmProCombatHelper.IsRivalAttacker(-456, 123, 0);          // đệ đối thủ
            var fakeMe = new Char { cx = 100, cy = 360, charID = 123 };
            var mLow = new Mob { mobId = 1, hp = 400, maxHp = 1000, x = 110, y = 360, xFirst = 110, yFirst = 360 };
            var mHalf = new Mob { mobId = 2, hp = 520, maxHp = 1000, x = 115, y = 360, xFirst = 115, yFirst = 360 };
            var mFresh = new Mob { mobId = 3, hp = 1000, maxHp = 1000, x = 130, y = 360, xFirst = 130, yFirst = 360 };
            var allM = new List<Mob> { mLow, mHalf, mFresh };
            var ksPool = UpSmProCombatHelper.FilterKsMobs(allM, 50);
            Mob ksPick = UpSmProCombatHelper.PickBestMobKs(fakeMe, ksPool, 100, 100);
            Mob fallbackPick = UpSmProCombatHelper.PickLowestHpMob(fakeMe, new List<Mob> { mLow, new Mob { mobId = 4, hp = 200, maxHp = 1000, x = 200, y = 360, xFirst = 200, yFirst = 360 } });
            bool benignBossOk = UpSmProBossRadar.IsBenignTypePk5("Ăn trộm 13", 500_000)
                && UpSmProBossRadar.IsBenignTypePk5("Xinbato", 500_000)
                && UpSmProBossRadar.IsBenignTypePk5("Xin ba tô", 500_000)
                && UpSmProBossRadar.IsBenignTypePk5("Ở dơ 2", 500_000)
                && UpSmProBossRadar.IsBenignTypePk5("Event NPC", 500)
                && !UpSmProBossRadar.IsBenignTypePk5("Fide đại ca", 5_000_000)
                && !UpSmProBossRadar.IsBenignTypePk5("Kuku", 1_000_000);
            check("UpSmPro KS vang %HP (strict <, uu tien 100% truoc 52%, loc doi thu/de, fallback het quai) + bo qua An Trom",
                ksCfg.KsSkipHpPct == 50 && ksThreshOk && rivalOk && benignBossOk
                && ksPool.Count == 2 && ksPick?.mobId == 3 && fallbackPick?.mobId == 4);

            // 11. Kilis (Map 181 Osin 10/60/530p) + Doi khu khi het quai (uu tien 0 nguoi -> it nhat, cooldown 10s) + TDLT 521/1523/1524
            var kCfg = new UpSmProConfig();
            using (var doc5 = JsonDocument.Parse("{\"settings\":{\"switch_zone_when_empty\":true,\"kilis_amulet_minutes\":60}}"))
                kCfg.ApplyWrapper(doc5.RootElement);
            var kBad = new UpSmProConfig();
            using (var doc6 = JsonDocument.Parse("{\"settings\":{\"kilis_amulet_minutes\":99}}"))
                kBad.ApplyWrapper(doc6.RootElement);
            var (mOpenIdx, mOpenTier) = UpSmProKilisZone.MatchKilisMenuIndex(new[] { "Về nhà", "Bùa hỗ trợ", "Từ chối" }, 10);
            var (mTier10, isT10) = UpSmProKilisZone.MatchKilisMenuIndex(new[] { "Đồng ý 5 ngọc 10 phút", "Đồng ý 28 ngọc 60 phút", "Đồng ý 250 ngọc 530 phút", "Từ chối" }, 10);
            var (mTier60, isT60) = UpSmProKilisZone.MatchKilisMenuIndex(new[] { "Đồng ý 5 ngọc 10 phút", "Đồng ý 28 ngọc 60 phút", "Đồng ý 250 ngọc 530 phút", "Từ chối" }, 60);
            var (mTier530, isT530) = UpSmProKilisZone.MatchKilisMenuIndex(new[] { "Đồng ý 5 ngọc 10 phút", "Đồng ý 28 ngọc 60 phút", "Đồng ý 250 ngọc 530 phút", "Từ chối" }, 530);
            int[] zIds = { 0, 1, 2, 3, 4 };
            int[] zPl0 = { 2, 0, 1, 0, 3 };
            int[] zMax = { 15, 15, 15, 15, 15 };
            int pick0 = UpSmProKilisZone.PickEmptyHopZone(zIds, zPl0, zMax, 0, z => z == 1, new HashSet<int>(), 3, 7);
            int[] zPlBusy = { 2, 4, 1, 3, 15 };
            int pickLeast = UpSmProKilisZone.PickEmptyHopZone(zIds, zPlBusy, zMax, 0, null, new HashSet<int>(), 3, 0);
            bool cdParseOk = UpSmProKilisZone.ParseZoneCooldownSec("Bạn chỉ có thể đổi khu vực sau 8 giây nữa") == 8
                && UpSmProKilisZone.ParseZoneCooldownSec("Chào mừng tới sa mạc") == 0
                && UpSmProKilisZone.IsNotEnoughGemsMessage("Bạn không đủ ngọc để thực hiện");
            bool tdltIdOk = UpSmProShopAndBag.IsTdltItemId(521) && UpSmProShopAndBag.IsTdltItemId(1523) && UpSmProShopAndBag.IsTdltItemId(1524)
                && UpSmProShopAndBag.IsProtectedDropItem(1523, 27) && UpSmProShopAndBag.IsProtectedDropItem(1524, 27)
                && UpSmProKilisZone.RequiredGemsForKilis(10) == 5 && UpSmProKilisZone.RequiredGemsForKilis(60) == 28 && UpSmProKilisZone.RequiredGemsForKilis(530) == 250;
            var shopMe = new Char
            {
                arrItemShop = new[]
                {
                    new[]
                    {
                        new Item { template = new ItemTemplate(521, 27, 3, "TDLT", "", 0, 0, 0, 0, false), buyGold = 1 },
                        new Item { template = new ItemTemplate(457, 27, 3, "TV", "", 0, 0, 0, 0, false), buyCoin = 500_000_000 },
                        new Item { template = new ItemTemplate(999, 27, 3, "Spec", "", 0, 0, 0, 0, false), isBuySpec = true, buySpec = 10 },
                    }
                }
            };
            bool buyTypeOk = UpSmProShopAndBag.ResolveShopBuyType(shopMe, 521, 1) == 1
                && UpSmProShopAndBag.ResolveShopBuyType(shopMe, 457, 0) == 0
                && UpSmProShopAndBag.ResolveShopBuyType(shopMe, 999, 1) == 3
                && UpSmProShopAndBag.ResolveShopBuyType(null, 521, 1) == 1
                && UpSmProShopAndBag.ResolveShopBuyType(null, 457, 0) == 0;
            string[] bhmRoot = { "Thưởng Bùa 1h ngẫu nhiên", "Kiểm tra Giao dịch 1 ngọc", "Sách Tuyệt Kỹ", "Cửa hàng Bùa", "Nâng cấp Vật phẩm" };
            string[] bhmDur = { "Bùa Dùng 1 giờ", "Bùa Dùng 8 giờ", "Bùa Dùng 1 tháng", "Đóng" };
            bool bhmMenuOk = UpSmProShopAndBag.FindCharmMenuIndex(bhmRoot, "1h") == 3
                && UpSmProShopAndBag.FindCharmMenuIndex(bhmDur, "1h") == 0
                && UpSmProShopAndBag.FindCharmMenuIndex(bhmDur, "8h") == 1
                && UpSmProShopAndBag.FindCharmMenuIndex(bhmDur, "1m") == 2
                && UpSmProKilisZone.IsShopBlockedMessage("Chức năng bảo vệ đã được bật")
                && UpSmProKilisZone.ParseZoneCooldownSec("Vui lòng chờ 7 giây nữa", true) == 7;
            check("UpSmPro Kilis (Osin 10/60/530p) + Doi khu het quai (Mod PC) + TDLT 521/1523/1524 + BHM menu/bao ve + buyType(0/1/3)",
                kCfg.SwitchZoneWhenEmpty && kCfg.KilisAmuletMinutes == 60 && kBad.KilisAmuletMinutes == 0
                && mOpenIdx == 1 && !mOpenTier && mTier10 == 0 && isT10 && mTier60 == 1 && isT60 && mTier530 == 2 && isT530
                && pick0 == 3 && pickLeast == 2 && cdParseOk && tdltIdOk && buyTypeOk && bhmMenuOk);
        }
    }
}
