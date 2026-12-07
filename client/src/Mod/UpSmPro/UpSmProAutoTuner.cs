using System;

namespace Mod.UpSmPro
{
    /// <summary>
    /// AIMD Auto-Tuner nhịp đánh sát trần theo server ACK thật (-9 mob HP / -12 mob die / 45 miss),
    /// đồng bộ 1-1 với Rust swarm-rs/src/bot/tuner.rs.
    /// </summary>
    public sealed class UpSmProAutoTuner
    {
        public const long InitialExtraMarginMs = 64;
        public const long MinExtraMarginMs = 4;
        public const long MaxExtraMarginMs = 140;
        public const long HardMinAutoCdMs = 304;

        public long ExtraMarginMs { get; set; } = InitialExtraMarginMs;
        public long ConfirmedHits { get; private set; }
        public long MissedHits { get; private set; }
        public long LastEffectiveCdMs { get; private set; }
        public int MissStreak => missStreak;

        private long pendingSentAtMs = -1;
        private int cleanStreak;
        private int missStreak;
        private byte recentMissMask;
        private int recentSamples;
        private ulong accRing;
        private int accRingLen;
        private int backoffEvents;

        public double AccuracyPct
        {
            get
            {
                if (accRingLen <= 0) return 100.0;
                ulong mask = accRingLen >= 64 ? ulong.MaxValue : ((1UL << accRingLen) - 1UL);
                int ok = PopCount64(accRing & mask);
                return System.Math.Round(ok * 100.0 / accRingLen, 1);
            }
        }

        public void ResetStats()
        {
            pendingSentAtMs = -1;
            ConfirmedHits = 0;
            MissedHits = 0;
            cleanStreak = 0;
            missStreak = 0;
            recentMissMask = 0;
            recentSamples = 0;
            accRing = 0;
            accRingLen = 0;
        }

        public void ClearPending()
        {
            pendingSentAtMs = -1;
        }

        /// <summary>Xóa pending khi chuyển pha nhưng vẫn ghi nhận nếu đòn cuối ĐÃ được server xác nhận.</summary>
        public void ClearPendingPreserveConfirmed(long lastConfirmMs)
        {
            long prev = pendingSentAtMs;
            pendingSentAtMs = -1;
            if (prev >= 0 && lastConfirmMs >= prev)
            {
                ConfirmedHits++;
                cleanStreak++;
                missStreak = 0;
                recentMissMask = (byte)(recentMissMask << 1);
                if (recentSamples < 8) recentSamples++;
                accRing = (accRing << 1) | 1UL;
                if (accRingLen < 64) accRingLen++;
            }
        }

        public void ResetMissStreak() => missStreak = 0;

        public void OnZoneChange()
        {
            pendingSentAtMs = -1;
            cleanStreak = 0;
            missStreak = 0;
            recentMissMask = 0;
            recentSamples = 0;
            backoffEvents = 0;
            // Giữ nguyên mốc margin đã học trên cùng server (chỉ hạ nhẹ trần nếu > 100ms)
            if (ExtraMarginMs > 100L)
                ExtraMarginMs = 96L;
        }

        public long ComputeCooldownMs(int skillTemplateId, int baseCooldownMs, string paceMode)
        {
            long cd = System.Math.Max(0L, baseCooldownMs);
            if (UpSmProCombatHelper.SlowExtraCdSkillIds.Contains(skillTemplateId))
                return cd + 500L;
            if (string.Equals(paceMode, "auto", StringComparison.OrdinalIgnoreCase))
                return System.Math.Max(HardMinAutoCdMs, cd + ExtraMarginMs);
            if (string.Equals(paceMode, "turbo", StringComparison.OrdinalIgnoreCase))
                return System.Math.Max(390L, cd * 11L / 10L);
            return System.Math.Max(415L, cd * 6L / 5L);
        }

        public void OnAttackSent(long nowMs, long lastConfirmMs, long effectiveCdMs, bool autoMode, bool soloZone, bool inWarmup)
        {
            LastEffectiveCdMs = effectiveCdMs;
            if (pendingSentAtMs >= 0 && nowMs - pendingSentAtMs >= 180L)
            {
                if (lastConfirmMs >= pendingSentAtMs)
                {
                    ConfirmedHits++;
                    cleanStreak++;
                    missStreak = 0;
                    recentMissMask = (byte)(recentMissMask << 1);
                    if (recentSamples < 8) recentSamples++;
                    accRing = (accRing << 1) | 1UL;
                    if (accRingLen < 64) accRingLen++;
                    if (autoMode)
                    {
                        int needed = backoffEvents == 0 ? 8 : (backoffEvents == 1 ? 14 : 24);
                        long step = backoffEvents == 0 ? 5L : (backoffEvents == 1 ? 3L : 2L);
                        if (cleanStreak >= needed)
                        {
                            cleanStreak = 0;
                            ExtraMarginMs = System.Math.Max(MinExtraMarginMs, ExtraMarginMs - step);
                            if (backoffEvents > 0) backoffEvents--;
                        }
                    }
                }
                else
                {
                    MissedHits++;
                    cleanStreak = 0;
                    missStreak++;
                    recentMissMask = (byte)((recentMissMask << 1) | 1);
                    if (recentSamples < 8) recentSamples++;
                    accRing <<= 1;
                    if (accRingLen < 64) accRingLen++;
                    int winMisses = PopCount8(recentMissMask);
                    bool shouldBackoff = !inWarmup && (soloZone || missStreak >= 2 || (recentSamples >= 4 && winMisses >= 2));
                    if (autoMode && shouldBackoff)
                    {
                        backoffEvents = System.Math.Min(3, backoffEvents + 1);
                        ExtraMarginMs = System.Math.Min(MaxExtraMarginMs, ExtraMarginMs + 8L);
                    }
                }
            }
            pendingSentAtMs = nowMs;
        }

        private static int PopCount8(byte v)
        {
            int c = 0;
            for (int x = v; x != 0; x &= x - 1) c++;
            return c;
        }

        private static int PopCount64(ulong v)
        {
            int c = 0;
            while (v != 0UL) { v &= v - 1UL; c++; }
            return c;
        }
    }
}
