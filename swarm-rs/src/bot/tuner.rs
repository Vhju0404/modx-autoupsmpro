use crate::bot::combat::SLOW_EXTRA_CD_IDS;

pub const INITIAL_EXTRA_MARGIN_MS: i64 = 64;
pub const MIN_EXTRA_MARGIN_MS: i64 = 4;
pub const MAX_EXTRA_MARGIN_MS: i64 = 140;
pub const HARD_MIN_AUTO_CD_MS: i64 = 304;

/// AIMD Auto-Tuner nhịp đánh sát trần theo server ACK thật (-9 mob HP / -12 mob die / 45 miss).
/// - Khởi đầu margin +64ms sát trần thực tế TeaMobi (Liên Hoàn 330ms -> 394ms, Đấm 300ms -> 364ms) để gần như 0 miss lúc khởi động.
/// - Tự siết dần xuống sát trần vật lý của server + ping hiện tại sau mỗi chuỗi đòn dính sạch.
/// - Giữ margin đã học qua các lần đổi khu trên cùng server; accuracy tính theo cửa sổ trượt 64 đòn gần nhất.
/// - Khu vắng: hụt 1 phát nới +8ms ngay. Khu có người (vd acc phụ vào soi): bỏ qua 1 phát KS đơn lẻ,
///   nhưng nếu hụt >=2 phát liên tiếp hoặc trượt >=2/8 đòn gần nhất vẫn tự nới +8ms để không bị kẹt ở mốc trượt!
/// - Bỏ qua phạt trong 2s đầu mới vào map/khu; clear_pending khi cast buff/đợi quái/đổi khu để không phạt oan.
#[derive(Clone, Debug)]
pub struct AutoPacer {
    pub extra_margin_ms: i64,
    pending_sent_ms: Option<i64>,
    pub confirmed_hits: u64,
    pub missed_hits: u64,
    clean_streak: u32,
    miss_streak: u32,
    recent_miss_mask: u8, // 8-bit rolling window (1 = miss, 0 = hit)
    recent_samples: u8,
    acc_ring: u64,        // 64-bit rolling hit window (1 = confirmed, 0 = missed)
    acc_ring_len: u8,
    backoff_events: u32,
    pub last_effective_cd_ms: i64,
}

impl Default for AutoPacer {
    fn default() -> Self {
        Self {
            extra_margin_ms: INITIAL_EXTRA_MARGIN_MS,
            pending_sent_ms: None,
            confirmed_hits: 0,
            missed_hits: 0,
            clean_streak: 0,
            miss_streak: 0,
            recent_miss_mask: 0,
            recent_samples: 0,
            acc_ring: 0,
            acc_ring_len: 0,
            backoff_events: 0,
            last_effective_cd_ms: 0,
        }
    }
}

impl AutoPacer {
    pub fn reset_stats(&mut self) {
        self.pending_sent_ms = None;
        self.confirmed_hits = 0;
        self.missed_hits = 0;
        self.clean_streak = 0;
        self.miss_streak = 0;
        self.recent_miss_mask = 0;
        self.recent_samples = 0;
        self.acc_ring = 0;
        self.acc_ring_len = 0;
    }

    pub fn clear_pending(&mut self) {
        self.pending_sent_ms = None;
    }

    /// Xóa pending khi chuyển pha (Move/Wait/Combo) nhưng vẫn ghi nhận nếu đòn cuối ĐÃ được server xác nhận!
    pub fn clear_pending_preserve_confirmed(&mut self, last_confirm_ms: i64) {
        if let Some(prev_sent) = self.pending_sent_ms.take() {
            if last_confirm_ms >= prev_sent {
                self.confirmed_hits += 1;
                self.clean_streak += 1;
                self.miss_streak = 0;
                self.recent_miss_mask <<= 1;
                self.recent_samples = self.recent_samples.saturating_add(1).min(8);
                self.acc_ring = (self.acc_ring << 1) | 1;
                self.acc_ring_len = self.acc_ring_len.saturating_add(1).min(64);
            }
        }
    }

