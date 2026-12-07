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

        /// <summary>Hàm thuần tính hồi chiêu khớp Mod PC AutoCombatModule.GetSkillCooldown (test được bằng DST).</summary>
        public static long ComputeSkillCooldownMs(int skillTemplateId, int baseCooldownMs, string paceMode)
        {
            long cd = System.Math.Max(0L, baseCooldownMs);
            if (SlowExtraCdSkillIds.Contains(skillTemplateId))
                return cd + 500L;
            if (string.Equals(paceMode, "turbo", StringComparison.OrdinalIgnoreCase))
                return System.Math.Max(320L, cd + 10L);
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

        public static bool IsSkillReadyForPace(Char me, Skill s, string paceMode, long gameNowMs)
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
            long effectiveCd = ComputeSkillCooldownMs(s.template.id, s.coolDown, paceMode);
            return gameNowMs - s.lastTimeUseThisSkill >= effectiveCd;
        }

        public static Skill PickAttackSkill(Char me, UpSmProConfig cfg, long gameNowMs)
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
                if (!IsSkillReadyForPace(me, s, cfg.AttackPaceMode, gameNowMs)) continue;

                // Ưu tiên skill đặc biệt/đánh lan/đấm nhanh
                int score = s.maxFight * 100 - s.coolDown / 50;
                if (stype == 4) score += 250;
                if (PunchSkillIds.Contains(id)) score += 60;
                if (score > bestScore) { bestScore = score; best = s; }
            }

            // Fallback về đấm cơ bản nếu chưa chọn kịp hoặc hết KI cho skill mạnh
            if (best == null)
            {
                for (int i = 0; i < me.vSkill.size(); i++)
                {
                    if (me.vSkill.elementAt(i) is not Skill s || s.template == null) continue;
                    if (!PunchSkillIds.Contains(s.template.id)) continue;
                    if (IsSkillReadyForPace(me, s, cfg.AttackPaceMode, gameNowMs)) return s;
                }
            }
            return best;
        }

        public static bool IsMobAllowed(Mob m, UpSmProConfig cfg)
        {
            if (m == null || m.isDie || m.hp <= 0 || m.status == 0 || m.status == 1 || m.isMobMe) return false;
            if (cfg.SkipSuperMob && m.levelBoss > 0) return false;
            long maxHp = m.maxHp > 0 ? m.maxHp : m.hp;
            if (cfg.MinMobHp > 0 && maxHp < cfg.MinMobHp) return false;
            if (cfg.MaxMobHp > 0 && maxHp > cfg.MaxMobHp) return false;
            if (!string.IsNullOrEmpty(cfg.TargetMobName))
            {
                string mName = m.getTemplate()?.name ?? m.mobName ?? "";
                if (!ModConfig.Fold(mName).Contains(ModConfig.Fold(cfg.TargetMobName), StringComparison.Ordinal))
                    return false;
            }
            return true;
        }

        public static List<Mob> CollectValidMobs(UpSmProConfig cfg)
        {
            var list = new List<Mob>(16);
            if (GameScr.vMob == null) return list;
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                if (GameScr.vMob.elementAt(i) is Mob m && IsMobAllowed(m, cfg))
                    list.Add(m);
            }
            return list;
        }

        public static Mob PickBestMob(Char me, List<Mob> mobs)
        {
            if (me == null || mobs == null || mobs.Count == 0) return null;
            Mob best = null;
            int bestDist = int.MaxValue;
            for (int i = 0; i < mobs.Count; i++)
            {
                Mob m = mobs[i];
                int d = System.Math.Abs(me.cx - m.x) + System.Math.Abs(me.cy - m.y);
                if (d < bestDist) { bestDist = d; best = m; }
            }
            return best;
        }

        /// <summary>Tính tọa độ X đứng giữa cụm quái tối ưu cho Up Chay (giảm tối đa bước tele thừa).</summary>
        public static int ComputeClusterStandX(int meX, int primaryX, int primaryY, List<Mob> mobs, int rangePx)
        {
            if (mobs == null || mobs.Count <= 1) return primaryX;
            long sumX = primaryX;
            int count = 1;
            int span = System.Math.Clamp(rangePx * 2, 100, 320);
            for (int i = 0; i < mobs.Count; i++)
            {
                Mob m = mobs[i];
                if (System.Math.Abs(m.x - primaryX) <= span && System.Math.Abs(m.y - primaryY) <= 96)
                {
                    sumX += m.x;
                    count++;
                }
            }
            int center = (int)(sumX / count);
            if (System.Math.Abs(center - primaryX) > rangePx)
                center = primaryX + System.Math.Sign(center - primaryX) * rangePx;
            return center;
        }

        public static (int rangeX, int rangeY) EffectiveSkillRange(Skill s)
        {
            if (s == null) return (56, 56);
            int rx = s.dx > 0 ? System.Math.Clamp(s.dx * 5 / 3, 52, 340) : 56;
            int ry = s.dy > 0 ? System.Math.Clamp(s.dy * 5 / 3, 52, 220) : 56;
            if (s.template != null && PunchSkillIds.Contains(s.template.id))
            {
                rx = System.Math.Min(rx, 58);
                ry = System.Math.Min(ry, 58);
            }
            return (rx, ry);
        }

        public static bool FireFastAttack(Char me, Skill skill, Mob primary, List<Mob> allMobs, bool tdltWide, bool fastNoAnim, long gameNowMs)
        {
            if (me == null || skill?.template == null || primary == null) return false;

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

            if (maxTargets > 1 && allMobs != null)
            {
                for (int i = 0; i < allMobs.Count && vMob.size() < maxTargets; i++)
                {
                    Mob m = allMobs[i];
                    if (m.mobId == primary.mobId) continue;
                    if (!tdltWide && (System.Math.Abs(m.x - me.cx) > rx + 40 || System.Math.Abs(m.y - me.cy) > ry + 40))
                        continue;
                    vMob.addElement(m);
                }
            }

            Service.gI().sendPlayerAttack(vMob, new MyVector(), 1);
            skill.lastTimeUseThisSkill = gameNowMs;
            return true;
        }

        public static bool TryPickMatchingItem(Char me, UpSmProConfig cfg, UpSmProStats stats, bool tdltActive, out string rareMsg)
        {
            rareMsg = "";
            if (me == null || GameScr.vItemMap == null || GameOps.IsBagFull()) return false;
            int maxDist = tdltActive ? 10_000 : 120;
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
                if (dist > maxDist) continue;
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
