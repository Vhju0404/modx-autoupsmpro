using System;
using ModKit;

namespace Mod.UpSmPro
{
    /// <summary>
    /// Bộ chạy 8 chiêu hỗ trợ / buff chuẩn TeaMobi v250:
    /// 6 (Thái Dương Hạ San), 7 (Trị thương), 8 (Tái tạo năng lượng 1->2->3),
    /// 12 (Đẻ trứng), 13 (Biến khỉ), 14 (Tự phát nổ), 19 (Khiên năng lượng), 21 (Huýt sáo).
    /// </summary>
    public sealed class UpSmProComboRunner
    {
        private bool chargingTtnl;
        private long chargeStartedAtMs;
        private long lastChargeTickMs;

        public bool IsChargingTtnl => chargingTtnl;

        public void Reset()
        {
            chargingTtnl = false;
            chargeStartedAtMs = 0;
            lastChargeTickMs = 0;
        }

        public bool TryRunSupportSkill(Char me, UpSmProConfig cfg, long nowMs, long gameNowMs)
        {
            if (me?.vSkill == null) return false;

            // Nếu đang gồng TTNL (skill 8)
            if (chargingTtnl)
            {
                bool full = me.cHP >= me.cHPFull * 92 / 100 && me.cMP >= me.cMPFull * 92 / 100;
                if (full || nowMs - chargeStartedAtMs >= 5500L)
                {
                    Service.gI().skill_not_focus(3);
                    chargingTtnl = false;
                    return true;
                }
                if (nowMs - lastChargeTickMs >= 950L)
                {
                    lastChargeTickMs = nowMs;
                    Service.gI().skill_not_focus(2);
                }
                return true;
            }

            // Chỉ kích hoạt skill hỗ trợ khi người dùng chọn mode "all" hoặc tick đúng ID trong "slots"
            bool allowAll = cfg.AttackSkillMode == "all";
            bool allowById = cfg.AttackSkillMode == "slots" && cfg.AttackSkillIds != null && cfg.AttackSkillIds.Count > 0;
            if (!allowAll && !allowById) return false;

            for (int i = 0; i < me.vSkill.size(); i++)
            {
                if (me.vSkill.elementAt(i) is not Skill s || s.template == null) continue;
                int id = s.template.id;
                if (!UpSmProCombatHelper.SupportSkillIds.Contains(id)) continue;
                if (allowById && !cfg.AttackSkillIds.Contains(id)) continue;
                if (!UpSmProCombatHelper.IsSkillReadyForPace(me, s, cfg.AttackPaceMode, gameNowMs)) continue;

                switch (id)
                {
                    case 19: // Khiên năng lượng
                        if (me.protectEff) continue;
                        return CastSupport(me, s, 9, gameNowMs);

                    case 13: // Biến hình khỉ (Xayda)
                        if (me.isMonkey == 1) continue;
                        return CastSupport(me, s, 6, gameNowMs);

                    case 12: // Đẻ trứng (Namek)
                        if (me.mobMe != null) continue;
                        return CastSupport(me, s, 8, gameNowMs);

                    case 21: // Huýt sáo (Xayda)
                        return CastSupport(me, s, 10, gameNowMs);

                    case 6: // Thái Dương Hạ San (Trái Đất)
                        return CastSupport(me, s, 0, gameNowMs);

                    case 8: // Tái tạo năng lượng (khi HP/MP < 60%)
                        if (me.cHPFull > 0 && me.cHP * 100L / me.cHPFull > 60 && me.cMPFull > 0 && me.cMP * 100L / me.cMPFull > 60)
                            continue;
                        SelectIfNeeded(me, s);
                        Service.gI().skill_not_focus(1);
                        s.lastTimeUseThisSkill = gameNowMs;
                        chargingTtnl = true;
                        chargeStartedAtMs = nowMs;
                        lastChargeTickMs = nowMs;
                        return true;

                    case 7: // Trị thương (Namek, khi HP < 65%)
                        if (me.cHPFull > 0 && me.cHP * 100L / me.cHPFull > 65) continue;
                        SelectIfNeeded(me, s);
                        var vSelf = new MyVector();
                        vSelf.addElement(me);
                        Service.gI().sendPlayerAttack(new MyVector(), vSelf, 2);
                        s.lastTimeUseThisSkill = gameNowMs;
                        return true;

                    case 14: // Tự phát nổ (chỉ kích khi người dùng chủ động tick ID 14 trong slots)
                        if (!allowById) continue;
                        return CastSupport(me, s, 7, gameNowMs);
                }
            }
            return false;
        }

        private static bool CastSupport(Char me, Skill s, sbyte status, long gameNowMs)
        {
            if (!ActionGate.TryPass(ActionChannel.Combat)) return false;
            SelectIfNeeded(me, s);
            Service.gI().skill_not_focus(status);
            s.lastTimeUseThisSkill = gameNowMs;
            return true;
        }

        private static void SelectIfNeeded(Char me, Skill s)
        {
            if (me.myskill == null || me.myskill.template == null || me.myskill.template.id != s.template.id)
            {
                me.myskill = s;
                Service.gI().selectSkill(s.template.id);
            }
        }
    }
}