    pub fn reset_miss_streak(&mut self) {
        self.miss_streak = 0;
    }

    pub fn on_zone_change(&mut self) {
        self.pending_sent_ms = None;
        self.clean_streak = 0;
        self.miss_streak = 0;
        self.recent_miss_mask = 0;
        self.recent_samples = 0;
        self.backoff_events = 0;
        // Giữ nguyên mốc margin đã học trên cùng server (chỉ hạ nhẹ trần nếu bị đẩy quá cao > 100ms)
        if self.extra_margin_ms > 100 {
            self.extra_margin_ms = 96;
        }
    }

    pub fn compute_cooldown_ms(&self, tpl_id: i8, base_cd_ms: i32, pace_mode: &str) -> i64 {
        let cd = base_cd_ms.max(0) as i64;
        if SLOW_EXTRA_CD_IDS.contains(&tpl_id) {
            return cd + 500;
        }
        if pace_mode.eq_ignore_ascii_case("auto") {
            (cd + self.extra_margin_ms).max(HARD_MIN_AUTO_CD_MS)
        } else if pace_mode.eq_ignore_ascii_case("turbo") {
            (cd * 11 / 10).max(390)
        } else {
            (cd * 6 / 5).max(415)
        }
    }

    /// Đánh giá đòn trước (dựa vào `last_confirm_ms` từ server) và ghi nhận đòn vừa bắn.
    pub fn on_attack_sent(
        &mut self,
        now_ms: i64,
        last_confirm_ms: i64,
        effective_cd_ms: i64,
        auto_mode: bool,
        solo_zone: bool,
        in_warmup: bool,
    ) {
        self.last_effective_cd_ms = effective_cd_ms;
        if let Some(prev_sent) = self.pending_sent_ms {
            if now_ms - prev_sent >= 180 {
                if last_confirm_ms >= prev_sent {
                    self.confirmed_hits += 1;
                    self.clean_streak += 1;
                    self.miss_streak = 0;
                    self.recent_miss_mask <<= 1;
                    self.recent_samples = self.recent_samples.saturating_add(1).min(8);
                    self.acc_ring = (self.acc_ring << 1) | 1;
                    self.acc_ring_len = self.acc_ring_len.saturating_add(1).min(64);
                    if auto_mode {
                        let (needed, step) = match self.backoff_events {
                            0 => (8, 5),
                            1 => (14, 3),
                            _ => (24, 2),
                        };
                        if self.clean_streak >= needed {
                            self.clean_streak = 0;
                            self.extra_margin_ms = (self.extra_margin_ms - step).max(MIN_EXTRA_MARGIN_MS);
                            if self.backoff_events > 0 {
                                self.backoff_events -= 1;
                            }
                        }
                    }
                } else {
                    self.missed_hits += 1;
                    self.clean_streak = 0;
                    self.miss_streak = self.miss_streak.saturating_add(1);
                    self.recent_miss_mask = (self.recent_miss_mask << 1) | 1;
                    self.recent_samples = self.recent_samples.saturating_add(1).min(8);
                    self.acc_ring <<= 1;
                    self.acc_ring_len = self.acc_ring_len.saturating_add(1).min(64);
                    let window_misses = self.recent_miss_mask.count_ones();
                    let should_backoff = !in_warmup
                        && (solo_zone || self.miss_streak >= 2 || (self.recent_samples >= 4 && window_misses >= 2));
                    if auto_mode && should_backoff {
                        self.backoff_events = self.backoff_events.saturating_add(1).min(3);
                        self.extra_margin_ms = (self.extra_margin_ms + 8).min(MAX_EXTRA_MARGIN_MS);
                    }
                }
            }
        }
        self.pending_sent_ms = Some(now_ms);
    }

