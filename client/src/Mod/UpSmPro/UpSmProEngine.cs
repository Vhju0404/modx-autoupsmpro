using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Máy trạng thái phân cấp (Hierarchical FSM) cho Auto Up SM & Vàng Pro:
    /// P0: Captcha / Chết -> Hồi sinh về nhà
    /// P1: Goback hồi HP/KI ở nhà (Đùi gà) + Thu hoạch đậu
    /// P2: Boss / PK Radar né khu & phát sóng liên acc
    /// P3: Tiện ích túi / Shop (Mua TĐLT, Mua Thỏi Vàng, Mua Bùa, Cất Rương Nhà, Bán Rác)
    /// P4: Điều hướng Map + Chọn khu tối ưu (AutoSplit + AvoidCrowded + LockZone)
    /// P5: Trở về tọa độ Goback + Xả Combo 27 Skill siêu mượt (TĐLT toàn map / Up Chay cụm quái) + Hút đồ.
    /// </summary>
    public sealed class UpSmProEngine
    {
        private const string LeaseName = "upsmpro.main";

        public readonly UpSmProConfig Config = new UpSmProConfig();
        public readonly UpSmProStats Stats = new UpSmProStats();
        public readonly UpSmProGoback Goback = new UpSmProGoback();
        public readonly UpSmProBossRadar BossRadar = new UpSmProBossRadar();
        public readonly UpSmProComboRunner Combo = new UpSmProComboRunner();
        public readonly UpSmProShopAndBag ShopBag = new UpSmProShopAndBag();

        public string FsmState { get; private set; } = "Init";
        public string StatusText { get; private set; } = "Khởi động";
        public bool TargetReached { get; private set; }

        private bool wasDead;
        private int lastAliveMap = -1;
        private int lastAliveZone = -1;
        private long lastBeanAtMs;
        private long lastZoneReqAtMs;
        private long lastZoneSwitchAtMs;
        private long lastBossReportAtMs;
        private long lastAntiAfkAtMs;
        private long lastAttackAtMs;
        private long lastLootAtMs;
        private long sessionStartedAtMs;
        private BagShopTask activeShopTask = BagShopTask.None;

        public Action<string, string> OnEmitEvent { get; set; }

        public void ResetSession(long nowMs)
        {
            sessionStartedAtMs = nowMs;
            TargetReached = false;
            wasDead = false;
            activeShopTask = BagShopTask.None;
            Combo.Reset();
            ShopBag.ResetShopState();
        }

        public void OnShopReceived() => ShopBag.OnShopReceived();

        public void OnMapLoaded(int mapId, int zoneId)
        {
            ShopBag.ResetShopState();
            Combo.Reset();
            if (mapId >= 0 && mapId != 21 && mapId != 22 && mapId != 23)
            {
                lastAliveMap = mapId;
                lastAliveZone = zoneId;
            }
        }

        public void ForceSwitchZone(int targetZoneId, long nowMs)
        {
            if (!GameOps.InGame || GameOps.IsDead) return;
            if (targetZoneId >= 0 && targetZoneId != TileMap.zoneID)
            {
                if (GameOps.ChangeZone(targetZoneId))
                {
                    lastZoneSwitchAtMs = nowMs;
                    SetStatus("ZoneSwitch", $"Đổi khu K{targetZoneId}");
                }
                return;
            }
            int safe = BossRadar.PickSafeZone(TileMap.mapID, TileMap.zoneID, Config.MaxPlayersZone, Config.AvoidFarmZones, nowMs);
            if (safe >= 0)
            {
                if (GameOps.ChangeZone(safe))
                {
                    lastZoneSwitchAtMs = nowMs;
                    SetStatus("ZoneSwitch", $"Đổi khu vắng K{safe}");
                }
            }
            else if (nowMs - lastZoneReqAtMs >= 2500L)
            {
                lastZoneReqAtMs = nowMs;
                GameOps.RequestZoneList();
            }
        }

        public void Tick(long nowMs)
        {
            if (sessionStartedAtMs == 0) sessionStartedAtMs = nowMs;
            if (ModConfig.Paused || TargetReached)
            {
                if (TargetReached) SetStatus("TargetDone", "Đã đạt mục tiêu");
                return;
            }

            if (!GameOps.InGame)
            {
                SetStatus("Connecting", "Đang vào game");
                return;
            }

            Char me = GameOps.Me;
            if (me == null) return;

            // Tắt auto gốc của client để không đá với bộ đánh mượt Mod PC
            GameScr.isAutoPlay = false;
            DismissServerAlertPopup();

            if (Config.CharSpeed > 0 && me.cspeed != Config.CharSpeed)
                me.cspeed = Config.CharSpeed;

            int goldBars = GameOps.CountItemByTemplate(UpSmProConfig.ItemGoldBar);
            Stats.EnsureBaseline(nowMs, me.cPower, me.cTiemNang, me.xu, goldBars);

            bool tdltActive = UpSmProCombatHelper.IsTdltActive();
            ModHost.HudPillText = Stats.BuildHudPill(nowMs, tdltActive);

            // Kiểm tra mục tiêu dừng (SM / Vàng / Thời gian treo)
            if (CheckTargetsReached(me, nowMs, out string targetReason))
            {
                TargetReached = true;
                SetStatus("TargetDone", targetReason);
                OnEmitEvent?.Invoke("target_reached", targetReason);
                return;
            }

            // P0: Nhường hoàn toàn nếu đang có Captcha
            if (GameScr.instance != null && GameScr.instance.mobCapcha != null)
            {
                SetStatus("Captcha", "Đang chờ giải Captcha");
                return;
            }

            // P0b: Chết -> ghi nhớ tử vong + hồi sinh về nhà + kích hoạt Goback
            if (GameOps.IsDead)
            {
                if (!wasDead)
                {
                    wasDead = true;
                    Stats.RecordDeath();
                    if (lastAliveMap >= 0 && lastAliveZone >= 0)
                    {
                        bool blacklisted = BossRadar.RecordDeathInZone(lastAliveMap, lastAliveZone, nowMs);
                        if (blacklisted)
                            OnEmitEvent?.Invoke("boss_spotted", $"{lastAliveMap}|{lastAliveZone}|Chết lặp");
                    }
                    if (Config.GobackEnabled)
                        Goback.TriggerHomeRecover("dead");
                }
                SetStatus("Dead", "Hồi sinh về nhà");
                GameOps.ReviveToHome();
                return;
            }
            wasDead = false;

            // Ăn đậu sinh tồn tức thì (không cướp lease)
            if (nowMs - lastBeanAtMs >= GameOps.BeanCooldownMs)
            {
                bool needHp = Config.EatBeanHpPct > 0 && GameOps.HpPercent <= Config.EatBeanHpPct;
                bool needMp = Config.EatBeanMpPct > 0 && GameOps.MpPercent <= Config.EatBeanMpPct;
                if ((needHp || needMp) && GameOps.UseBean())
                    lastBeanAtMs = nowMs;
            }

            // Tiện ích thụ động (Nho, Xin đậu bang, Cây đậu ở nhà, Cộng tiềm năng)
            ShopBag.TickPassiveUtilities(me, Config, nowMs);

            // Nếu đang ở trạng thái Goback về nhà ăn đùi gà (do chết hoặc hết KI)
            int homeMap = UpSmProGoback.HomeMapForGender(me.cgender);
            if (Goback.NeedHomeRecover)
            {
                if (TileMap.mapID != homeMap)
                {
                    SetStatus("GobackHome", $"Về nhà ({Goback.RecoverReason})");
                    MapRouter.Instance.GoTo(homeMap);
                    return;
                }
                if (GameOps.HpPercent < 85 || GameOps.MpPercent < 85)
                {
                    SetStatus("GobackHome", "Ăn Đùi Gà hồi đầy");
                    if (Goback.CanEatHomeChicken(nowMs) && ActionGate.TryPass(ActionChannel.Item))
                    {
                        Goback.MarkChickenEaten(nowMs);
                        Service.gI().pickItem(-1);
                    }
                    return;
                }
                Goback.MarkHomeRecovered();
            }

            // Nếu hết KI và bật Goback khi cạn KI (và hết đậu trong túi)
            if (UpSmProGoback.ShouldRecoverHomeForLowMp(Config.GobackEnabled, Config.GobackOnLowMp,
                    me.cMP, me.cMPFull, Config.GobackMpAbs, Config.GobackMpPct)
                && !GameOps.HasBeanInBag())
            {
                Goback.RememberFarmPosition(TileMap.mapID, TileMap.zoneID, me.cx, me.cy);
                Goback.TriggerHomeRecover("low_mp");
                SetStatus("GobackHome", "Hết KI -> Về nhà ăn Đùi Gà");
                return;
            }

            // P3: Tác vụ Shop / Rương (Mua TĐLT, Mua Thỏi Vàng, Mua Bùa, Cất Rương, Bán Rác)
            if (activeShopTask == BagShopTask.None)
                activeShopTask = ShopBag.DetectPendingTask(me, Config, tdltActive, nowMs);

            if (activeShopTask != BagShopTask.None)
            {
                if (MapRouter.Instance.IsBusy)
                {
                    SetStatus("ShopNav", $"Đang đi: {activeShopTask}");
                    return;
                }
                bool done = ShopBag.StepTask(activeShopTask, me, Config, nowMs, out string st);
                SetStatus("ShopBag", st);
                if (done)
                {
                    activeShopTask = BagShopTask.None;
                    if (Config.GobackEnabled) Goback.TriggerHomeRecover("post_shop");
                    Goback.MarkHomeRecovered(); // Không cần ăn gà, chỉ bật NeedReturnCoords
                }
                return;
            }

            // P4: Điều hướng về Map Farm / Goback
            int targetMap = Goback.ResolveTargetMap(Config);
            if (TileMap.mapID != targetMap)
            {
                SetStatus("NavigateFarm", $"Đi tới Map {targetMap}");
                MapRouter.Instance.GoTo(targetMap);
                return;
            }
            if (MapRouter.Instance.IsBusy) MapRouter.Instance.Cancel();

            lastAliveMap = TileMap.mapID;
            lastAliveZone = TileMap.zoneID;

            // P2: Radar Boss / PK tại map farm
            if (Config.DodgeBossPk && !TileMap.isOfflineMap())
            {
                if (BossRadar.DetectHostileInCurrentMap(out string hostile))
                {
                    BossRadar.RecordBossZone(TileMap.mapID, TileMap.zoneID, nowMs);
                    if (nowMs - lastBossReportAtMs >= 10_000L)
                    {
                        lastBossReportAtMs = nowMs;
                        OnEmitEvent?.Invoke("boss_spotted", $"{TileMap.mapID}|{TileMap.zoneID}|{hostile}");
                    }
                    if (nowMs - lastZoneSwitchAtMs >= 3000L)
                        ForceSwitchZone(-1, nowMs);
                    SetStatus("DodgeBoss", $"Né {hostile} K{TileMap.zoneID}");
                    return;
                }
            }

            // P4b: Chọn khu mục tiêu / né khu đông / né khu Boss
            if (!TileMap.isOfflineMap() && nowMs - lastZoneSwitchAtMs >= 5000L)
            {
                int desiredZone = Goback.ResolveTargetZone(Config);
                if (desiredZone >= 0 && TileMap.zoneID != desiredZone && !BossRadar.IsZoneBlacklisted(TileMap.mapID, desiredZone, nowMs))
                {
                    if (GameOps.ChangeZone(desiredZone))
                    {
                        lastZoneSwitchAtMs = nowMs;
                        SetStatus("ZoneSelect", $"Vào khu K{desiredZone}");
                        return;
                    }
                }
                else if (desiredZone < 0 && !Config.LockZone)
                {
                    bool inBadZone = BossRadar.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs)
                        || (Config.AvoidCrowded && BossRadar.CountOtherPlayersInMap() >= Config.MaxPlayersZone);
                    if (inBadZone)
                    {
                        ForceSwitchZone(-1, nowMs);
                        return;
                    }
                }
            }

            if (!ControlLease.TryAcquire(LeaseName, LeaseTier.Task, 1500, nowMs))
                return;

            // Trở về đúng tọa độ Goback nếu vừa hồi sinh/đi shop xong
            if (Goback.NeedReturnCoords && Goback.TryGetReturnCoords(Config, out int gx, out int gy))
            {
                if (System.Math.Abs(me.cx - gx) > 36 || System.Math.Abs(me.cy - gy) > 48)
                {
                    SetStatus("GobackCoord", $"Về điểm ({gx},{gy})");
                    GameOps.TeleportTo(gx, gy, snapFloor: true, maxHopPx: 108);
                    return;
                }
                Goback.MarkCoordsReached();
            }

            Goback.RememberFarmPosition(TileMap.mapID, TileMap.zoneID, me.cx, me.cy);

            // P5: Hút đồ rơi không làm ngắt nhịp đánh
            if (nowMs - lastLootAtMs >= 380L)
            {
                if (UpSmProCombatHelper.TryPickMatchingItem(me, Config, Stats, tdltActive, out string rareMsg))
                {
                    lastLootAtMs = nowMs;
                    if (!string.IsNullOrEmpty(rareMsg))
                        OnEmitEvent?.Invoke("loot_rare", $"{rareMsg} tại M{TileMap.mapID} K{TileMap.zoneID}");
                }
            }

            // P5b: Chiêu hỗ trợ / buff (TTNL, Khiên, Khỉ, TDHS, Trị thương...)
            long gameNowMs = mSystem.currentTimeMillis();
            if (Combo.TryRunSupportSkill(me, Config, nowMs, gameNowMs))
            {
                SetStatus("SupportSkill", Combo.IsChargingTtnl ? "Gồng TTNL" : "Buff hỗ trợ");
                return;
            }

            // P5c: Chọn quái & xả đòn mượt chuẩn Mod PC
            StepCombat(me, tdltActive, nowMs, gameNowMs);
        }

        private void StepCombat(Char me, bool tdltActive, long nowMs, long gameNowMs)
        {
            List<Mob> mobs = UpSmProCombatHelper.CollectValidMobs(Config);
            if (mobs.Count == 0)
            {
                SetStatus("WaitMob", "Đợi quái hồi sinh");
                MaybeAntiAfk(me, nowMs);
                return;
            }

            Mob target = UpSmProCombatHelper.PickBestMob(me, mobs);
            if (target == null) return;

            Skill skill = UpSmProCombatHelper.PickAttackSkill(me, Config, gameNowMs);
            if (skill == null)
            {
                SetStatus("Cooldown", "Hồi chiêu");
                return;
            }

            bool tdltWideNoTele = Config.TrainMode == "tdlt" && tdltActive && !Config.TeleToMobTdlt;
            if (!tdltWideNoTele)
            {
                (int rx, int ry) = UpSmProCombatHelper.EffectiveSkillRange(skill);
                int adx = System.Math.Abs(me.cx - target.x);
                int ady = System.Math.Abs(me.cy - target.y);
                if (adx > rx || ady > ry)
                {
                    int standX = UpSmProCombatHelper.ComputeClusterStandX(me.cx, target.x, target.y, mobs, rx);
                    int dstY = target.y;
                    SetStatus("MoveMob", tdltActive ? "Áp sát (TĐLT)" : "Lướt tới cụm quái");
                    if (tdltActive && Config.TeleToMobTdlt)
                        GameOps.InstantBlinkTo(standX, dstY, snapFloor: true);
                    else
                        GameOps.TeleportTo(standX, dstY, snapFloor: true, maxHopPx: 108);
                    return;
                }
            }

            long minGlobalGap = Config.AttackPaceMode == "turbo" ? 180L : 240L;
            if (nowMs - lastAttackAtMs < minGlobalGap) return;

            if (UpSmProCombatHelper.FireFastAttack(me, skill, target, mobs, tdltWideNoTele, Config.FastAttackNoAnim, gameNowMs))
            {
                lastAttackAtMs = nowMs;
                Stats.RecordHit();
                string modeTag = tdltWideNoTele ? "TĐLT Max" : (tdltActive ? "TĐLT Tele" : "Up Chay");
                SetStatus("TrainCombat", $"{modeTag} · {skill.template?.name ?? "Đánh"}");
            }
        }

        private void MaybeAntiAfk(Char me, long nowMs)
        {
            if (Config.AntiAfkMode == "off" || nowMs - lastAntiAfkAtMs < 45_000L) return;
            lastAntiAfkAtMs = nowMs;
            int nudgeX = System.Math.Clamp(me.cx + (me.cx > 100 ? -18 : 18), 24, System.Math.Max(24, TileMap.pxw - 24));
            GameOps.TeleportTo(nudgeX, me.cy, snapFloor: true, maxHopPx: 48);
        }

        private bool CheckTargetsReached(Char me, long nowMs, out string reason)
        {
            reason = "";
            if (Config.TargetPower > 0 && me.cPower >= Config.TargetPower)
            {
                reason = $"Đạt SM {ModHudRenderer.FormatCompact(me.cPower)} >= {ModHudRenderer.FormatCompact(Config.TargetPower)}";
                return true;
            }
            if (Config.TargetGold > 0 && me.xu >= Config.TargetGold)
            {
                reason = $"Đạt Vàng {ModHudRenderer.FormatCompact(me.xu)} >= {ModHudRenderer.FormatCompact(Config.TargetGold)}";
                return true;
            }
            if (Config.MaxOnlineMinutes > 0 && (nowMs - sessionStartedAtMs) >= Config.MaxOnlineMinutes * 60_000L)
            {
                reason = $"Đạt thời gian treo {Config.MaxOnlineMinutes} phút";
                return true;
            }
            return false;
        }

        private static void DismissServerAlertPopup()
        {
            if (GameCanvas.currentDialog is MsgDlg msg && msg.center != null)
            {
                string txt = ModConfig.Fold(GameHostDialogText(msg));
                if (txt.Contains("su kien") || txt.Contains("thong bao") || txt.Contains("qua tang") || txt.Contains("khuyen mai"))
                    GameCanvas.endDlg();
            }
        }

        private static string GameHostDialogText(MsgDlg msg)
            => msg.info != null ? string.Join(" ", msg.info) : "";

        private void SetStatus(string fsm, string text)
        {
            FsmState = fsm;
            StatusText = text;
            ModHost.HudStatus = text;
        }
    }
}
