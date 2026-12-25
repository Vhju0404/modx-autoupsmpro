using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Bộ chiến đấu mượt chuẩn Mod PC:
    /// - Xóa hoạt ảnh skillPaint & không nghẽn animation lock
    /// - Chuẩn nhịp cooldown an toàn server TeaMobi v250 (safe_pc: max(415ms, cd*6/5), turbo: max(320ms, cd+10ms))
    /// - TĐLT: đứng xả toàn map không tele (hoặc tele tùy chọn)
    /// - Up Chay: tính điểm đứng giữa cụm quái + lướt mượt <= 108px không RESET_POINT
    /// - Full 27 skill 3 hành tinh + lọc quái (Siêu Quái, HP min/max, Tên) + hút đồ thông minh.
    /// </summary>
    public static class UpSmProCombatHelper
    {
        public static readonly HashSet<int> PunchSkillIds = new HashSet<int> { 0, 2, 4, 17 };
        public static readonly HashSet<int> MeleeSkillIds = new HashSet<int> { 0, 2, 4, 17, 9 };
        public static readonly HashSet<int> SupportSkillIds = new HashSet<int> { 6, 7, 8, 12, 13, 14, 19, 21 };
        public static readonly HashSet<int> SlowExtraCdSkillIds = new HashSet<int> { 7, 18, 20, 22, 23 };
        public const long RivalAttackWindowMs = 12_000L;

        public static bool IsRivalAttacker(int attackerCharId, int myCharId, int attackerTypePk)
        {
            if (attackerCharId == 0 || attackerCharId == myCharId || attackerCharId == -myCharId) return false;
            return attackerTypePk != 5; // bỏ qua Boss (cTypePk == 5), giữ cả người chơi lẫn đệ tử đối thủ
        }

        public static bool HasOtherRivalUnitInMap(Char me)
        {
            if (me == null || GameScr.vCharInMap == null) return false;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                if (GameScr.vCharInMap.elementAt(i) is not Char other) continue;
                if (IsRivalAttacker(other.charID, me.charID, other.cTypePk)) return true;
            }
            return false;
        }

        /// <summary>KS vàng (nghiêm ngặt >=): HP == 50% vẫn đánh tiếp cho tụt hẳn dưới 50%; chỉ bỏ qua khi HP% &lt; ngưỡng.</summary>
        public static bool IsMobAboveKsThreshold(long hp, long maxHp, int ksSkipHpPct)
        {
            if (ksSkipHpPct <= 0 || maxHp <= 0) return true;
            if (hp <= 0) return false;
            if (maxHp <= 90_000_000_000_000_000L)
                return hp * 100L >= maxHp * ksSkipHpPct;
            return (hp / 100L) * 100L >= (maxHp / 100L) * ksSkipHpPct;
        }

        public static int MobHpPermille(long hp, long maxHp)
        {
            if (maxHp <= 0) return 1000;
            if (hp <= 0) return 0;
            if (maxHp <= 9_000_000_000_000_000L)
                return (int)System.Math.Clamp((hp * 1000L) / maxHp, 0L, 1000L);
            return (int)System.Math.Clamp((hp / (maxHp / 1000L)), 0L, 1000L);
        }

        public static List<Mob> FilterKsMobs(List<Mob> validMobs, int ksSkipHpPct)
        {
            var list = new List<Mob>(validMobs?.Count ?? 0);
            if (validMobs == null) return list;
            for (int i = 0; i < validMobs.Count; i++)
            {
                Mob m = validMobs[i];
                if (IsMobAboveKsThreshold(m.hp, m.maxHp, ksSkipHpPct))
                    list.Add(m);
            }
            return list;
        }

        /// <summary>Chọn quái KS vàng: ưu tiên quái đầy máu (100% trước 55%), cùng %HP chọn gần nhất.</summary>
        public static Mob PickBestMobKs(Char me, List<Mob> ksMobs, int rx, int ry)
        {
            if (me == null || ksMobs == null || ksMobs.Count == 0) return null;
            Mob bestIn = null;
            long bestInScore = long.MinValue;
            Mob bestAny = null;
            long bestAnyScore = long.MinValue;
            for (int i = 0; i < ksMobs.Count; i++)
            {
                Mob m = ksMobs[i];
                (int mx, int my) = MobAnchor(m);
                int dx = System.Math.Abs(me.cx - mx);
                int dy = System.Math.Abs(me.cy - my);
                long score = MobHpPermille(m.hp, m.maxHp) * 100_000L - (dx + dy);
                if (dx <= rx && dy <= ry && score > bestInScore) { bestInScore = score; bestIn = m; }
                if (score > bestAnyScore) { bestAnyScore = score; bestAny = m; }
            }
            return bestIn ?? bestAny;
        }

        /// <summary>Fallback chống đứng chờ: khi mọi quái trong khu đã dưới ngưỡng %, dứt điểm con ít máu nhất để mau hồi sinh.</summary>
        public static Mob PickLowestHpMob(Char me, List<Mob> mobs)
        {
            if (me == null || mobs == null || mobs.Count == 0) return null;
            Mob best = null;
            long bestHp = long.MaxValue;
            int bestDist = int.MaxValue;
            for (int i = 0; i < mobs.Count; i++)
            {
                Mob m = mobs[i];
                (int mx, int my) = MobAnchor(m);
                int dist = System.Math.Abs(me.cx - mx) + System.Math.Abs(me.cy - my);
                if (m.hp < bestHp || (m.hp == bestHp && dist < bestDist))
                {
                    bestHp = m.hp;
                    bestDist = dist;
                    best = m;
                }
            }
            return best;
        }

        /// <summary>Hàm thuần tính hồi chiêu khớp Mod PC AutoCombatModule.GetSkillCooldown (test được bằng DST).</summary>
        public static long ComputeSkillCooldownMs(int skillTemplateId, int baseCooldownMs, string paceMode, UpSmProAutoTuner tuner = null)
        {
            if (tuner != null)
                return tuner.ComputeCooldownMs(skillTemplateId, baseCooldownMs, paceMode);
            long cd = System.Math.Max(0L, baseCooldownMs);
            if (SlowExtraCdSkillIds.Contains(skillTemplateId))
                return cd + 500L;
            if (string.Equals(paceMode, "auto", StringComparison.OrdinalIgnoreCase))
                return System.Math.Max(UpSmProAutoTuner.HardMinAutoCdMs, cd + UpSmProAutoTuner.InitialExtraMarginMs);
            if (string.Equals(paceMode, "turbo", StringComparison.OrdinalIgnoreCase))
                return System.Math.Max(390L, cd * 11L / 10L);
            return System.Math.Max(415L, cd * 6L / 5L);
        }

        public static bool IsTdltActive()
        {
            if (GameScr.canAutoPlay) return true;
            if (Char.vItemTime != null)
            {
                for (int i = 0; i < Char.vItemTime.size(); i++)
                {
                    if (Char.vItemTime.elementAt(i) is ItemTime it && it.idIcon == 4387)
                        return true;
                }
            }
            return false;
        }

        public static bool IsSkillReadyForPace(Char me, Skill s, string paceMode, long gameNowMs, UpSmProAutoTuner tuner = null)
        {
            if (me == null || s?.template == null || s.paintCanNotUseSkill) return false;
            if (s.template.id == 10 || s.template.id == 11)
            {
                if (me.cMP < me.cMPFull / 100L) return false;
            }
            else if (s.template.manaUseType == 1)
            {
                long need = me.cMPFull * s.manaUse / 100L;
                if (me.cMP < need) return false;
            }
            else if (s.template.manaUseType == 2)
            {
                if (me.cMP <= 0) return false;
            }
            else if (me.cMP < s.manaUse)
            {
                return false;
            }
            long effectiveCd = ComputeSkillCooldownMs(s.template.id, s.coolDown, paceMode, tuner);
            return gameNowMs - s.lastTimeUseThisSkill >= effectiveCd;
        }

        public static Skill PickAttackSkill(Char me, UpSmProConfig cfg, long gameNowMs, UpSmProAutoTuner tuner = null)
        {
            if (me?.vSkill == null) return me?.myskill;
            string mode = cfg.AttackSkillMode ?? "melee_only";
            HashSet<int> slotSet = mode == "slots" ? ParseSlotIndices(cfg.AttackSkillSlots) : null;
            bool useIdFilter = mode == "slots" && cfg.AttackSkillIds != null && cfg.AttackSkillIds.Count > 0;

            Skill best = null;
            int bestScore = int.MinValue;

            for (int i = 0; i < me.vSkill.size(); i++)
            {
                if (me.vSkill.elementAt(i) is not Skill s || s.template == null) continue;
                int id = s.template.id;
                int stype = s.template.type;
                if (SupportSkillIds.Contains(id)) continue;
                if (stype != 1 && stype != 4 && id != 10 && id != 11) continue;

                bool allowed = mode switch
                {
                    "punch_only" => PunchSkillIds.Contains(id),
                    "melee_only" => MeleeSkillIds.Contains(id),
                    "all" => true,
                    "slots" => useIdFilter ? cfg.AttackSkillIds.Contains(id) : (slotSet != null && slotSet.Contains(i + 1)),
                    _ => MeleeSkillIds.Contains(id)
                };
                if (!allowed) continue;
                if (!IsSkillReadyForPace(me, s, cfg.AttackPaceMode, gameNowMs, tuner)) continue;

                // Ưu tiên skill đặc biệt/đánh lan/đấm nhanh
                int score = s.maxFight * 100 - s.coolDown / 50;
                if (stype == 4) score += 250;
                if (PunchSkillIds.Contains(id)) score += 60;
                if (score > bestScore) { bestScore = score; best = s; }
            }

            // Chỉ fallback về đấm cơ bản khi không khóa danh sách skill cụ thể
            if (best == null && !useIdFilter)
            {
                for (int i = 0; i < me.vSkill.size(); i++)
                {
                    if (me.vSkill.elementAt(i) is not Skill s || s.template == null) continue;
                    if (!PunchSkillIds.Contains(s.template.id)) continue;
                    if (IsSkillReadyForPace(me, s, cfg.AttackPaceMode, gameNowMs, tuner)) return s;
                }
            }
            return best;
        }

        public static bool IsFlyMobType(int mobType) => mobType == Mob.TYPE_BAY || mobType == Mob.TYPE_BAY_DAU;

        public static bool MatchesMobKind(int mobType, string filter)
        {
            if (string.Equals(filter, "fly", StringComparison.OrdinalIgnoreCase))
                return IsFlyMobType(mobType);
            if (string.Equals(filter, "ground", StringComparison.OrdinalIgnoreCase))
                return !IsFlyMobType(mobType);
            return true;
        }

        public static bool IsFlyMob(Mob m)
        {
            MobTemplate tpl = m?.getTemplate();
            return tpl != null && IsFlyMobType(tpl.type);
        }

        public static Skill PickRangeReferenceSkill(Char me, UpSmProConfig cfg)
        {
            if (me?.vSkill == null) return me?.myskill;
            string mode = cfg.AttackSkillMode ?? "melee_only";
            HashSet<int> slotSet = mode == "slots" ? ParseSlotIndices(cfg.AttackSkillSlots) : null;
            bool useIdFilter = mode == "slots" && cfg.AttackSkillIds != null && cfg.AttackSkillIds.Count > 0;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                if (me.vSkill.elementAt(i) is not Skill s || s.template == null) continue;
                int id = s.template.id;
                int stype = s.template.type;
                if (SupportSkillIds.Contains(id)) continue;
                if (stype != 1 && stype != 4 && id != 10 && id != 11) continue;
                bool allowed = mode switch
                {
                    "punch_only" => PunchSkillIds.Contains(id),
                    "melee_only" => MeleeSkillIds.Contains(id),
                    "all" => true,
                    "slots" => useIdFilter ? cfg.AttackSkillIds.Contains(id) : (slotSet != null && slotSet.Contains(i + 1)),
                    _ => MeleeSkillIds.Contains(id)
                };
                if (allowed) return s;
            }
            return me.myskill;
        }

        public static bool MatchesMobFilterIgnoreAlive(Mob m, UpSmProConfig cfg)
        {
            if (m == null || m.isMobMe) return false;
            MobTemplate tpl = m.getTemplate();
            if (tpl != null && !MatchesMobKind(tpl.type, cfg.MobKindFilter)) return false;
            long maxHp = m.maxHp > 0 ? m.maxHp : m.hp;
            if (cfg.MinMobHp > 0 && maxHp < cfg.MinMobHp) return false;
            if (cfg.MaxMobHp > 0 && maxHp > cfg.MaxMobHp) return false;
            if (!string.IsNullOrEmpty(cfg.TargetMobName))
            {
                string mName = tpl?.name ?? m.mobName ?? "";
                if (!ModConfig.Fold(mName).Contains(ModConfig.Fold(cfg.TargetMobName), StringComparison.Ordinal))
                    return false;
            }
            return true;
        }

        public static bool IsMobAllowed(Mob m, UpSmProConfig cfg)
        {
            if (m == null || m.hp <= 0 || m.status == 0 || m.status == 1 || (m.isDie && m.status != 5) || m.isMobMe) return false;
            if (cfg.SkipSuperMob && m.levelBoss > 0) return false;
            return MatchesMobFilterIgnoreAlive(m, cfg);
        }

        public static List<Mob> CollectValidMobs(UpSmProConfig cfg)
        {
            var list = new List<Mob>(24);
            if (GameScr.vMob == null) return list;
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                if (GameScr.vMob.elementAt(i) is Mob m && IsMobAllowed(m, cfg))
                    list.Add(m);
            }
            return list;
        }

        private static (int mx, int my) MobAnchor(Mob m)
            => (m.xFirst > 0 ? m.xFirst : m.x, m.yFirst > 0 ? m.yFirst : m.y);

        public static bool HasAnyMobInRange(Char me, List<Mob> mobs, int rx, int ry)
        {
            if (me == null || mobs == null) return false;
            for (int i = 0; i < mobs.Count; i++)
            {
                (int mx, int my) = MobAnchor(mobs[i]);
                if (System.Math.Abs(me.cx - mx) <= rx && System.Math.Abs(me.cy - my) <= ry)
                    return true;
            }
            return false;
        }

        public static Mob PickBestMob(Char me, List<Mob> mobs, int rx, int ry, bool tdltInstantBlink)
        {
            if (me == null || mobs == null || mobs.Count == 0) return null;

            // Pha 1: Ưu tiên quái ĐANG TRONG TẦM ĐÁNH (0 bước di chuyển, ưu tiên điểm đông quái nhất + dứt điểm máu thấp)
            Mob bestInRange = null;
            long bestInScore = long.MinValue;
            for (int i = 0; i < mobs.Count; i++)
            {
                Mob m = mobs[i];
                (int mx, int my) = MobAnchor(m);
                int dx = System.Math.Abs(me.cx - mx);
                int dy = System.Math.Abs(me.cy - my);
                if (dx > rx || dy > ry) continue;
                int cluster = CountNeighbors(m, mobs, rx, ry);
                long hpBonus = m.hp <= 1 ? 2000L : (m.maxHp > 0 && m.hp < m.maxHp ? 600L : 0L);
                long score = cluster * 500L + hpBonus - (dx + dy);
                if (score > bestInScore) { bestInScore = score; bestInRange = m; }
            }
            if (bestInRange != null) return bestInRange;

            // Pha 2: Hết quái trong tầm -> ưu tiên dứt điểm quái 1HP/mất máu, rồi quét mượt theo cụm gần nhất
            Mob best = null;
            long bestScore = long.MinValue;
            for (int i = 0; i < mobs.Count; i++)
            {
                Mob m = mobs[i];
                (int mx, int my) = MobAnchor(m);
                int dist = System.Math.Abs(me.cx - mx) + System.Math.Abs(me.cy - my);
                int cluster = CountNeighbors(m, mobs, rx, ry);
                long hpBonus = m.hp <= 1 ? 1200L : (m.maxHp > 0 && m.hp < m.maxHp ? 350L : 0L);
                long score = tdltInstantBlink
                    ? cluster * 320L + hpBonus - dist
                    : cluster * 90L + hpBonus - dist;
                if (score > bestScore) { bestScore = score; best = m; }
            }
            return best;
        }

        public const int FlyBesidePx = 20;
        public const int FlyMeleeRangeY = 20;
        public const long HoverKeepMs = 2500L;
        public const int HoverKeepPx = 4;

        public struct AirHoverState { public int LastX, LastY, Dir; public long LastMoveMs; }

        public static int ComputeFlyingStandX(int curX, int anchorX, int mapWidth, bool flipSide)
        {
            int maxW = mapWidth > 48 ? mapWidth - 24 : 2000;
            int side = curX > anchorX ? 1 : -1;
            if (flipSide) side = -side;
            int cand = anchorX + side * FlyBesidePx;
            if (cand < 24 || cand > maxW) cand = anchorX - side * FlyBesidePx;
            return System.Math.Clamp(cand, 24, maxW);
        }

        public static int ComputeEffectiveVerticalRange(int baseRangeY, bool isFly)
            => isFly ? System.Math.Min(baseRangeY, FlyMeleeRangeY) : baseRangeY;

        public static int ComputeCombatStandY(int targetY, int floorY, bool isFly)
            => (!isFly && floorY > 0 && System.Math.Abs(floorY - targetY) <= 48) ? floorY : targetY;

        public static bool ShouldHoverKeepNudge(bool airborne, int cx, int cy, int lastX, int lastY, long lastMoveMs, long nowMs)
            => airborne && lastMoveMs > 0 && cx == lastX && cy == lastY && nowMs - lastMoveMs >= HoverKeepMs;

        public static List<Mob> FilterNonBlacklisted(List<Mob> mobs, Dictionary<int, long> blacklist, long nowMs)
        {
            if (blacklist == null || blacklist.Count == 0) return mobs;
            var filtered = new List<Mob>(mobs.Count);
            for (int i = 0; i < mobs.Count; i++)
                if (!blacklist.TryGetValue(mobs[i].mobId, out long exp) || nowMs >= exp) filtered.Add(mobs[i]);
            return filtered.Count > 0 ? filtered : mobs;
        }

        public static void StepAirHoverKeep(Char me, ref AirHoverState hover, long nowMs)
        {
            if (me == null) return;
            bool airborne = !TileMap.isInAirMap() && TileMap.pxh > 48
                && !TileMap.tileTypeAt(me.cx, me.cy, TileMap.T_TOP)
                && me.cy < GameOps.FindFloorY(me.cx, me.cy) - 12;
            if (!airborne || me.cx != hover.LastX || me.cy != hover.LastY || hover.LastMoveMs <= 0)
            {
                hover.LastX = me.cx; hover.LastY = me.cy; hover.LastMoveMs = airborne ? nowMs : 0L;
                return;
            }
            if (!ShouldHoverKeepNudge(true, me.cx, me.cy, hover.LastX, hover.LastY, hover.LastMoveMs, nowMs)) return;
            if (hover.Dir == 0) hover.Dir = HoverKeepPx;
            int maxW = System.Math.Max(24, TileMap.pxw - 24);
            int nx = System.Math.Clamp(me.cx + hover.Dir, 24, maxW);
            if (nx == me.cx) nx = System.Math.Clamp(me.cx - hover.Dir, 24, maxW);
            hover.Dir = -hover.Dir;
            me.cdir = nx >= me.cx ? 1 : -1;
            me.cx = nx;
            GameOps.SuspendPhysicsFor(850L, nowMs);
            Service.gI().charMove();
            hover.LastX = nx; hover.LastY = me.cy; hover.LastMoveMs = nowMs;
        }

        private static int CountNeighbors(Mob center, List<Mob> mobs, int rx, int ry)
        {
            (int cx, int cy) = MobAnchor(center);
            int c = 0;
            for (int i = 0; i < mobs.Count; i++)
            {
                (int ox, int oy) = MobAnchor(mobs[i]);
                if (System.Math.Abs(ox - cx) <= rx && System.Math.Abs(oy - cy) <= ry)
                    c++;
            }
            return c;
        }

        /// <summary>Tính tọa độ X đứng giữa cụm quái tối ưu (luôn giữ primary nằm chặt trong tầm đánh).</summary>
        public static int ComputeClusterStandX(int meX, int primaryX, int primaryY, List<Mob> mobs, int rangePx)
        {
            if (mobs == null || mobs.Count <= 1) return primaryX;
            int safeRange = System.Math.Max(16, rangePx - 8);
            long sumX = primaryX;
            int count = 1;
            int span = System.Math.Clamp(safeRange * 2, 80, 280);
            for (int i = 0; i < mobs.Count; i++)
            {
                Mob m = mobs[i];
                if (System.Math.Abs(m.x - primaryX) <= span && System.Math.Abs(m.y - primaryY) <= 72)
                {
                    sumX += m.x;
                    count++;
                }
            }
            int center = (int)(sumX / count);
            if (System.Math.Abs(center - primaryX) > safeRange)
                center = primaryX + System.Math.Sign(center - primaryX) * safeRange;
            return center;
        }

        /// <summary>Tầm đánh chuẩn TeaMobi v250 khớp GameScr.cs:2427 (dx, dy thật trừ biên an toàn 8px, không phồng 5/3 gây đánh hụt).</summary>
        public static (int rangeX, int rangeY) EffectiveSkillRange(Skill s)
        {
            if (s == null) return (48, 48);
            int rx = s.dx > 0 ? System.Math.Clamp(s.dx - 8, 44, 280) : 48;
            int ry = s.dy > 0 ? System.Math.Clamp(s.dy - 6, 44, 160) : 48;
            if (s.template != null && (s.template.id == 0 || s.template.id == 2 || s.template.id == 4))
            {
                rx = System.Math.Min(rx, 54);
                ry = System.Math.Min(ry, 54);
            }
            return (rx, ry);
        }

        public static bool FireFastAttack(Char me, Skill skill, Mob primary, List<Mob> allMobs, bool tdltWide, bool fastNoAnim, long gameNowMs, HashSet<int> targetedMobIds = null)
        {
            if (me == null || skill?.template == null || primary == null) return false;
            targetedMobIds?.Clear();

            if (me.myskill == null || me.myskill.template == null || me.myskill.template.id != skill.template.id)
            {
                me.myskill = skill;
                Service.gI().selectSkill(skill.template.id);
            }

            me.mobFocus = primary;
            me.cdir = primary.x >= me.cx ? 1 : -1;

            if (fastNoAnim)
            {
                me.skillPaint = null;
                me.currentMovePoint = null;
            }

            int tid = skill.template.id;
            int stype = skill.template.type;

            if (stype == 4)
            {
                Service.gI().new_skill_not_focus((sbyte)tid, (sbyte)me.cdir, (short)primary.x, (short)primary.y);
                skill.lastTimeUseThisSkill = gameNowMs;
                return true;
            }

            if (tid == 10 || tid == 11)
            {
                Service.gI().skill_not_focus(4);
                skill.lastTimeUseThisSkill = gameNowMs;
                return true;
            }

            int maxTargets = System.Math.Clamp(skill.maxFight, 1, 8);
            (int rx, int ry) = EffectiveSkillRange(skill);
            var vMob = new MyVector();
            vMob.addElement(primary);
            targetedMobIds?.Add(primary.mobId);

            if (maxTargets > 1 && allMobs != null)
            {
                for (int i = 0; i < allMobs.Count && vMob.size() < maxTargets; i++)
                {
                    Mob m = allMobs[i];
                    if (m.mobId == primary.mobId) continue;
                    (int mx, int my) = MobAnchor(m);
                    if (!tdltWide && (System.Math.Abs(mx - me.cx) > rx + 8 || System.Math.Abs(my - me.cy) > ry + 6))
                        continue;
                    vMob.addElement(m);
                    targetedMobIds?.Add(m.mobId);
                }
            }

            Service.gI().sendPlayerAttack(vMob, new MyVector(), 1);
            skill.lastTimeUseThisSkill = gameNowMs;
            return true;
        }

        public static bool TryPickMatchingItem(Char me, UpSmProConfig cfg, UpSmProStats stats, bool tdltActive, bool hasMobInRange, out string rareMsg)
        {
            rareMsg = "";
            if (me == null || GameScr.vItemMap == null || GameOps.IsBagFull()) return false;
            int normalMaxDist = tdltActive ? (hasMobInRange ? 180 : 10_000) : 120;
            int rareMaxDist = tdltActive ? 10_000 : 120;
            ItemMap best = null;
            int bestDist = int.MaxValue;
            bool bestRare = false;
            bool bestGem = false;

            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                if (GameScr.vItemMap.elementAt(i) is not ItemMap it || it.template == null) continue;
                if (it.playerId != -1 && it.playerId != me.charID) continue;
                if (!ShouldPickItemMap(it, cfg, out bool isRare, out bool isGem)) continue;
                int dist = System.Math.Abs(me.cx - it.x) + System.Math.Abs(me.cy - it.y);
                int limit = (isRare || isGem) ? rareMaxDist : normalMaxDist;
                if (dist > limit) continue;
                if (isRare && !bestRare) { best = it; bestDist = dist; bestRare = true; bestGem = isGem; continue; }
                if (dist < bestDist) { best = it; bestDist = dist; bestRare = isRare; bestGem = isGem; }
            }

            if (best == null) return false;
            if (!ActionGate.TryPass(ActionChannel.Item)) return false;

            Service.gI().pickItem(best.itemMapID);
            if (bestGem) stats.RecordLoot(false, false, true);
            if (bestRare)
            {
                rareMsg = best.template?.name ?? $"Item #{best.template?.id}";
                stats.RecordLoot(true, false, false);
            }
            return true;
        }

        public static bool ShouldPickItemMap(ItemMap it, UpSmProConfig cfg, out bool isRare, out bool isGem)
        {
            isRare = false;
            isGem = false;
            int id = it.template.id;
            int type = it.template.type;

            if (id == 77 || id == 861) { isGem = true; return cfg.AutoPickGems || cfg.PickAll; }
            if (id == 188 || id == 189 || id == 190 || type == 9) return cfg.AutoPickGold || cfg.PickAll;
            if (id == UpSmProConfig.ItemGoldBar) { isRare = true; return true; }
            if (cfg.PickItemIds != null && cfg.PickItemIds.Contains(id)) return true;
            // Trang bị rơi (Áo 0, Quần 1, Găng 2, Giày 3, Rađa 4) -> nhặt để kiểm tra SKH / Sao trong túi
            if (type >= 0 && type <= 4 && (cfg.KeepAllSkh || cfg.MinKeepStars > 0)) return true;
            return cfg.PickAll;
        }

        public static int GetItemStarCount(Item item)
        {
            if (item?.itemOption == null) return 0;
            for (int i = 0; i < item.itemOption.Length; i++)
            {
                ItemOption opt = item.itemOption[i];
                if (opt?.optionTemplate != null && opt.optionTemplate.id == 107)
                    return opt.param;
            }
            return 0;
        }

        private static HashSet<int> ParseSlotIndices(string raw)
        {
            var set = new HashSet<int>();
            if (string.IsNullOrWhiteSpace(raw)) { set.Add(1); return set; }
            string[] parts = raw.Split(new[] { ',', ';', ' ' }, StringSplitOptions.RemoveEmptyEntries);
            for (int i = 0; i < parts.Length; i++)
                if (int.TryParse(parts[i], out int n) && n >= 1 && n <= 10) set.Add(n);
            if (set.Count == 0) set.Add(1);
            return set;
        }
    }
}