    pub fn accuracy_pct(&self) -> f64 {
        if self.acc_ring_len == 0 {
            100.0
        } else {
            let mask = if self.acc_ring_len >= 64 {
                u64::MAX
            } else {
                (1u64 << self.acc_ring_len) - 1
            };
            let ok = (self.acc_ring & mask).count_ones() as f64;
            ((ok * 100.0 / self.acc_ring_len as f64) * 10.0).round() / 10.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_pacer_tightens_on_clean_streak_and_handles_crowded_alt_properly() {
        let mut p = AutoPacer::default();
        assert_eq!(p.compute_cooldown_ms(17, 330, "auto"), 330 + INITIAL_EXTRA_MARGIN_MS);

        let mut now = 5_000i64;
        for _ in 0..9 {
            let eff = p.compute_cooldown_ms(17, 330, "auto");
            p.on_attack_sent(now, now - 10, eff, true, true, false);
            now += eff;
        }
        assert_eq!(p.confirmed_hits, 8);
        assert_eq!(p.extra_margin_ms, INITIAL_EXTRA_MARGIN_MS - 5);
        assert_eq!(p.accuracy_pct(), 100.0);

        // 1 phát KS đơn lẻ khi có acc phụ đứng xem (solo=false) KHÔNG phạt ngay
        let eff = p.compute_cooldown_ms(17, 330, "auto");
        p.on_attack_sent(now, 0, eff, true, false, false);
        assert_eq!(p.extra_margin_ms, INITIAL_EXTRA_MARGIN_MS - 5);
        now += eff;

        // Phát trượt thứ 2 liên tiếp dù có acc phụ đứng xem -> tự nới +8ms
        p.on_attack_sent(now, 0, eff, true, false, false);
        assert_eq!(p.extra_margin_ms, INITIAL_EXTRA_MARGIN_MS + 3);

        // Đổi khu giữ nguyên margin đã học (<=100ms), không tụt về mức miss lại
        let learned = p.extra_margin_ms;
        p.on_zone_change();
        assert_eq!(p.extra_margin_ms, learned);
        p.extra_margin_ms = 120;
        p.on_zone_change();
        assert_eq!(p.extra_margin_ms, 96);
    }

    #[test]
    fn auto_pacer_clamps_bounds_and_keeps_slow_extra_cd() {
        let mut p = AutoPacer::default();
        p.extra_margin_ms = MIN_EXTRA_MARGIN_MS;
        assert_eq!(p.compute_cooldown_ms(0, 300, "auto"), 304);
        assert_eq!(p.compute_cooldown_ms(17, 330, "auto"), 334);
        assert_eq!(p.compute_cooldown_ms(7, 5000, "auto"), 5500);

        p.extra_margin_ms = MAX_EXTRA_MARGIN_MS;
        assert_eq!(p.compute_cooldown_ms(17, 330, "auto"), 470);
    }

    #[test]
    fn clear_pending_preserve_confirmed_does_not_create_false_miss_on_next_shot() {
        let mut p = AutoPacer::default();
        p.on_attack_sent(1_000, 0, 400, true, true, false);
        p.clear_pending_preserve_confirmed(1_050);
        assert_eq!(p.confirmed_hits, 1);
        assert_eq!(p.missed_hits, 0);

        // Phát kế tiếp sau khi blink/buff xóa pending: không được tính là missed_hits mới
        let prev_confirmed = p.confirmed_hits;
        let prev_missed = p.missed_hits;
        p.on_attack_sent(1_500, 1_050, 400, true, true, false);
        assert_eq!(p.confirmed_hits, prev_confirmed);
        assert_eq!(p.missed_hits, prev_missed);

        // Phát kế tiếp nữa mà không có confirm mới -> lúc này mới tăng missed_hits thật
        p.on_attack_sent(1_950, 1_050, 400, true, true, false);
        assert_eq!(p.missed_hits, prev_missed + 1);
    }
}
