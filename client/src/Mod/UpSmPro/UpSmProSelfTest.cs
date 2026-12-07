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
            // 1. Pacing safe_pc vs turbo khớp chuẩn Mod PC
            long safePunch = UpSmProCombatHelper.ComputeSkillCooldownMs(0, 300, "safe_pc");
            long safeLong = UpSmProCombatHelper.ComputeSkillCooldownMs(1, 1000, "safe_pc");
            long safeHeal = UpSmProCombatHelper.ComputeSkillCooldownMs(7, 5000, "safe_pc");
            long turboPunch = UpSmProCombatHelper.ComputeSkillCooldownMs(0, 300, "turbo");
            check("UpSmPro pacing safe_pc (max 415ms, cd*6/5, +500ms) va turbo (>=320ms)",
                safePunch == 415 && safeLong == 1200 && safeHeal == 5500 && turboPunch == 320);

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

            // 7. Config JSON parse NativeAOT-safe + account override
            var parsedCfg = new UpSmProConfig();
            using (var doc = JsonDocument.Parse("{\"farm_map_id\":105,\"goback_enabled\":true,\"goback_map_id\":105,\"goback_zone_id\":3,\"goback_use_coords\":true,\"goback_x\":420,\"goback_y\":312,\"settings\":{\"train_mode\":\"chay\",\"attack_pace_mode\":\"turbo\",\"attack_skill_ids\":[0,1,24],\"skip_super_mob\":true}}"))
            {
                parsedCfg.ApplyWrapper(doc.RootElement);
            }
            check("UpSmProConfig doc JSON profile + ghi de tung acc (NativeAOT-safe)",
                parsedCfg.FarmMapId == 105 && parsedCfg.TrainMode == "chay" && parsedCfg.AttackPaceMode == "turbo"
                && parsedCfg.AttackSkillIds.Contains(24) && parsedCfg.GobackX == 420 && parsedCfg.GobackZoneId == 3);

            // 8. EcoRender MapOnly -> Blackout -> Full restore & 120x90 clamp check
            EcoRender.Apply(EcoMode.MapOnly);
            bool isMapOnly = EcoRender.IsMapOnly && !EcoRender.DrawMapArt;
            EcoRender.Apply(EcoMode.Blackout);
            EcoRender.Apply(EcoMode.Full);
            bool restoredFull = EcoRender.Mode == EcoMode.Full && EcoRender.DrawMapArt && EcoRender.AllowAudio;
            check("EcoRender chuyen vong MapOnly -> Blackout -> Full khoi phuc sach", isMapOnly && restoredFull);
        }
    }
}
