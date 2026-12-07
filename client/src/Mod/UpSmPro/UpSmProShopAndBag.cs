using System;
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

        private long lastGrapeAtMs;
        private long lastClanAskAtMs;
        private long lastHarvestAtMs;
        private long lastPotentialAtMs;
        private long lastShopActionAtMs;
        private long lastCharmBoughtAtMs;
        private long lastTdltUseAtMs;
        private long lastTdltBuySentAtMs;
        private long lastTdltBuyFailAtMs;
        private int charmCursor;
        private bool shopOpened;
        private int sellPendingIdx = -1;

        public void ResetShopState()
        {
            shopOpened = false;
            sellPendingIdx = -1;
            lastTdltBuySentAtMs = 0;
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

        public void TickPassiveUtilities(Char me, UpSmProConfig cfg, long nowMs)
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
        }

        public BagShopTask DetectPendingTask(Char me, UpSmProConfig cfg, bool tdltActive, long nowMs)
        {
            if (me == null) return BagShopTask.None;

            // Dùng TĐLT có sẵn trong túi trước khi đi mua (giãn 2.5s chống cắn 2 cái liên tiếp)
            if (cfg.TrainMode == "tdlt" && !tdltActive)
            {
                if (nowMs - lastTdltUseAtMs < 2500L) return BagShopTask.None;
                int idx = GameOps.FindBagIndexByTemplate(cfg.TdltItemId);
                if (idx >= 0)
                {
                    if (GameOps.UseBagItem(idx)) lastTdltUseAtMs = nowMs;
                    return BagShopTask.None;
                }
                if (cfg.AutoBuyTdlt && nowMs - lastTdltBuyFailAtMs >= 60_000L && (me.luong >= 1 || me.luongKhoa >= 1))
                    return BagShopTask.BuyTdlt;
            }

            if (cfg.AutoBuyGoldBar && me.xu >= cfg.GoldBarThreshold && GameOps.FreeBagSlots() > 0)
                return BagShopTask.BuyGoldBar;

            if (cfg.AutoBuyCharm && cfg.CharmItemIds != null && cfg.CharmItemIds.Count > 0
                && (me.luong >= 2 || me.luongKhoa >= 2)
                && nowMs - lastCharmBoughtAtMs >= 3_500_000L)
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
                    return StepBuyAtSanta(cfg.TdltItemId, "Mua TĐLT", nowMs, out statusText);

                case BagShopTask.BuyGoldBar:
                    if (me.xu < cfg.GoldBarThreshold) { ResetShopState(); return true; }
                    return StepBuyAtSanta(UpSmProConfig.ItemGoldBar, "Mua Thỏi Vàng", nowMs, out statusText);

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

        private bool StepBuyAtSanta(int itemId, string label, long nowMs, out string statusText)
        {
            statusText = label;
            if (TileMap.mapID != SantaMapId)
            {
                ResetShopState();
                MapRouter.Instance.GoTo(SantaMapId);
                return false;
            }
            if (nowMs - lastShopActionAtMs < 650L) return false;

            if (shopOpened)
            {
                if (itemId == UpSmProConfig.ItemTdlt)
                {
                    int idxNow = GameOps.FindBagIndexByTemplate(itemId);
                    if (idxNow >= 0)
                    {
                        if (GameOps.UseBagItem(idxNow)) lastTdltUseAtMs = nowMs;
                        ResetShopState();
                        return true;
                    }
                    if (lastTdltBuySentAtMs > 0)
                    {
                        if (nowMs - lastTdltBuySentAtMs < 2200L) return false;
                        lastTdltBuyFailAtMs = nowMs;
                        ResetShopState();
                        return true;
                    }
                    lastTdltBuySentAtMs = nowMs;
                }
                lastShopActionAtMs = nowMs;
                Service.gI().buyItem(3, itemId, 1);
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
            int map = BaHatMitMapForGender(me.cgender);
            if (TileMap.mapID != map)
            {
                ResetShopState();
                MapRouter.Instance.GoTo(map);
                return false;
            }
            if (nowMs - lastShopActionAtMs < 650L) return false;

            if (shopOpened)
            {
                if (charmCursor >= cfg.CharmItemIds.Count)
                {
                    charmCursor = 0;
                    lastCharmBoughtAtMs = nowMs;
                    ResetShopState();
                    return true;
                }
                lastShopActionAtMs = nowMs;
                Service.gI().buyItem(3, cfg.CharmItemIds[charmCursor], 1);
                charmCursor++;
                return false;
            }

            if (GameCanvas.menu != null && GameCanvas.menu.showMenu)
            {
                lastShopActionAtMs = nowMs;
                string hint = cfg.CharmDuration == "8h" ? "8 gio" : (cfg.CharmDuration == "1m" ? "1 thang" : "1 gio");
                if (!GameOps.SelectMenuContains("cua hang bua", "bua", hint))
                    GameOps.SelectMenuIndex(0);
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
            if (idx < 0) { ResetShopState(); return true; }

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
