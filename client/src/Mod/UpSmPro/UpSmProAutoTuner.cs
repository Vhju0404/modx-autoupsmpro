using System;
using System.Collections.Generic;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Balanced AIMD Auto-Tuner nhịp đánh sát trần theo server ACK thật (-9 mob HP / -12 mob die / 45 miss),
    /// đồng bộ 1-1 với Rust swarm-rs/src/bot/tuner.rs.
    /// </summary>
    public sealed class UpSmProAutoTuner
    {
        public const long InitialExtraMarginMs = 28;
        public const long MinExtraMarginMs = 6;
        public const long MaxExtraMarginMs = 140;
        public const long HardMinAutoCdMs = 304;
        private const ushort MissWindowMask = 0x03FF; // 10-shot rolling window
        private const int MissWindowLen = 10;

        public long ExtraMarginMs { get; set; } = InitialExtraMarginMs;
        public long ConfirmedHits { get; private set; }
        public long MissedHits { get; private set; }
        public long CorpseShots { get; private set; }
        public long LastEffectiveCdMs { get; private set; }
        public int MissStreak => missStreak;

        private long pendingSentAtMs = -1;
        private int cleanStreak;
        private int missStreak;
        private ushort recentMissMask;
        private int recentSamples;
        private ulong accRing;
        private int accRingLen;
        private int backoffEvents;

        /// <summary>True khi mọi quái trong gói đánh trước đều đã chết — tách đòn thừa vào xác quái khỏi lỗi nuốt dame.</summary>
        public static bool AreAllTargetsDead(ICollection<int> lastAttackMobIds)
        {
            if (lastAttackMobIds == null || lastAttackMobIds.Count == 0 || GameScr.vMob == null)
                return false;
            foreach (int mid in lastAttackMobIds)
            {
                bool foundAlive = false;
                for (int i = 0; i < GameScr.vMob.size(); i++)
                {
                    if (GameScr.vMob.elementAt(i) is Mob m && m.mobId == mid)
                    {
                        if (!m.isDie && m.hp > 0 && m.status != 0)
                            foundAlive = true;
                        break;
                    }
                }
                if (foundAlive) return false;
            }
            return true;
        }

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
            CorpseShots = 0;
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
                recentMissMask = (ushort)((recentMissMask << 1) & MissWindowMask);
                if (recentSamples < MissWindowLen) recentSamples++;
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
            if (ExtraMarginMs > 72L)
                ExtraMarginMs = 56L;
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

        public void OnAttackSent(long nowMs, long lastConfirmMs, long effectiveCdMs, bool autoMode, bool soloZone, bool inWarmup, bool prevTargetsDead = false)
        {
            LastEffectiveCdMs = effectiveCdMs;
            if (pendingSentAtMs >= 0 && nowMs - pendingSentAtMs >= 180L)
            {
                if (lastConfirmMs >= pendingSentAtMs)
                {
                    ConfirmedHits++;
                    cleanStreak++;
                    missStreak = 0;
                    recentMissMask = (ushort)((recentMissMask << 1) & MissWindowMask);
                    if (recentSamples < MissWindowLen) recentSamples++;
                    accRing = (accRing << 1) | 1UL;
                    if (accRingLen < 64) accRingLen++;
                    if (autoMode)
                    {
                        int needed;
                        long step;
                        if (ExtraMarginMs > 44L) { needed = 10; step = 4L; }
                        else if (ExtraMarginMs <= 18L) { needed = 16; step = 2L; }
                        else if (backoffEvents == 0) { needed = 8; step = 4L; }
                        else if (backoffEvents == 1) { needed = 12; step = 3L; }
                        else { needed = 16; step = 2L; }
                        if (cleanStreak >= needed)
                        {
                            cleanStreak = 0;
                            ExtraMarginMs = System.Math.Max(MinExtraMarginMs, ExtraMarginMs - step);
                            if (backoffEvents > 0) backoffEvents--;
                        }
                    }
                }
                else if (prevTargetsDead)
                {
                    CorpseShots++;
                    missStreak = 0;
                }
                else
                {
                    MissedHits++;
                    cleanStreak = 0;
                    missStreak++;
                    recentMissMask = (ushort)(((recentMissMask << 1) | 1) & MissWindowMask);
                    if (recentSamples < MissWindowLen) recentSamples++;
                    accRing <<= 1;
                    if (accRingLen < 64) accRingLen++;
                    int winMisses = PopCount16((ushort)(recentMissMask & MissWindowMask));
                    bool shouldBackoff = !inWarmup
                        && (missStreak >= 2 || (recentSamples >= 5 && winMisses >= 3));
                    if (autoMode && shouldBackoff)
                    {
                        long step = ExtraMarginMs > 44L ? 4L : 8L;
                        backoffEvents = System.Math.Min(3, backoffEvents + 1);
                        ExtraMarginMs = System.Math.Min(MaxExtraMarginMs, ExtraMarginMs + step);
                    }
                }
            }
            pendingSentAtMs = nowMs;
        }

        private static int PopCount16(ushort v)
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
