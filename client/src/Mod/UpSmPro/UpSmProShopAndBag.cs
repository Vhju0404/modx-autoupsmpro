using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    public enum BagShopTask
    {
        None = 0,
        BuyTdlt = 1,
        BuyCharm = 2,
        BuyGoldBar = 3,
        StoreHomeChest = 4,
        SellTrash = 5
    }

    /// <summary>
    /// Quản lý trọn bộ tiện ích game thủ:
    /// - Ăn Nho xanh/tím (212/211), Thu hoạch cây đậu ở nhà, Xin đậu bang
    /// - Mua TĐLT (521) & Thỏi Vàng (457) tại Santa (Map 5 NPC 39)
    /// - Mua Bùa tại Bà Hạt Mít (42+gender NPC 21: 1h / 8h / 1m)
    /// - Cất đồ SKH & >= N sao vào Rương Nhà (Service.getItem(1, idx))
    /// - Bán rác nhanh (Service.saleItem) & Cộng Tiềm Năng tự động (upPotential 100/10/1).
    /// </summary>
    public sealed class UpSmProShopAndBag
    {
        public const int SantaMapId = 5;
        public const int SantaNpcId = 39;
        public const int BaHatMitNpcId = 21;
        public const long GemFailBackoffMs = 1_800_000L; // 30 phút (tự mở sớm ngay khi luong/luongKhoa tăng)

        private long lastGrapeAtMs;
        private long lastClanAskAtMs;
        private long lastHarvestAtMs;
        private long lastPotentialAtMs;
        private long lastShopActionAtMs;
        private long lastCharmBoughtAtMs;
        private long charmAttemptStartAtMs;
        private long charmBlockedUntilMs;
        private long lastTdltUseAtMs;
        private long lastTdltBuySentAtMs;
        private long tdltAttemptStartAtMs;
        private long tdltRetryAfterMs;
        private int tdltFailLuong = -1;
        private int tdltFailLuongKhoa = -1;
        private long lastFusionUseAtMs;
        private long lastDropAtMs;
        private int pendingDropSlot = -1;
        private long pendingDropSentAtMs;
        private long lastAutoUseGlobalAtMs;
        private readonly Dictionary<int, long> lastUseItemAtMs = new Dictionary<int, long>();
        private readonly HashSet<int> knownBuffIconItems = new HashSet<int>();
        private int charmCursor;
        private bool shopOpened;
        private int sellPendingIdx = -1;

        public static void CloseShopPanels()
        {
            if (GameCanvas.panel != null && GameCanvas.panel.isShow)
                GameCanvas.panel.hideNow();
            if (GameCanvas.panel2 != null && GameCanvas.panel2.isShow)
                GameCanvas.panel2.hideNow();
        }

        public static void DismissBlockingPopups()
        {
            if (ChatPopup.serverChatPopUp != null)
            {
                ChatPopup.serverChatPopUp.perform(1001, null);
                return;
            }
            if (ChatPopup.currChatPopup != null
                && !ChatPopup.currChatPopup.isShopDetail
                && ChatPopup.performDelay <= 0
                && ChatPopup.currChatPopup.cmdMsg1 == null
                && ChatPopup.currChatPopup.cmdMsg2 == null
                && (GameCanvas.menu == null || !GameCanvas.menu.showMenu))
            {
                if (ChatPopup.currChatPopup.cmdNextLine != null)
                    ChatPopup.currChatPopup.cmdNextLine.performAction();
                else
                {
                    ChatPopup.currChatPopup = null;
                    Char.chatPopup = null;
                    GameScr.info1.isUpdate = true;
                    Char.isLockKey = false;
                }
                return;
            }
            if (GameCanvas.currentDialog is MsgDlg msg && msg.center != null && msg.left == null && msg.right == null)
                GameCanvas.endDlg();
        }

        public static int FindCharmMenuIndex(IList<string> captions, string duration)
        {
            if (captions == null || captions.Count == 0) return -1;
            string dur = (duration ?? "1h").Trim().ToLowerInvariant();
            string[] durKeys = dur == "8h"
                ? new[] { "8gio", "8h" }
                : (dur == "1m" ? new[] { "1thang", "30ngay" } : new[] { "1gio", "1h" });

            for (int i = 0; i < captions.Count; i++)
            {
                string c = string.IsNullOrWhiteSpace(captions[i]) ? "" : ModConfig.Fold(captions[i]).Replace(" ", "");
                if (!c.Contains("bua", StringComparison.Ordinal)) continue;
                if (c.Contains("thuong", StringComparison.Ordinal)
                    || c.Contains("ngaunhien", StringComparison.Ordinal)
                    || c.Contains("mienphi", StringComparison.Ordinal)
                    || c.Contains("free", StringComparison.Ordinal)
                    || c.Contains("random", StringComparison.Ordinal))
                    continue;
                for (int k = 0; k < durKeys.Length; k++)
                    if (c.Contains(durKeys[k], StringComparison.Ordinal))
                        return i;
            }
            for (int i = 0; i < captions.Count; i++)
            {
                string c = string.IsNullOrWhiteSpace(captions[i]) ? "" : ModConfig.Fold(captions[i]).Replace(" ", "");
                if (c.Contains("cuahangbua", StringComparison.Ordinal) || (c.Contains("cuahang", StringComparison.Ordinal) && c.Contains("bua", StringComparison.Ordinal)))
                    return i;
            }
            return -1;
        }

        public void ResetShopState(bool hidePanels = false)
        {
            shopOpened = false;
            sellPendingIdx = -1;
            pendingDropSlot = -1;
            lastTdltBuySentAtMs = 0;
            tdltAttemptStartAtMs = 0;
            charmAttemptStartAtMs = 0;
            charmCursor = 0;
            if (hidePanels)
            {
                CloseShopPanels();
                GameOps.CloseMenu();
            }
        }

        public static sbyte ResolveShopBuyType(Char me, int itemId, sbyte fallbackType)
        {
            Item[][] shop = me?.arrItemShop;
            if (shop != null)
            {
                for (int t = 0; t < shop.Length; t++)
                {
                    Item[] tab = shop[t];
                    if (tab == null) continue;
                    for (int i = 0; i < tab.Length; i++)
                    {
                        Item it = tab[i];
                        if (it?.template == null || it.template.id != itemId) continue;
                        if (it.isBuySpec || it.buySpec > 0) return 3;
                        if (fallbackType == 0)
                        {
                            if (it.buyCoin > 0) return 0;
                            if (it.buyGold > 0) return 1;
                        }
                        else
                        {
                            if (it.buyGold > 0) return 1;
                            if (it.buyCoin > 0) return 0;
                        }
                        return fallbackType;
                    }
                }
            }
            return fallbackType;
        }

        public static int TotalGems(Char me)
            => me == null ? 0 : System.Math.Max(0, me.luong) + System.Math.Max(0, me.luongKhoa);

        public static bool IsTdltItemId(int itemId)
            => itemId == UpSmProConfig.ItemTdlt || itemId == UpSmProConfig.ItemTdlt2 || itemId == UpSmProConfig.ItemTdlt3;

        public static int FindAnyTdltBagIndex(int preferredId)
        {
            if (preferredId > 0)
            {
                int pref = GameOps.FindBagIndexByTemplate(preferredId);
                if (pref >= 0) return pref;
            }
            int[] fallbacks = { UpSmProConfig.ItemTdlt, UpSmProConfig.ItemTdlt2, UpSmProConfig.ItemTdlt3 };
            for (int i = 0; i < fallbacks.Length; i++)
            {
                if (fallbacks[i] == preferredId) continue;
                int idx = GameOps.FindBagIndexByTemplate(fallbacks[i]);
                if (idx >= 0) return idx;
            }
            return -1;
        }

        private void LatchTdltGemFail(Char me, long nowMs, long backoffMs)
        {
            tdltRetryAfterMs = nowMs + backoffMs;
            if (me != null) { tdltFailLuong = me.luong; tdltFailLuongKhoa = me.luongKhoa; }
        }

        public void ClearTdltFailBackoff()
        {
            tdltRetryAfterMs = 0;
            tdltFailLuong = -1;
            tdltFailLuongKhoa = -1;
        }

        public void ClearCharmBackoff()
        {
            charmBlockedUntilMs = 0;
            lastCharmBoughtAtMs = 0;
        }

        public void OnServerText(string text, long nowMs)
        {
            if (!UpSmProKilisZone.IsShopBlockedMessage(text)) return;
            if (tdltAttemptStartAtMs > 0)
            {
                LatchTdltGemFail(GameOps.Me, nowMs, GemFailBackoffMs);
                ResetShopState(hidePanels: true);
            }
            if (charmAttemptStartAtMs > 0)
            {
                charmBlockedUntilMs = nowMs + GemFailBackoffMs;
                lastCharmBoughtAtMs = nowMs;
                ResetShopState(hidePanels: true);
            }
        }

        public bool HandleItemRequest(sbyte itemAction, sbyte where, sbyte index, UpSmProConfig cfg, long nowMs)
        {
            if (cfg == null || !cfg.AutoDropItems || where != 1 || (itemAction != 0 && itemAction != 1)
                || pendingDropSlot != index || nowMs - pendingDropSentAtMs > 4000L)
                return false;
            if (!IsBagSlotAllowedToDrop(GameOps.Me, index, cfg))
            {
                pendingDropSlot = -1;
                return false;
            }
            pendingDropSlot = -1;
            lastDropAtMs = nowMs;
            Service.gI().useItem((sbyte)(itemAction != 0 ? 2 : 3), where, index, -1);
            return true;
        }

        public void OnShopReceived() => shopOpened = true;

        public static int BaHatMitMapForGender(int gender) => 42 + System.Math.Clamp(gender, 0, 2);

        public static (int statType, int batch)? DecideNextPotentialUpgrade(
            string mode, long tiemNang, long hpGoc, long mpGoc, long damGoc,
            long targetHp, long targetKi, long targetSd)
        {
            if (tiemNang < 50_000L) return null;
            int stat = 2; // 0=HP, 1=MP, 2=SD
            switch ((mode ?? "balanced").ToLowerInvariant())
            {
                case "sd_first":
                    stat = 2;
                    break;
                case "hp_ki_first":
                    stat = hpGoc <= mpGoc ? 0 : 1;
                    break;
                case "custom":
                    if (targetSd > 0 && damGoc < targetSd) stat = 2;
                    else if (targetHp > 0 && hpGoc < targetHp) stat = 0;
                    else if (targetKi > 0 && mpGoc < targetKi) stat = 1;
                    else return null;
                    break;
                default: // balanced
                    if (hpGoc < damGoc * 20) stat = 0;
                    else if (mpGoc < damGoc * 20) stat = 1;
                    else stat = 2;
                    break;
            }
            int batch = tiemNang >= 50_000_000L ? 100 : (tiemNang >= 2_000_000L ? 10 : 1);
            return (stat, batch);
        }

        public void TickPassiveUtilities(Char me, UpSmProConfig cfg, long lastMapLoadAtMs, long nowMs)
        {
            if (me == null || GameOps.IsDead) return;

            // 1. Ăn Nho khi thể lực thấp
            if (cfg.AutoEatGrape && me.cMaxStamina > 0 && nowMs - lastGrapeAtMs >= 3000L)
            {
                int pct = me.cStamina * 100 / me.cMaxStamina;
                if (pct <= cfg.EatGrapeStaminaPct)
                {
                    int idx = PickGrapeBagIndex(cfg.GrapePreference);
                    if (idx >= 0 && GameOps.UseBagItem(idx))
                        lastGrapeAtMs = nowMs;
                }
            }

            // 2. Xin đậu bang khi hết đậu trong túi (5 phút/lần)
            if (cfg.AutoAskClanBean && me.clan != null && !GameOps.HasBeanInBag() && nowMs - lastClanAskAtMs >= 305_000L)
            {
                if (ActionGate.TryPass(ActionChannel.Npc))
                {
                    lastClanAskAtMs = nowMs;
                    Service.gI().clanMessage(1, "", -1);
                }
            }

            // 3. Thu hoạch cây đậu nếu đang ở nhà
            if (cfg.AutoHarvestPea && TileMap.mapID == UpSmProGoback.HomeMapForGender(me.cgender)
                && GameScr.gI().magicTree != null && GameScr.gI().magicTree.currPeas > 0
                && nowMs - lastHarvestAtMs >= 2500L)
            {
                if (ActionGate.TryPass(ActionChannel.Npc))
                {
                    lastHarvestAtMs = nowMs;
                    Service.gI().magicTree(1);
                }
            }

            // 4. Tự động cộng Tiềm Năng (100/10/1)
            if (cfg.AutoUpPotential && nowMs - lastPotentialAtMs >= 1600L)
            {
                var up = DecideNextPotentialUpgrade(cfg.PotentialMode, me.cTiemNang, me.cHPGoc, me.cMPGoc, me.cDamGoc,
                    cfg.TargetHp, cfg.TargetKi, cfg.TargetSd);
                if (up.HasValue && ActionGate.TryPass(ActionChannel.Item))
                {
                    lastPotentialAtMs = nowMs;
                    Service.gI().upPotential(up.Value.statType, up.Value.batch);
                }
            }

            // 5. Auto Hợp Thể Bông Tai Porata (1884 -> 921 -> 454): chỉ bấm khi !isNhapThe && !isFusion + cooldown >= 13s
            if (cfg.AutoFusionPorata && !me.isNhapThe && !me.isFusion
                && lastMapLoadAtMs > 0 && nowMs - lastMapLoadAtMs >= 1500L
                && (lastFusionUseAtMs == 0L || nowMs - lastFusionUseAtMs >= 13_000L))
            {
                int pIdx = PickPorataBagIndex();
                if (pIdx >= 0 && GameOps.UseBagItem(pIdx))
                    lastFusionUseAtMs = nowMs;
            }

            // 6. Auto Vứt Item theo ID ngay tại bãi (cmd=-43 bước 1 xin vứt -> HandleItemRequest tự xác nhận)
            if (pendingDropSlot >= 0 && nowMs - pendingDropSentAtMs > 4000L)
                pendingDropSlot = -1;
            if (cfg.AutoDropItems && cfg.DropItemIds != null && cfg.DropItemIds.Count > 0
                && pendingDropSlot < 0 && nowMs - lastDropAtMs >= 750L)
            {
                int dIdx = FindDroppableBagIndex(me, cfg);
                if (dIdx >= 0 && ActionGate.TryPass(ActionChannel.Item))
                {
                    pendingDropSlot = dIdx;
                    pendingDropSentAtMs = nowMs;
                    lastDropAtMs = nowMs;
                    Service.gI().useItem(1, 1, (sbyte)dIdx, -1);
                }
            }

            // 7. Auto Sử Dụng Item theo ID (nhận biết icon buff trong Char.vItemTime + chu kỳ dự phòng)
            if (cfg.AutoUseItems && cfg.UseItemIds != null && cfg.UseItemIds.Count > 0
                && lastMapLoadAtMs > 0 && nowMs - lastMapLoadAtMs >= 1500L
                && (lastAutoUseGlobalAtMs == 0L || nowMs - lastAutoUseGlobalAtMs >= 850L))
            {
                long intervalMs = System.Math.Clamp(cfg.UseItemIntervalSec, 5, 7200) * 1000L;
                for (int i = 0; i < cfg.UseItemIds.Count; i++)
                {
                    int tplId = cfg.UseItemIds[i];
                    if (IsPorataId(tplId)) continue;
                    int idx = GameOps.FindBagIndexByTemplate(tplId);
                    if (idx < 0 || me.arrItemBag == null || idx >= me.arrItemBag.Length) continue;
                    Item bagIt = me.arrItemBag[idx];
                    int iconId = bagIt?.template != null ? bagIt.template.iconID : -1;
                    if (iconId > 0 && HasActiveItemTimeIcon(iconId))
                    {
                        knownBuffIconItems.Add(tplId);
                        continue;
                    }
                    long lastUsed = lastUseItemAtMs.TryGetValue(tplId, out long lu) ? lu : 0L;
                    bool knownBuff = knownBuffIconItems.Contains(tplId);
                    bool due = lastUsed == 0L
                        || (knownBuff ? (nowMs - lastUsed >= 15_000L) : (nowMs - lastUsed >= intervalMs));
                    if (due && GameOps.UseBagItem(idx))
                    {
                        lastUseItemAtMs[tplId] = nowMs;
                        lastAutoUseGlobalAtMs = nowMs;
                        break;
                    }
                }
            }
        }

        public BagShopTask DetectPendingTask(Char me, UpSmProConfig cfg, bool tdltActive, long nowMs)
        {
            if (me == null) return BagShopTask.None;

            // Dùng TĐLT có sẵn trong túi (tôn trọng UseTdltIfHave, hỗ trợ đủ 521/1523/1524, giãn 2.5s chống cắn trùng)
            if (cfg.TrainMode == "tdlt" && !tdltActive)
            {
                if (tdltFailLuong >= 0 && (me.luong > tdltFailLuong || me.luongKhoa > tdltFailLuongKhoa))
                    ClearTdltFailBackoff();
                if (nowMs - lastTdltUseAtMs < 2500L) return BagShopTask.None;
                int idx = FindAnyTdltBagIndex(cfg.TdltItemId);
                if (idx >= 0)
                {
                    if (cfg.UseTdltIfHave && GameOps.UseBagItem(idx)) lastTdltUseAtMs = nowMs;
                    return BagShopTask.None;
                }
                if (cfg.AutoBuyTdlt && nowMs >= tdltRetryAfterMs && TotalGems(me) >= 1 && GameOps.FreeBagSlots() > 0)
                    return BagShopTask.BuyTdlt;
            }

            if (cfg.AutoBuyGoldBar && me.xu >= cfg.GoldBarThreshold && GameOps.FreeBagSlots() > 0)
                return BagShopTask.BuyGoldBar;

            if (cfg.AutoBuyCharm && cfg.CharmItemIds != null && cfg.CharmItemIds.Count > 0
                && nowMs >= charmBlockedUntilMs
                && (me.luong >= 2 || me.luongKhoa >= 2)
                && (lastCharmBoughtAtMs == 0L || nowMs - lastCharmBoughtAtMs >= 3_500_000L))
                return BagShopTask.BuyCharm;

            if (cfg.AutoStoreHouse && GameOps.FreeBagSlots() <= 2 && FindStorableBagIndex(me, cfg) >= 0)
                return BagShopTask.StoreHomeChest;

            if (cfg.AutoSellTrash && GameOps.FreeBagSlots() <= 2 && FindTrashBagIndex(me, cfg) >= 0)
                return BagShopTask.SellTrash;

            return BagShopTask.None;
        }

        public bool StepTask(BagShopTask task, Char me, UpSmProConfig cfg, long nowMs, out string statusText)
        {
            statusText = "";
            if (me == null || task == BagShopTask.None) return true;

            switch (task)
            {
                case BagShopTask.BuyTdlt:
                    return StepBuyAtSanta(me, cfg.TdltItemId, "Mua TĐLT", nowMs, out statusText);

                case BagShopTask.BuyGoldBar:
                    if (me.xu < cfg.GoldBarThreshold) { ResetShopState(hidePanels: true); return true; }
                    return StepBuyAtSanta(me, UpSmProConfig.ItemGoldBar, "Mua Thỏi Vàng", nowMs, out statusText);

                case BagShopTask.BuyCharm:
                    return StepBuyCharmAtBaHatMit(me, cfg, nowMs, out statusText);

                case BagShopTask.StoreHomeChest:
                    return StepStoreHomeChest(me, cfg, nowMs, out statusText);

                case BagShopTask.SellTrash:
                    return StepSellTrashAtSanta(me, cfg, nowMs, out statusText);

                default:
                    return true;
            }
        }

        private bool StepBuyAtSanta(Char me, int itemId, string label, long nowMs, out string statusText)
        {
            statusText = label;
            bool isTdlt = IsTdltItemId(itemId);
            if (isTdlt)
            {
                if (tdltRetryAfterMs > nowMs) { ResetShopState(hidePanels: true); return true; }
                int existing = FindAnyTdltBagIndex(itemId);
                if (existing >= 0)
                {
                    if (GameOps.UseBagItem(existing)) lastTdltUseAtMs = nowMs;
                    ClearTdltFailBackoff();
                    ResetShopState(hidePanels: true);
                    return true;
                }
                if (TotalGems(me) < 1 || GameOps.FreeBagSlots() <= 0)
                {
                    LatchTdltGemFail(me, nowMs, GemFailBackoffMs);
                    ResetShopState(hidePanels: true);
                    return true;
                }
            }
            if (TileMap.mapID != SantaMapId)
            {
                ResetShopState();
                MapRouter.Instance.GoTo(SantaMapId);
                return false;
            }
            if (isTdlt)
            {
                if (tdltAttemptStartAtMs == 0) tdltAttemptStartAtMs = nowMs;
                if (nowMs - tdltAttemptStartAtMs >= 25_000L)
                {
                    LatchTdltGemFail(me, nowMs, 60_000L);
                    ResetShopState(hidePanels: true);
                    return true;
                }
            }
            if (nowMs - lastShopActionAtMs < 650L) return false;

            if (shopOpened)
            {
                if (isTdlt)
                {
                    if (lastTdltBuySentAtMs > 0)
                    {
                        if (nowMs - lastTdltBuySentAtMs < 2500L) return false;
                        LatchTdltGemFail(me, nowMs, GemFailBackoffMs);
                        ResetShopState(hidePanels: true);
                        return true;
                    }
                    lastTdltBuySentAtMs = nowMs;
                }
                lastShopActionAtMs = nowMs;
                sbyte buyType = ResolveShopBuyType(me, itemId, isTdlt ? (sbyte)1 : (sbyte)0);
                Service.gI().buyItem(buyType, itemId, 0);
                return false;
            }

            if (GameCanvas.menu != null && GameCanvas.menu.showMenu)
            {
                lastShopActionAtMs = nowMs;
                if (!GameOps.SelectMenuContains("cua hang", "shop", "mua"))
                    GameOps.SelectMenuIndex(0);
                return false;
            }

            Npc santa = GameOps.FindNpc(SantaNpcId);
            if (santa != null && GameOps.ApproachAndOpenNpc(santa))
                lastShopActionAtMs = nowMs;
            return false;
        }

        private bool StepBuyCharmAtBaHatMit(Char me, UpSmProConfig cfg, long nowMs, out string statusText)
        {
            statusText = $"Mua Bùa ({cfg.CharmDuration})";
            if (charmBlockedUntilMs > nowMs) { ResetShopState(hidePanels: true); return true; }
            int map = BaHatMitMapForGender(me.cgender);
            if (TileMap.mapID != map)
            {
                ResetShopState();
                MapRouter.Instance.GoTo(map);
                return false;
            }
            if (charmAttemptStartAtMs == 0) charmAttemptStartAtMs = nowMs;
            if (nowMs - charmAttemptStartAtMs >= 25_000L)
            {
                lastCharmBoughtAtMs = nowMs;
                charmBlockedUntilMs = nowMs + 60_000L;
                ResetShopState(hidePanels: true);
                return true;
            }
            if (nowMs - lastShopActionAtMs < 650L) return false;

            if (shopOpened)
            {
                if (charmCursor >= cfg.CharmItemIds.Count)
                {
                    lastCharmBoughtAtMs = nowMs;
                    ResetShopState(hidePanels: true);
                    return true;
                }
                lastShopActionAtMs = nowMs;
                int cid = cfg.CharmItemIds[charmCursor];
                sbyte buyType = ResolveShopBuyType(me, cid, 1);
                Service.gI().buyItem(buyType, cid, 0);
                charmCursor++;
                return false;
            }

            if (GameCanvas.menu != null && GameCanvas.menu.showMenu && GameCanvas.menu.menuItems != null)
            {
                lastShopActionAtMs = nowMs;
                var caps = new List<string>(GameCanvas.menu.menuItems.size());
                for (int i = 0; i < GameCanvas.menu.menuItems.size(); i++)
                    caps.Add(GameOps.GetCommandText(GameCanvas.menu.menuItems.elementAt(i) as Command));
                int idx = FindCharmMenuIndex(caps, cfg.CharmDuration);
                if (idx >= 0) GameOps.SelectMenuIndex(idx);
                else GameOps.CloseMenu();
                return false;
            }

            Npc npc = GameOps.FindNpc(BaHatMitNpcId);
            if (npc != null && GameOps.ApproachAndOpenNpc(npc))
                lastShopActionAtMs = nowMs;
            return false;
        }

        private bool StepStoreHomeChest(Char me, UpSmProConfig cfg, long nowMs, out string statusText)
        {
            statusText = "Cất SKH/Sao vào Rương";
            int home = UpSmProGoback.HomeMapForGender(me.cgender);
            if (TileMap.mapID != home)
            {
                MapRouter.Instance.GoTo(home);
                return false;
            }
            int idx = FindStorableBagIndex(me, cfg);
            if (idx < 0) return true;
            if (nowMs - lastShopActionAtMs < 550L) return false;
            if (!ActionGate.TryPass(ActionChannel.Item)) return false;
            lastShopActionAtMs = nowMs;
            Service.gI().getItem(1, (sbyte)idx); // BAG_BOX = 1 (xác minh Panel.cs:266)
            return false;
        }

        private bool StepSellTrashAtSanta(Char me, UpSmProConfig cfg, long nowMs, out string statusText)
        {
            statusText = "Bán rác hành trang";
            if (TileMap.mapID != SantaMapId)
            {
                ResetShopState();
                MapRouter.Instance.GoTo(SantaMapId);
                return false;
            }
            if (nowMs - lastShopActionAtMs < 600L) return false;

            if (sellPendingIdx >= 0)
            {
                lastShopActionAtMs = nowMs;
                Service.gI().saleItem(1, 1, (short)sellPendingIdx);
                sellPendingIdx = -1;
                return false;
            }

            int idx = FindTrashBagIndex(me, cfg);
            if (idx < 0) { ResetShopState(hidePanels: true); return true; }

            if (shopOpened)
            {
                lastShopActionAtMs = nowMs;
                Service.gI().saleItem(0, 1, (short)idx);
                sellPendingIdx = idx;
                return false;
            }

            if (GameCanvas.menu != null && GameCanvas.menu.showMenu)
            {
                lastShopActionAtMs = nowMs;
                if (!GameOps.SelectMenuContains("cua hang", "shop"))
                    GameOps.SelectMenuIndex(0);
                return false;
            }
            Npc santa = GameOps.FindNpc(SantaNpcId);
            if (santa != null && GameOps.ApproachAndOpenNpc(santa))
                lastShopActionAtMs = nowMs;
            return false;
        }

        public static int FindStorableBagIndex(Char me, UpSmProConfig cfg)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return -1;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                bool isSkh = cfg.KeepAllSkh && GameOps.IsSkhItem(it);
                bool isStar = cfg.MinKeepStars > 0 && UpSmProCombatHelper.GetItemStarCount(it) >= cfg.MinKeepStars;
                if (isSkh || isStar) return i;
            }
            return -1;
        }

        public static bool IsPorataId(int tplId)
            => tplId == UpSmProConfig.ItemPorata1 || tplId == UpSmProConfig.ItemPorata2 || tplId == UpSmProConfig.ItemPorata3;

        public static bool IsProtectedDropItem(int tplId, int itemType)
        {
            if (itemType == 6) return true; // Đậu thần
            return tplId == UpSmProConfig.ItemPorata1
                || tplId == UpSmProConfig.ItemPorata2
                || tplId == UpSmProConfig.ItemPorata3
                || tplId == UpSmProConfig.ItemGoldBar
                || IsTdltItemId(tplId)
                || tplId == UpSmProConfig.ItemNhoTim
                || tplId == UpSmProConfig.ItemNhoXanh
                || tplId == 193
                || tplId == 194;
        }

        public static int PickPorataBagIndex()
        {
            int p3 = GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemPorata3);
            if (p3 >= 0) return p3;
            int p2 = GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemPorata2);
            if (p2 >= 0) return p2;
            return GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemPorata1);
        }

        public static bool HasActiveItemTimeIcon(int iconId)
        {
            if (iconId <= 0 || Char.vItemTime == null) return false;
            for (int i = 0; i < Char.vItemTime.size(); i++)
            {
                if (Char.vItemTime.elementAt(i) is ItemTime it && it.idIcon == iconId)
                    return true;
            }
            return false;
        }

        public static bool IsBagSlotAllowedToDrop(Char me, int slotIdx, UpSmProConfig cfg)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null || slotIdx < 0 || slotIdx >= bag.Length || cfg?.DropItemIds == null || cfg.DropItemIds.Count == 0)
                return false;
            Item it = bag[slotIdx];
            if (it?.template == null || it.quantity <= 0) return false;
            int tplId = it.template.id;
            if (!cfg.DropItemIds.Contains(tplId)) return false;
            int type = it.template.type;
            if (IsProtectedDropItem(tplId, type)) return false;
            if (GameOps.IsSkhItem(it)) return false;
            if (type >= 0 && type <= 4 && UpSmProCombatHelper.GetItemStarCount(it) >= cfg.MinKeepStars) return false;
            return true;
        }

        public static int FindDroppableBagIndex(Char me, UpSmProConfig cfg)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null || cfg?.DropItemIds == null || cfg.DropItemIds.Count == 0) return -1;
            for (int i = 0; i < bag.Length; i++)
            {
                if (IsBagSlotAllowedToDrop(me, i, cfg)) return i;
            }
            return -1;
        }

        public static int FindTrashBagIndex(Char me, UpSmProConfig cfg)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return -1;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                int type = it.template.type;
                // Chỉ bán trang bị trắng/thường (type 0..4), tuyệt đối không bán SKH, đồ >= MinKeepStars, Thỏi vàng, TĐLT, Đậu, Nho, Capsule
                if (type < 0 || type > 4) continue;
                if (GameOps.IsSkhItem(it)) continue;
                if (UpSmProCombatHelper.GetItemStarCount(it) >= cfg.MinKeepStars) continue;
                return i;
            }
            return -1;
        }

        private static int PickGrapeBagIndex(string pref)
        {
            if (pref == "purple")
            {
                int p = GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoTim);
                return p >= 0 ? p : GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoXanh);
            }
            if (pref == "green")
            {
                int g = GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoXanh);
                return g >= 0 ? g : GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoTim);
            }
            int gAuto = GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoXanh);
            return gAuto >= 0 ? gAuto : GameOps.FindBagIndexByTemplate(UpSmProConfig.ItemNhoTim);
        }
    }
}
