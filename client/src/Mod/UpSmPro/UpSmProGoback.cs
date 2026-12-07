using System;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Goback chuẩn Mod PC: lưu tọa độ (Map, Khu, X, Y), tự về nhà ăn đùi gà khi chết hoặc hết KI,
    /// rồi quay lại đúng Map + Khu + Tọa độ đã chốt.
    /// </summary>
    public sealed class UpSmProGoback
    {
        public int RuntimeMapId { get; private set; } = -1;
        public int RuntimeZoneId { get; private set; } = -1;
        public int RuntimeX { get; private set; } = -1;
        public int RuntimeY { get; private set; } = -1;

        public bool NeedHomeRecover { get; private set; }
        public bool NeedReturnCoords { get; private set; }
        public string RecoverReason { get; private set; } = "";
        public long LastChickenAtMs { get; private set; }

        public static int HomeMapForGender(int gender) => 21 + System.Math.Clamp(gender, 0, 2);

        public static bool ShouldRecoverHomeForLowMp(bool enabled, bool gobackOnLowMp, long mp, long mpFull, long mpAbs, int mpPct)
        {
            if (!enabled || !gobackOnLowMp || mpFull <= 0) return false;
            if (mpAbs > 0 && mp <= mpAbs) return true;
            if (mpPct > 0 && (mp * 100L / mpFull) <= mpPct) return true;
            return false;
        }

        public void RememberFarmPosition(int mapId, int zoneId, int x, int y)
        {
            if (mapId < 0 || mapId == 21 || mapId == 22 || mapId == 23) return;
            RuntimeMapId = mapId;
            if (zoneId >= 0) RuntimeZoneId = zoneId;
            if (x > 0 && y > 0) { RuntimeX = x; RuntimeY = y; }
        }

        public void CaptureExplicit(UpSmProConfig cfg, int mapId, int zoneId, int x, int y)
        {
            if (mapId < 0) return;
            cfg.GobackEnabled = true;
            cfg.GobackMapId = mapId;
            cfg.GobackZoneId = zoneId;
            cfg.GobackUseCoords = true;
            cfg.GobackX = x;
            cfg.GobackY = y;
            RememberFarmPosition(mapId, zoneId, x, y);
        }

        public void TriggerHomeRecover(string reason)
        {
            NeedHomeRecover = true;
            NeedReturnCoords = true;
            RecoverReason = reason ?? "recover";
        }

        public void MarkHomeRecovered()
        {
            NeedHomeRecover = false;
            RecoverReason = "";
        }

        public void MarkCoordsReached()
        {
            NeedReturnCoords = false;
        }

        public int ResolveTargetMap(UpSmProConfig cfg)
        {
            if (cfg.GobackEnabled && cfg.GobackMapId >= 0) return cfg.GobackMapId;
            if (cfg.FarmMapId >= 0) return cfg.FarmMapId;
            return RuntimeMapId >= 0 ? RuntimeMapId : 29;
        }

        public int ResolveTargetZone(UpSmProConfig cfg)
        {
            if (cfg.GobackEnabled && cfg.GobackZoneId >= 0) return cfg.GobackZoneId;
            if (cfg.FarmZoneId >= 0) return cfg.FarmZoneId;
            if (cfg.GobackEnabled && cfg.LockZone && RuntimeZoneId >= 0) return RuntimeZoneId;
            return -1;
        }

        public bool TryGetReturnCoords(UpSmProConfig cfg, out int x, out int y)
        {
            if (cfg.GobackEnabled && cfg.GobackUseCoords)
            {
                if (cfg.GobackX > 0 && cfg.GobackY > 0)
                {
                    x = cfg.GobackX;
                    y = cfg.GobackY;
                    return true;
                }
                if (RuntimeX > 0 && RuntimeY > 0)
                {
                    x = RuntimeX;
                    y = RuntimeY;
                    return true;
                }
            }
            x = -1;
            y = -1;
            return false;
        }

        public bool CanEatHomeChicken(long nowMs) => nowMs - LastChickenAtMs >= 1100L;
        public void MarkChickenEaten(long nowMs) => LastChickenAtMs = nowMs;
    }
}
