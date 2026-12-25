using System;
using System.Collections.Generic;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Radar né Boss / PK liên tài khoản + bộ nhớ khu chết lặp (>= 2 lần / 5 phút).
    /// </summary>
    public sealed class UpSmProBossRadar
    {
        private readonly Dictionary<long, long> blockedUntil = new Dictionary<long, long>();
        private readonly Dictionary<long, (int count, long firstAtMs)> deathMemory = new Dictionary<long, (int, long)>();

        private static long Key(int mapId, int zoneId) => ((long)mapId << 16) | (uint)(zoneId & 0xFFFF);

        public void RecordBossZone(int mapId, int zoneId, long nowMs, long ttlMs = 600_000L)
        {
            if (mapId < 0 || zoneId < 0) return;
            blockedUntil[Key(mapId, zoneId)] = nowMs + System.Math.Max(30_000L, ttlMs);
        }

        public bool RecordDeathInZone(int mapId, int zoneId, long nowMs)
        {
            if (mapId < 0 || zoneId < 0) return false;
            long k = Key(mapId, zoneId);
            if (deathMemory.TryGetValue(k, out var cur) && nowMs - cur.firstAtMs <= 300_000L)
            {
                int next = cur.count + 1;
                deathMemory[k] = (next, cur.firstAtMs);
                if (next >= 2)
                {
                    RecordBossZone(mapId, zoneId, nowMs, 600_000L);
                    return true;
                }
                return false;
            }
            deathMemory[k] = (1, nowMs);
            return false;
        }

        public bool IsZoneBlacklisted(int mapId, int zoneId, long nowMs)
        {
            if (mapId < 0 || zoneId < 0) return false;
            long k = Key(mapId, zoneId);
            if (!blockedUntil.TryGetValue(k, out long exp)) return false;
            if (nowMs >= exp) { blockedUntil.Remove(k); return false; }
            return true;
        }

        /// <summary>Các NPC sự kiện có cTypePk == 5 nhưng không gây sát thương (Ăn trộm, Xinbato, Ở dơ, Trọng tài, event NPC HP nhỏ).</summary>
        public static bool IsBenignTypePk5(string rawName, long maxHp = 0)
        {
            if (maxHp > 0 && maxHp <= 5_000L) return true;
            if (string.IsNullOrWhiteSpace(rawName)) return false;
            string compact = ModKit.ModConfig.Fold(rawName).Replace(" ", "");
            if (compact.Contains("antrom", StringComparison.Ordinal)
                || compact.Contains("xinbato", StringComparison.Ordinal)
                || compact.Contains("trongtai", StringComparison.Ordinal)
                || compact.Contains("onggianoel", StringComparison.Ordinal)
                || compact.Contains("lancon", StringComparison.Ordinal)
                || compact.Contains("thongoc", StringComparison.Ordinal)
                || compact.Contains("nguoituyet", StringComparison.Ordinal))
                return true;
            if (MatchesExactOrNumbered(compact, "odo") || MatchesExactOrNumbered(compact, "bima"))
                return true;
            return false;
        }

        private static bool MatchesExactOrNumbered(string compact, string prefix)
            => compact.StartsWith(prefix, StringComparison.Ordinal)
                && (compact.Length == prefix.Length || char.IsDigit(compact[prefix.Length]));

        public bool DetectHostileInCurrentMap(out string hostileName)
        {
            hostileName = "";
            if (GameScr.vCharInMap == null) return false;
            Char me = Char.myCharz();
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                if (GameScr.vCharInMap.elementAt(i) is not Char other) continue;
                if (me != null && other.charID == me.charID) continue;
                string nm = other.cName ?? "";
                bool looksPet = nm.StartsWith("$", StringComparison.Ordinal) || nm.StartsWith("#", StringComparison.Ordinal)
                    || (me != null && other.charID == -me.charID);
                if (looksPet) continue;
                // Boss: cTypePk == 5 (trừ NPC không gây sát thương như Ăn trộm / Xinbato / Ở dơ); Người bật PK: cTypePk == 3
                bool isBoss = other.cTypePk == 5 && other.cHP > 0 && !IsBenignTypePk5(nm, other.cHPFull);
                bool isPk = other.cTypePk == 3 && other.cHP > 0;
                if (isBoss || isPk)
                {
                    hostileName = string.IsNullOrWhiteSpace(nm) ? (isBoss ? "Boss" : "PK") : nm;
                    return true;
                }
            }
            return false;
        }

        public int CountOtherPlayersInMap()
        {
            if (GameScr.vCharInMap == null) return 0;
            Char me = Char.myCharz();
            int count = 0;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                if (GameScr.vCharInMap.elementAt(i) is not Char other) continue;
                if (other.isDie || other.cHP <= 0) continue;
                if (me != null && (other.charID == me.charID || other.charID == -me.charID)) continue;
                string nm = other.cName ?? "";
                if (other.charID > 0) { count++; continue; }
                // Đệ tử người khác đang farm khu (-100M < charID < 0, tên bắt đầu bằng '$'/'#', không phải NPC sự kiện -1B)
                if (other.charID > -100_000_000 && other.cTypePk != 5
                    && (nm.StartsWith("$", StringComparison.Ordinal) || nm.StartsWith("#", StringComparison.Ordinal)))
                    count++;
            }
            return count;
        }

        public int PickSafeZone(int mapId, int currentZone, int maxPlayers, HashSet<int> avoidZones, long nowMs)
        {
            GameScr gs = GameScr.gI();
            if (gs?.zones == null || gs.numPlayer == null) return -1;
            int len = System.Math.Min(gs.zones.Length, gs.numPlayer.Length);
            int bestZone = -1;
            int bestCount = int.MaxValue;

            for (int i = 0; i < len; i++)
            {
                int z = gs.zones[i];
                if (z == currentZone) continue;
                if (IsZoneBlacklisted(mapId, z, nowMs)) continue;
                if (avoidZones != null && avoidZones.Contains(z)) continue;
                int players = gs.numPlayer[i];
                int cap = (gs.maxPlayer != null && i < gs.maxPlayer.Length) ? gs.maxPlayer[i] : 15;
                if (players >= cap) continue;
                if (maxPlayers > 0 && players >= maxPlayers) continue;
                if (players < bestCount || (players == bestCount && bestZone == 0 && z > 0))
                {
                    bestCount = players;
                    bestZone = z;
                }
            }
            return bestZone;
        }
    }
}
