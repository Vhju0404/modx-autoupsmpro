using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Module tách biệt 100% khỏi vòng đánh nóng v2.5.3:
    /// 1. Đổi khu khi hết quái sống (chỉ chạy trong nhánh mobs.Count == 0, ưu tiên khu 0 người -> ít người nhất, tôn trọng cooldown 10s).
    /// 2. Tự mua Bùa hỗ trợ Kilis tại Ôsin (NPC 44) trên Map 181 (Sa mạc hoang vu, icon buff 15359 / 0x3BFF).
    /// </summary>
    public sealed class UpSmProKilisZone
    {
        public const int KilisMapId = 181;
        public const int OsinNpcId = 44;
        public const int KilisBuffIconId = 15359; // 0x3BFF
        public const long SameMapZoneCooldownMs = 10_200L;

        private int prevMapId = -1;
        private int prevZoneId = -1;
        private long zoneCooldownUntilMs;
        private long emptyHopNotBeforeMs;
        private long lastEmptyScanReqAtMs;
        private long pendingEmptyScanAtMs;
        private long lastEmptySwitchSentAtMs;

        private long kilisAttemptStartMs;
        private long kilisLastActionMs;
        private long kilisBuySentAtMs;
        private long kilisFailUntilMs;
        private int kilisOpenTries;
        private bool movedForKilis;
        private int kilisLastAttemptLuong = -1;
        private int kilisLastAttemptLuongKhoa = -1;
        private int kilisFailLuong = -1;
        private int kilisFailLuongKhoa = -1;

        public bool HasPendingEmptyScan => pendingEmptyScanAtMs > 0;
        public bool IsBuyingKilis => kilisAttemptStartMs > 0;
        public void ClearFailBackoff() { kilisFailUntilMs = 0; kilisFailLuong = -1; kilisFailLuongKhoa = -1; }

        public static int NormalizeKilisMinutes(int minutes)
            => (minutes == 10 || minutes == 60 || minutes == 530) ? minutes : 0;

        public static int RequiredGemsForKilis(int minutes) => minutes switch
        {
            10 => 5,
            60 => 28,
            530 => 250,
            _ => 0
        };

        public static bool IsSingleZoneMap(int mapId)
            => mapId == 21 || mapId == 22 || mapId == 23 || mapId == 45 || mapId == 46 || mapId == 47
            || mapId == 48 || mapId == 50 || mapId == 111 || mapId == 154;

        private static string CompactText(string text)
            => string.IsNullOrWhiteSpace(text) ? "" : ModConfig.Fold(text).Replace(" ", "");

        public static int ParseZoneCooldownSec(string text, bool allowGenericWait = false)
        {
            if (string.IsNullOrWhiteSpace(text)) return 0;
            string c = CompactText(text);
            bool hasZoneHint = c.Contains("doikhu", StringComparison.Ordinal) || c.Contains("changezone", StringComparison.Ordinal);
            bool hasGenericWait = allowGenericWait && (c.Contains("vuilongcho", StringComparison.Ordinal) || c.Contains("haycho", StringComparison.Ordinal)) && c.Contains("giay", StringComparison.Ordinal);
            if (!hasZoneHint && !hasGenericWait)
                return 0;
            int val = 0;
            bool inNum = false;
            for (int i = 0; i < text.Length; i++)
            {
                char ch = text[i];
                if (ch >= '0' && ch <= '9')
                {
                    inNum = true;
                    val = System.Math.Min(120, val * 10 + (ch - '0'));
                }
                else if (inNum) break;
            }
            return inNum ? val : 0;
        }

        public static bool IsNotEnoughGemsMessage(string text)
        {
            if (string.IsNullOrWhiteSpace(text)) return false;
            string c = CompactText(text);
            return c.Contains("khongdungoc", StringComparison.Ordinal)
                || c.Contains("khongduhongngoc", StringComparison.Ordinal)
                || c.Contains("khongduluong", StringComparison.Ordinal)
                || c.Contains("hetngoc", StringComparison.Ordinal)
                || c.Contains("notenoughgem", StringComparison.Ordinal)
                || c.Contains("insufficientgem", StringComparison.Ordinal);
        }

        public static bool IsShopBlockedMessage(string text)
        {
            if (IsNotEnoughGemsMessage(text)) return true;
            if (string.IsNullOrWhiteSpace(text)) return false;
            string c = CompactText(text);
            return c.Contains("chucnangbaove", StringComparison.Ordinal)
                || c.Contains("baovetaikhoan", StringComparison.Ordinal)
                || c.Contains("batbaove", StringComparison.Ordinal)
                || c.Contains("accountprotect", StringComparison.Ordinal)
                || c.Contains("khongthemua", StringComparison.Ordinal);
        }

        public static (int index, bool isTierConfirm) MatchKilisMenuIndex(IList<string> captions, int minutes)
        {
            if (captions == null || captions.Count == 0) return (-1, false);
            int normMins = NormalizeKilisMinutes(minutes);
            if (normMins <= 0) return (-1, false);
            string tierVi = normMins + "phut";
            string tierEn = normMins + "min";

            for (int i = 0; i < captions.Count; i++)
            {
                string c = CompactText(captions[i]);
                if (c.Contains(tierVi, StringComparison.Ordinal) || c.Contains(tierEn, StringComparison.Ordinal))
                    return (i, true);
            }
            for (int i = 0; i < captions.Count; i++)
            {
                string c = CompactText(captions[i]);
                if (c.Contains("buahotro", StringComparison.Ordinal)
                    || c.Contains("amulet", StringComparison.Ordinal)
                    || c.Contains("supportcharm", StringComparison.Ordinal)
                    || c.Contains("supportbuff", StringComparison.Ordinal))
                    return (i, false);
            }
            return (-1, false);
        }

        public static int PickEmptyHopZone(
            int[] zones, int[] numPlayer, int[] maxPlayer, int currentZone,
            Func<int, bool> isBlacklisted, HashSet<int> avoidZones, int maxPlayers, int rngSeed)
        {
            if (zones == null || numPlayer == null) return -1;
            int len = System.Math.Min(zones.Length, numPlayer.Length);
            var zeros = new List<int>(16);
            int minUnderCap = int.MaxValue;
            int minPreferred = int.MaxValue;

            for (int i = 0; i < len; i++)
            {
                int z = zones[i];
                if (z < 0 || z == currentZone) continue;
                if (isBlacklisted != null && isBlacklisted(z)) continue;
                if (avoidZones != null && avoidZones.Contains(z)) continue;
                int pl = numPlayer[i];
                int cap = (maxPlayer != null && i < maxPlayer.Length && maxPlayer[i] > 0) ? maxPlayer[i] : 15;
                if (pl >= cap) continue;
                if (pl == 0)
                {
                    zeros.Add(z);
                }
                else
                {
                    if (pl < minUnderCap) minUnderCap = pl;
                    if (maxPlayers > 0 && pl < maxPlayers && pl < minPreferred) minPreferred = pl;
                }
            }

            if (zeros.Count > 0)
            {
                var nonZero = zeros.FindAll(z => z > 0);
                var pool = nonZero.Count > 0 ? nonZero : zeros;
                return pool[(int)((uint)rngSeed % (uint)pool.Count)];
            }

            int targetPl = minPreferred < int.MaxValue ? minPreferred : minUnderCap;
            if (targetPl == int.MaxValue) return -1;

            var least = new List<int>(16);
            for (int i = 0; i < len; i++)
            {
                int z = zones[i];
                if (z < 0 || z == currentZone) continue;
                if (isBlacklisted != null && isBlacklisted(z)) continue;
                if (avoidZones != null && avoidZones.Contains(z)) continue;
                int pl = numPlayer[i];
                int cap = (maxPlayer != null && i < maxPlayer.Length && maxPlayer[i] > 0) ? maxPlayer[i] : 15;
                if (pl >= cap || pl != targetPl) continue;
                least.Add(z);
            }
            if (least.Count == 0) return -1;
            var leastNonZero = least.FindAll(z => z > 0);
            var leastPool = leastNonZero.Count > 0 ? leastNonZero : least;
            return leastPool[(int)((uint)rngSeed % (uint)leastPool.Count)];
        }

        public void ResetSession()
        {
            prevMapId = -1;
            prevZoneId = -1;
            zoneCooldownUntilMs = 0;
            emptyHopNotBeforeMs = 0;
            lastEmptyScanReqAtMs = 0;
            pendingEmptyScanAtMs = 0;
            lastEmptySwitchSentAtMs = 0;
            ResetKilisAttempt();
            kilisFailUntilMs = 0;
            movedForKilis = false;
            kilisLastAttemptLuong = -1;
            kilisLastAttemptLuongKhoa = -1;
            kilisFailLuong = -1;
            kilisFailLuongKhoa = -1;
        }

        public void OnMapLoaded(int mapId, int zoneId, long nowMs)
        {
            // Chuẩn Mod PC: không ép cứng chờ 10.2s mù sau khi vào khu — chỉ ổn định 600ms, cooldown thật lấy trực tiếp từ phản hồi server.
            if (prevMapId == mapId && prevZoneId >= 0 && zoneId >= 0 && prevZoneId != zoneId)
                emptyHopNotBeforeMs = System.Math.Max(emptyHopNotBeforeMs, nowMs + 600L);
            prevMapId = mapId;
            prevZoneId = zoneId;
            pendingEmptyScanAtMs = 0;
            ResetKilisAttempt();
        }

        public void OnServerText(string text, long nowMs)
        {
            bool recentZoneAttempt = pendingEmptyScanAtMs > 0 || (lastEmptySwitchSentAtMs > 0 && nowMs - lastEmptySwitchSentAtMs < 3000L);
            int secs = ParseZoneCooldownSec(text, recentZoneAttempt);
            if (secs > 0)
            {
                long until = nowMs + secs * 1000L + 350L;
                if (until > zoneCooldownUntilMs) zoneCooldownUntilMs = until;
                if (until > emptyHopNotBeforeMs) emptyHopNotBeforeMs = until;
                pendingEmptyScanAtMs = 0;
            }
            if (kilisAttemptStartMs > 0 && IsShopBlockedMessage(text))
            {
                ResetKilisAttempt();
                GameOps.CloseMenu();
                kilisFailLuong = kilisLastAttemptLuong;
                kilisFailLuongKhoa = kilisLastAttemptLuongKhoa;
                kilisFailUntilMs = nowMs + UpSmProShopAndBag.GemFailBackoffMs;
            }
        }

        private void ResetKilisAttempt()
        {
            kilisAttemptStartMs = 0;
            kilisLastActionMs = 0;
            kilisBuySentAtMs = 0;
            kilisOpenTries = 0;
        }

        public bool TryStepKilisAmulet(Char me, UpSmProConfig cfg, long lastMapLoadAtMs, long nowMs, out string statusText)
        {
            statusText = "";
            int mins = NormalizeKilisMinutes(cfg?.KilisAmuletMinutes ?? 0);
            if (me == null || mins <= 0 || TileMap.mapID != KilisMapId)
            {
                ResetKilisAttempt();
                return false;
            }
            if (UpSmProShopAndBag.HasActiveItemTimeIcon(KilisBuffIconId))
            {
                ResetKilisAttempt();
                return false;
            }
            if (lastMapLoadAtMs <= 0 || nowMs - lastMapLoadAtMs < 1000L)
                return false;
            if (kilisFailLuong >= 0 && (me.luong > kilisFailLuong || me.luongKhoa > kilisFailLuongKhoa))
            {
                kilisFailLuong = -1;
                kilisFailLuongKhoa = -1;
                kilisFailUntilMs = 0;
            }
            if (nowMs < kilisFailUntilMs)
                return false;

            int needGems = RequiredGemsForKilis(mins);
            if (UpSmProShopAndBag.TotalGems(me) < needGems)
            {
                ResetKilisAttempt();
                kilisFailLuong = me.luong;
                kilisFailLuongKhoa = me.luongKhoa;
                kilisFailUntilMs = nowMs + UpSmProShopAndBag.GemFailBackoffMs;
                return false;
            }
            kilisLastAttemptLuong = me.luong;
            kilisLastAttemptLuongKhoa = me.luongKhoa;
            if (kilisAttemptStartMs == 0) kilisAttemptStartMs = nowMs;
            if (nowMs - kilisAttemptStartMs >= 25_000L)
            {
                ResetKilisAttempt();
                kilisFailUntilMs = nowMs + 30_000L;
                return false;
            }

            statusText = $"Mua Bùa Kilis ({mins}p)";
            if (kilisBuySentAtMs > 0)
            {
                if (nowMs - kilisBuySentAtMs < 2500L) return true;
                ResetKilisAttempt();
                kilisFailLuong = me.luong;
                kilisFailLuongKhoa = me.luongKhoa;
                kilisFailUntilMs = nowMs + UpSmProShopAndBag.GemFailBackoffMs;
                return false;
            }

            if (GameCanvas.menu != null && GameCanvas.menu.showMenu && GameCanvas.menu.menuItems != null)
            {
                if (nowMs - kilisLastActionMs < 650L) return true;
                var caps = new List<string>(GameCanvas.menu.menuItems.size());
                for (int i = 0; i < GameCanvas.menu.menuItems.size(); i++)
                    caps.Add(GameOps.GetCommandText(GameCanvas.menu.menuItems.elementAt(i) as Command));
                (int idx, bool isTier) = MatchKilisMenuIndex(caps, mins);
                if (idx >= 0)
                {
                    if (GameOps.SelectMenuIndex(idx))
                    {
                        kilisLastActionMs = nowMs;
                        if (isTier) kilisBuySentAtMs = nowMs;
                    }
                    return true;
                }
                GameOps.CloseMenu();
                kilisLastActionMs = nowMs;
                return true;
            }

            Npc osin = GameOps.FindNpc(OsinNpcId);
            if (osin == null)
            {
                ResetKilisAttempt();
                kilisFailUntilMs = nowMs + 30_000L;
                return false;
            }
            if (kilisOpenTries < 2)
            {
                if (nowMs - kilisLastActionMs < 650L) return true;
                if (ActionGate.TryPass(ActionChannel.Npc))
                {
                    UpSmProShopAndBag.DismissBlockingPopups();
                    me.npcFocus = osin;
                    kilisOpenTries++;
                    kilisLastActionMs = nowMs;
                    Service.gI().openMenu(OsinNpcId);
                }
                return true;
            }
            if (System.Math.Abs(me.cx - osin.cx) > 55)
            {
                long walkGap = !movedForKilis ? 650L : 260L;
                if (nowMs - kilisLastActionMs < walkGap) return true;
                movedForKilis = true;
                kilisLastActionMs = nowMs;
                GameOps.TeleportTo(osin.cx, osin.cy, snapFloor: true, maxHopPx: 96);
                return true;
            }
            if (nowMs - kilisLastActionMs < 650L) return true;
            if (ActionGate.TryPass(ActionChannel.Npc))
            {
                me.npcFocus = osin;
                kilisLastActionMs = nowMs;
                Service.gI().openMenu(OsinNpcId);
            }
            return true;
        }

        private static bool HasMatchingMobTemplateInMap(UpSmProConfig cfg)
        {
            if (GameScr.vMob == null) return false;
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                if (GameScr.vMob.elementAt(i) is Mob m && UpSmProCombatHelper.MatchesMobFilterIgnoreAlive(m, cfg))
                    return true;
            }
            return false;
        }

        /// <summary>Chuẩn Mod PC (GameScr.cs:7414-7455): nhận gói 29 đổi ngay sang khu trống ngẫu nhiên, ẩn bảng khu, 0 trễ tick.</summary>
        public bool OnZoneListReceivedImmediate(
            Char me, UpSmProConfig cfg, UpSmProBossRadar radar, int desiredZone,
            bool isCharging, bool hasAliveMob, long nowMs, out int switchedZoneId)
        {
            switchedZoneId = -1;
            if (pendingEmptyScanAtMs <= 0) return false;
            pendingEmptyScanAtMs = 0;
            if (me == null || cfg == null || !cfg.SwitchZoneWhenEmpty || cfg.LockZone || desiredZone >= 0) return false;
            if (isCharging || hasAliveMob || TileMap.isOfflineMap() || IsSingleZoneMap(TileMap.mapID)) return false;
            if (nowMs < System.Math.Max(zoneCooldownUntilMs, emptyHopNotBeforeMs)) return false;

            GameScr gs = GameScr.gI();
            int seed = Environment.TickCount ^ (me.charID * 31) ^ (TileMap.zoneID * 17);
            int picked = PickEmptyHopZone(
                gs?.zones, gs?.numPlayer, gs?.maxPlayer, TileMap.zoneID,
                z => radar != null && radar.IsZoneBlacklisted(TileMap.mapID, z, nowMs),
                cfg.AvoidFarmZones, cfg.MaxPlayersZone, seed);
            if (picked < 0)
            {
                // Fallback -1 khớp Mod PC GameScr.cs:7435 (nếu mọi khu đều kín hoặc chỉ 1 khu)
                if (gs?.zones == null || gs.zones.Length <= 1)
                {
                    emptyHopNotBeforeMs = nowMs + 4000L;
                    return false;
                }
                picked = -1;
            }
            Service.gI().requestChangeZone(picked, -1);
            lastEmptySwitchSentAtMs = nowMs;
            emptyHopNotBeforeMs = nowMs + 1200L;
            switchedZoneId = picked;
            return true;
        }

        /// <summary>Chỉ gọi khi validMobs.Count == 0: chuẩn Mod PC gửi mở DS khu mỗi 1s (tôn trọng cooldown thật của server).</summary>
        public bool TryStepEmptyZoneSwitch(
            Char me, UpSmProConfig cfg, UpSmProBossRadar radar, int desiredZone, bool justPickedLoot,
            long lastMapLoadAtMs, long nowMs, out string statusText)
        {
            statusText = "";
            if (me == null || cfg == null || !cfg.SwitchZoneWhenEmpty || cfg.LockZone || desiredZone >= 0) return false;
            if (TileMap.isOfflineMap() || IsSingleZoneMap(TileMap.mapID)) return false;
            if (!HasMatchingMobTemplateInMap(cfg)) return false;
            if (lastMapLoadAtMs > 0 && nowMs - lastMapLoadAtMs < 600L) return false;
            if (justPickedLoot) return false;

            long waitUntil = System.Math.Max(zoneCooldownUntilMs, emptyHopNotBeforeMs);
            if (nowMs < waitUntil)
            {
                long remainSec = System.Math.Max(1L, (waitUntil - nowMs + 999L) / 1000L);
                statusText = $"Hết quái · chờ đổi khu ({remainSec}s)";
                return false;
            }

            if (nowMs - lastEmptyScanReqAtMs >= 1000L && GameOps.RequestZoneList())
            {
                lastEmptyScanReqAtMs = nowMs;
                pendingEmptyScanAtMs = nowMs;
                statusText = "Hết quái · đổi khu trống...";
                return true;
            }
            return false;
        }
    }
}
