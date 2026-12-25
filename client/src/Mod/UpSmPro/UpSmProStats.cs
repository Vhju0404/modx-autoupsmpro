using System;
using System.Globalization;
using System.Text.Json;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Bộ đo & tính toán hiệu suất Up SM + Up Vàng chuẩn Mod PC (mở rộng Tiềm Năng + ETA + Hits/min).
    /// </summary>
    public sealed class UpSmProStats
    {
        public long StartTimeMs { get; private set; }
        public long StartUnixMs { get; private set; }
        public long StartPower { get; private set; }
        public long StartPotential { get; private set; }
        public long StartGold { get; private set; }
        public int StartGoldBars { get; private set; }

        public long TotalHits { get; private set; }
        public long MobsKilled { get; private set; }
        public double HitAccuracyPct { get; private set; } = 100.0;
        public long EffectiveCdMs { get; private set; }
        public int Deaths { get; private set; }
        public int LootSkh { get; private set; }
        public int LootStar { get; private set; }
        public int LootGems { get; private set; }

        public long LastPower { get; private set; }
        public long LastPotential { get; private set; }
        public long LastGold { get; private set; }
        public int LastGoldBars { get; private set; }
        public bool Initialized { get; private set; }

        public void EnsureBaseline(long nowMs, long power, long potential, long gold, int goldBars)
        {
            if (!Initialized && power > 0)
            {
                Reset(nowMs, power, potential, gold, goldBars);
                return;
            }
            LastPower = power;
            LastPotential = potential;
            LastGold = gold;
            LastGoldBars = goldBars;
        }

        public void Reset(long nowMs, long power, long potential, long gold, int goldBars)
        {
            StartTimeMs = nowMs;
            StartUnixMs = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            StartPower = power;
            StartPotential = potential;
            StartGold = gold;
            StartGoldBars = goldBars;
            LastPower = power;
            LastPotential = potential;
            LastGold = gold;
            LastGoldBars = goldBars;
            TotalHits = 0;
            MobsKilled = 0;
            HitAccuracyPct = 100.0;
            EffectiveCdMs = 0;
            Deaths = 0;
            LootSkh = 0;
            LootStar = 0;
            LootGems = 0;
            Initialized = true;
        }

        public void RecordHit() => TotalHits++;
        public void SyncConfirmedHits(long confirmedHits) => TotalHits = System.Math.Max(0L, confirmedHits);
        public void RecordMobKill() => MobsKilled++;
        public void UpdatePacerTelemetry(double accuracyPct, long effectiveCdMs)
        {
            HitAccuracyPct = accuracyPct;
            EffectiveCdMs = effectiveCdMs;
        }
        public void RecordDeath() => Deaths++;
        public void RecordLoot(bool isSkh, bool isStar, bool isGem)
        {
            if (isSkh) LootSkh++;
            if (isStar) LootStar++;
            if (isGem) LootGems++;
        }

        public StatsSnapshot Compute(long nowMs, long targetPower, long targetGold)
        {
            if (!Initialized || StartTimeMs <= 0)
                return default;
            long elapsedMs = System.Math.Max(1000L, nowMs - StartTimeMs);
            long elapsedSec = elapsedMs / 1000L;
            double minutes = elapsedMs / 60_000.0;
            double hours = elapsedMs / 3_600_000.0;

            long gainedPower = System.Math.Max(0L, LastPower - StartPower);
            long gainedPot = System.Math.Max(0L, LastPotential - StartPotential);
            long gainedGold = System.Math.Max(0L, LastGold - StartGold);
            int gainedBars = System.Math.Max(0, LastGoldBars - StartGoldBars);
            long effGainedGold = gainedGold + gainedBars * 500_000_000L;

            double powPerMin = gainedPower / minutes;
            double powPerHour = gainedPower / hours;
            double potPerHour = gainedPot / hours;
            double goldPerHour = effGainedGold / hours;
            double hitsPerMin = TotalHits / minutes;
            double mobsPerMin = MobsKilled / minutes;
            double mobsPerHour = MobsKilled / hours;

            long etaPow = 0;
            if (targetPower > LastPower && powPerHour > 1.0)
                etaPow = (long)(((targetPower - LastPower) / powPerHour) * 3600.0);

            long etaGold = 0;
            if (targetGold > LastGold && goldPerHour > 1.0)
                etaGold = (long)(((targetGold - LastGold) / goldPerHour) * 3600.0);

            return new StatsSnapshot
            {
                StartTimeMs = StartUnixMs,
                ElapsedSec = elapsedSec,
                StartPower = StartPower,
                GainedPower = gainedPower,
                PowerPerMin = powPerMin,
                PowerPerHour = powPerHour,
                StartPotential = StartPotential,
                GainedPotential = gainedPot,
                PotentialPerHour = potPerHour,
                StartGold = StartGold,
                GainedGold = effGainedGold,
                GoldPerHour = goldPerHour,
                StartGoldBars = StartGoldBars,
                GainedGoldBars = gainedBars,
                TotalHits = TotalHits,
                HitsPerMin = hitsPerMin,
                MobsKilled = MobsKilled,
                MobsPerMin = mobsPerMin,
                MobsPerHour = mobsPerHour,
                HitAccuracyPct = HitAccuracyPct,
                EffectiveCdMs = EffectiveCdMs,
                Deaths = Deaths,
                LootSkh = LootSkh,
                LootStar = LootStar,
                LootGems = LootGems,
                ItemsPicked = LootSkh + LootStar + LootGems,
                EtaPowerSec = etaPow,
                EtaGoldSec = etaGold
            };
        }

        public string BuildHudPill(long nowMs, bool tdltActive)
        {
            StatsSnapshot s = Compute(nowMs, 0, 0);
            if (s.ElapsedSec >= 5 && s.PowerPerHour >= 1000)
                return ModHudRenderer.FormatCompact((long)s.PowerPerHour) + "/h";
            if (s.ElapsedSec >= 5 && s.GoldPerHour >= 1000)
                return ModHudRenderer.FormatCompact((long)s.GoldPerHour) + "v/h";
            return tdltActive ? "TDLT" : "CHAY";
        }

        public void WriteJson(Utf8JsonWriter w, long nowMs, long targetPower, long targetGold)
        {
            StatsSnapshot s = Compute(nowMs, targetPower, targetGold);
            w.WriteStartObject();
            w.WriteNumber("start_time_ms", s.StartTimeMs);
            w.WriteNumber("elapsed_sec", s.ElapsedSec);
            w.WriteNumber("start_power", s.StartPower);
            w.WriteNumber("gained_power", s.GainedPower);
            w.WriteNumber("power_per_min", System.Math.Round(s.PowerPerMin, 1));
            w.WriteNumber("power_per_hour", System.Math.Round(s.PowerPerHour, 1));
            w.WriteNumber("start_potential", s.StartPotential);
            w.WriteNumber("gained_potential", s.GainedPotential);
            w.WriteNumber("potential_per_hour", System.Math.Round(s.PotentialPerHour, 1));
            w.WriteNumber("start_gold", s.StartGold);
            w.WriteNumber("gained_gold", s.GainedGold);
            w.WriteNumber("gold_per_hour", System.Math.Round(s.GoldPerHour, 1));
            w.WriteNumber("start_gold_bars", s.StartGoldBars);
            w.WriteNumber("gained_gold_bars", s.GainedGoldBars);
            w.WriteNumber("total_hits", s.TotalHits);
            w.WriteNumber("hits_per_min", System.Math.Round(s.HitsPerMin, 1));
            w.WriteNumber("mobs_killed", s.MobsKilled);
            w.WriteNumber("mobs_per_min", System.Math.Round(s.MobsPerMin, 1));
            w.WriteNumber("mobs_per_hour", System.Math.Round(s.MobsPerHour, 1));
            w.WriteNumber("hit_accuracy_pct", System.Math.Round(s.HitAccuracyPct, 1));
            w.WriteNumber("effective_cd_ms", s.EffectiveCdMs);
            w.WriteNumber("deaths", s.Deaths);
            w.WriteNumber("loot_skh", s.LootSkh);
            w.WriteNumber("loot_star", s.LootStar);
            w.WriteNumber("loot_gems", s.LootGems);
            w.WriteNumber("items_picked", s.ItemsPicked);
            w.WriteNumber("eta_power_sec", s.EtaPowerSec);
            w.WriteNumber("eta_gold_sec", s.EtaGoldSec);
            w.WriteNumber("shots_sent", s.TotalHits);
            w.WriteNumber("shots_per_min", System.Math.Round(s.HitsPerMin, 1));
            w.WriteNumber("mob_touches", s.MobsKilled);
            w.WriteNumber("touches_per_min", System.Math.Round(s.MobsPerMin, 1));
            w.WriteNumber("mob_lasthits", s.MobsKilled);
            w.WriteNumber("lasthits_per_min", System.Math.Round(s.MobsPerMin, 1));
            w.WriteNumber("recent_5m_mobs_per_min", System.Math.Round(s.MobsPerMin, 1));
            w.WriteNumber("recent_5m_shots_per_min", System.Math.Round(s.HitsPerMin, 1));
            w.WriteNumber("recent_5m_ack_pct", System.Math.Round(s.HitAccuracyPct, 1));
            w.WriteEndObject();
        }

        public static string FormatCompactRate(double v)
        {
            if (v >= 1_000_000_000.0) return (v / 1_000_000_000.0).ToString("0.00", CultureInfo.InvariantCulture) + "B";
            if (v >= 1_000_000.0) return (v / 1_000_000.0).ToString("0.0", CultureInfo.InvariantCulture) + "M";
            if (v >= 1_000.0) return (v / 1_000.0).ToString("0.0", CultureInfo.InvariantCulture) + "K";
            return ((long)v).ToString(CultureInfo.InvariantCulture);
        }
    }

    public struct StatsSnapshot
    {
        public long StartTimeMs;
        public long ElapsedSec;
        public long StartPower;
        public long GainedPower;
        public double PowerPerMin;
        public double PowerPerHour;
        public long StartPotential;
        public long GainedPotential;
        public double PotentialPerHour;
        public long StartGold;
        public long GainedGold;
        public double GoldPerHour;
        public int StartGoldBars;
        public int GainedGoldBars;
        public long TotalHits;
        public double HitsPerMin;
        public long MobsKilled;
        public double MobsPerMin;
        public double MobsPerHour;
        public double HitAccuracyPct;
        public long EffectiveCdMs;
        public int Deaths;
        public int LootSkh;
        public int LootStar;
        public int LootGems;
        public long ItemsPicked;
        public long EtaPowerSec;
        public long EtaGoldSec;
    }
}
