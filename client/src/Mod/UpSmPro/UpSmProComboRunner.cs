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
        /// <summary>Ngưỡng % HP hoặc KI để cơ chế ẩn Namek tự buff Trị thương (skill 7) lên bản thân.</summary>
        public const int NamekSelfHealThresholdPct = 80;
        /// <summary>Ngưỡng khẩn cấp P0.5: tự buff Trị thương ngay cả khi đang chạy map / né Boss / chờ ổn định khu.</summary>
        public const int NamekEmergencyHpPct = 45;

        private bool chargingTtnl;
        private long chargeStartedAtMs;
        private long lastChargeTickMs;
        private long lastSelfHealAtMs;
        private Skill pendingSelfHealSkill;
        private long pendingSelfHealFireAtMs;
        private long postHealHoldUntilMs;
        private Skill healVerifySkill;
        private long healVerifyAtMs;
        private long healPreHp;
        private long healPreMp;
        private bool healRetryUsed;

        public bool IsChargingTtnl => chargingTtnl;
        public bool LastWasNamekSelfHeal { get; private set; }

        public static bool ShouldNamekSelfHeal(int gender, long hp, long hpFull, long mp, long mpFull)
        {
            if (gender != 1 || hp <= 0) return false;
            bool lowHp = hpFull > 0 && hp * 100L <= hpFull * NamekSelfHealThresholdPct;
            bool lowMp = mpFull > 0 && mp * 100L <= mpFull * NamekSelfHealThresholdPct;
            return lowHp || lowMp;
        }

        public static bool ShouldNamekEmergencyHeal(int gender, long hp, long hpFull)
            => gender == 1 && hp > 0 && hpFull > 0 && hp * 100L <= hpFull * NamekEmergencyHpPct;

        public static bool HasNamekSelfHealLearned(Char me)
        {
            if (me == null || me.cgender != 1 || me.vSkill == null) return false;
            for (int i = 0; i < me.vSkill.size(); i++)
                if (me.vSkill.elementAt(i) is Skill s && s.template != null && s.template.id == 7)
                    return true;
            return false;
        }

        public void Reset()
        {
            chargingTtnl = false;
            LastWasNamekSelfHeal = false;
            chargeStartedAtMs = 0;
            lastChargeTickMs = 0;
            pendingSelfHealSkill = null;
            pendingSelfHealFireAtMs = 0;
            postHealHoldUntilMs = 0;
            healVerifySkill = null;
            healVerifyAtMs = 0;
        }

        /// <summary>P0.5 khẩn cấp: Namek tụt HP <= 45% tự kích Trị thương ngay, không đợi ổn định khu.</summary>
        public bool TryEmergencyNamekHeal(Char me, UpSmProConfig cfg, long nowMs, long gameNowMs)
        {
            LastWasNamekSelfHeal = false;
            if (me?.vSkill == null) return false;
            MaybeVerifyLastHeal(me, nowMs);
            if (pendingSelfHealSkill != null)
                return StepPendingSelfHeal(me, nowMs, gameNowMs);
            if (TileMap.isOfflineMap() || !ShouldNamekEmergencyHeal(me.cgender, me.cHP, me.cHPFull))
                return false;
            return TryNamekSelfHeal(me, cfg, nowMs, gameNowMs);
        }

        /// <summary>Đánh giá trạng thái xác nhận Trị thương: 1=đã hồi (xác nhận sớm), 0=đang chờ, -1=quá hạn chưa hồi.</summary>
        public static int EvaluateHealVerify(long hp, long hpFull, long mp, long mpFull, long preHp, long preMp, long nowMs, long verifyAtMs)
        {
            bool hpGained = hp > preHp + System.Math.Max(1L, hpFull / 20L);
            bool mpGained = mp > preMp + System.Math.Max(1L, mpFull / 20L);
            if (hpGained || mpGained) return 1;
            return nowMs < verifyAtMs ? 0 : -1;
        }

        private void ClearHealVerify()
        {
            healVerifySkill = null;
            healVerifyAtMs = 0;
        }

        private void MaybeVerifyLastHeal(Char me, long nowMs)
        {
            if (healVerifySkill == null) return;
            int verdict = EvaluateHealVerify(me.cHP, me.cHPFull, me.cMP, me.cMPFull, healPreHp, healPreMp, nowMs, healVerifyAtMs);
            if (verdict == 0) return;
            Skill sk = healVerifySkill;
            ClearHealVerify();
            if (verdict > 0)
            {
                healRetryUsed = false;
            }
            else if (!healRetryUsed && ShouldNamekSelfHeal(me.cgender, me.cHP, me.cHPFull, me.cMP, me.cMPFull))
            {
                healRetryUsed = true;
                lastSelfHealAtMs = 0;
                sk.lastTimeUseThisSkill = 0;
            }
        }

        private bool StepPendingSelfHeal(Char me, long nowMs, long gameNowMs)
        {
            if (pendingSelfHealSkill == null) return false;
            if (TileMap.isOfflineMap() || me.cHP <= 0 || me.isDie)
            {
                pendingSelfHealSkill = null;
                pendingSelfHealFireAtMs = 0;
                return false;
            }
            if (nowMs < pendingSelfHealFireAtMs) return true;
            Skill armed = pendingSelfHealSkill;
            pendingSelfHealSkill = null;
            pendingSelfHealFireAtMs = 0;
            return SendSelfHealPacket(me, armed, nowMs, gameNowMs);
        }

        public bool TryRunSupportSkill(Char me, UpSmProConfig cfg, long nowMs, long gameNowMs)
        {
            LastWasNamekSelfHeal = false;
            if (me?.vSkill == null) return false;
            MaybeVerifyLastHeal(me, nowMs);

            // Pha 2 của Namek tự hồi sinh: sau khi selectSkill(7) đã ổn định 500ms -> gửi đúng 4 byte cmd -60 (charID)
            if (pendingSelfHealSkill != null)
                return StepPendingSelfHeal(me, nowMs, gameNowMs);

            if (nowMs < postHealHoldUntilMs)
                return true;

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

            // Cơ chế ẩn: acc Namek (cgender == 1) có học Trị thương (ID 7) sẽ luôn tự buff lên bản thân
            // khi tụt HP hoặc KI <= 80% để hồi cả Máu & KI, không cần tick trong Combo 27 Skill.
            if (TryNamekSelfHeal(me, cfg, nowMs, gameNowMs))
                return true;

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
                        ClearHealVerify();
                        chargingTtnl = true;
                        chargeStartedAtMs = nowMs;
                        lastChargeTickMs = nowMs;
                        return true;

                    case 7: // Trị thương (khi HP hoặc KI <= 80%)
                        if ((me.cHPFull <= 0 || me.cHP * 100L > me.cHPFull * NamekSelfHealThresholdPct)
                            && (me.cMPFull <= 0 || me.cMP * 100L > me.cMPFull * NamekSelfHealThresholdPct))
                            continue;
                        return CastSelfHeal(me, s, cfg.AttackPaceMode, nowMs, gameNowMs);

                    case 14: // Tự phát nổ (chỉ kích khi người dùng chủ động tick ID 14 trong slots)
                        if (!allowById) continue;
                        return CastSupport(me, s, 7, gameNowMs);
                }
            }
            return false;
        }

        private bool TryNamekSelfHeal(Char me, UpSmProConfig cfg, long nowMs, long gameNowMs)
        {
            if (TileMap.isOfflineMap() || !ShouldNamekSelfHeal(me.cgender, me.cHP, me.cHPFull, me.cMP, me.cMPFull))
                return false;

            for (int i = 0; i < me.vSkill.size(); i++)
            {
                if (me.vSkill.elementAt(i) is not Skill s || s.template == null || s.template.id != 7) continue;
                if (!UpSmProCombatHelper.IsSkillReadyForPace(me, s, cfg.AttackPaceMode, gameNowMs))
                    return false;
                return CastSelfHeal(me, s, cfg.AttackPaceMode, nowMs, gameNowMs);
            }
            return false;
        }

        private bool CastSelfHeal(Char me, Skill s, string paceMode, long nowMs, long gameNowMs)
        {
            long effCd = UpSmProCombatHelper.ComputeSkillCooldownMs(7, s.coolDown, paceMode);
            if (lastSelfHealAtMs > 0 && nowMs - lastSelfHealAtMs < effCd)
                return false;
            if (!ActionGate.TryPass(ActionChannel.Combat)) return false;
            if (me.myskill == null || me.myskill.template == null || me.myskill.template.id != 7)
            {
                // Pha 1: chọn skill 7 trước và giữ nhịp 500ms (vượt CD skill đánh trước đó + RTT server TeaMobi)
                me.myskill = s;
                Service.gI().selectSkill(7);
                pendingSelfHealSkill = s;
                pendingSelfHealFireAtMs = nowMs + 500L;
                return true;
            }
            return SendSelfHealPacket(me, s, nowMs, gameNowMs);
        }

        private bool SendSelfHealPacket(Char me, Skill s, long nowMs, long gameNowMs)
        {
            // TeaMobi server đọc lặp readInt() trên cmd -60; gửi kèm 1 byte cdir gây EOF trước khi hồi máu/KI.
            // Gửi đúng 4 byte charID của bản thân (đã xác minh live sv7 hồi cả HP & KI + chat "Cám ơn").
            Message msg = null;
            try
            {
                msg = new Message((sbyte)(-60));
                msg.writer().writeInt(me.charID);
                Session_ME.gI().sendMessage(msg);
            }
            catch
            {
                return false;
            }
            finally
            {
                msg?.cleanup();
            }
            healPreHp = me.cHP;
            healPreMp = me.cMP;
            healVerifySkill = s;
            healVerifyAtMs = nowMs + 1800L;
            s.lastTimeUseThisSkill = gameNowMs;
            lastSelfHealAtMs = nowMs;
            postHealHoldUntilMs = nowMs + 180L;
            LastWasNamekSelfHeal = true;
            return true;
        }

        private bool CastSupport(Char me, Skill s, sbyte status, long gameNowMs)
        {
            if (!ActionGate.TryPass(ActionChannel.Combat)) return false;
            SelectIfNeeded(me, s);
            Service.gI().skill_not_focus(status);
            s.lastTimeUseThisSkill = gameNowMs;
            ClearHealVerify();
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
