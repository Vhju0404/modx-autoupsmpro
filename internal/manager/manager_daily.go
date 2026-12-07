package manager

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"

	"auto-up-sm-pro/internal/model"
)

const (
	dailyPersistInterval  = 25 * time.Second
	maintPendingExpireGap = 3 * time.Hour
	dailyMaxTickDeltaSec  = 15
)

type dailyAccountRecord struct {
	CycleKey         string `json:"cycle_key"`
	Server           string `json:"server"`
	OnlineSec        int64  `json:"online_sec"`
	FirstStartUnix   int64  `json:"first_start_unix,omitempty"`
	LastTickUnix     int64  `json:"last_tick_unix,omitempty"`
	AutoStoppedCycle string `json:"auto_stopped_cycle,omitempty"`
}

type dailyPersistedState struct {
	Accounts          map[string]*dailyAccountRecord `json:"accounts"`
	MaintResetBySv    map[string]string              `json:"maint_reset_by_sv,omitempty"`
	MaintPendingBySv  map[string]int64               `json:"maint_pending_by_sv,omitempty"`
	MaintSawDropBySv  map[string]bool                `json:"maint_saw_drop_by_sv,omitempty"`
	LastMaintNoticeSv map[string]string              `json:"last_maint_notice_sv,omitempty"`
}

type dailyTracker struct {
	filePath     string
	state        dailyPersistedState
	lastSavedAt  time.Time
	dirty        bool
}

func newDailyTracker(dataDir string) *dailyTracker {
	dt := &dailyTracker{
		filePath: filepath.Join(dataDir, "daily_runtime.json"),
		state: dailyPersistedState{
			Accounts:          make(map[string]*dailyAccountRecord),
			MaintResetBySv:    make(map[string]string),
			MaintPendingBySv:  make(map[string]int64),
			MaintSawDropBySv:  make(map[string]bool),
			LastMaintNoticeSv: make(map[string]string),
		},
	}
	dt.load()
	return dt
}

func (d *dailyTracker) load() {
	raw, err := os.ReadFile(d.filePath)
	if err != nil || len(raw) == 0 {
		return
	}
	var st dailyPersistedState
	if err := json.Unmarshal(raw, &st); err != nil {
		return
	}
	if st.Accounts == nil {
		st.Accounts = make(map[string]*dailyAccountRecord)
	}
	if st.MaintResetBySv == nil {
		st.MaintResetBySv = make(map[string]string)
	}
	if st.MaintPendingBySv == nil {
		st.MaintPendingBySv = make(map[string]int64)
	}
	if st.MaintSawDropBySv == nil {
		st.MaintSawDropBySv = make(map[string]bool)
	}
	if st.LastMaintNoticeSv == nil {
		st.LastMaintNoticeSv = make(map[string]string)
	}
	d.state = st
}

func (d *dailyTracker) saveLocked(force bool) {
	if !d.dirty && !force {
		return
	}
	if !force && !d.lastSavedAt.IsZero() && time.Since(d.lastSavedAt) < dailyPersistInterval {
		return
	}
	raw, err := json.MarshalIndent(d.state, "", "  ")
	if err != nil {
		return
	}
	_ = os.MkdirAll(filepath.Dir(d.filePath), 0o755)
	tmp := d.filePath + ".tmp"
	if err := os.WriteFile(tmp, raw, 0o600); err != nil {
		return
	}
	if err := os.Rename(tmp, d.filePath); err != nil {
		_ = os.WriteFile(d.filePath, raw, 0o600)
		_ = os.Remove(tmp)
	}
	d.lastSavedAt = time.Now()
	d.dirty = false
}

// parseResetHHMM phân tích chuỗi "HH:MM" (mặc định 04:00 — ngay sau khung bảo trì TeaMobi 03:30–04:00).
func parseResetHHMM(raw string) (int, int) {
	var h, m int
	if _, err := fmt.Sscanf(strings.TrimSpace(raw), "%d:%d", &h, &m); err == nil && h >= 0 && h <= 23 && m >= 0 && m <= 59 {
		return h, m
	}
	return 4, 0
}

// ComputeDailyCycleKey trả về khóa chu kỳ ngày theo giờ sau bảo trì (mặc định 04:00).
// Ví dụ: trước 04:00 sáng ngày 08/12 vẫn tính chung chu kỳ "2026-12-07"; từ 04:00 trở đi sang "2026-12-08".
func ComputeDailyCycleKey(now time.Time, resetHHMM string) string {
	h, m := parseResetHHMM(resetHHMM)
	boundary := time.Date(now.Year(), now.Month(), now.Day(), h, m, 0, 0, now.Location())
	if now.Before(boundary) {
		return now.AddDate(0, 0, -1).Format("2006-01-02")
	}
	return now.Format("2006-01-02")
}

// upcomingMaintCycleKey chọn khóa chu kỳ sau khi bảo trì kết thúc (tránh reset lần 2 nếu server mở sớm lúc 03:58 trước 04:00).
func upcomingMaintCycleKey(now time.Time, resetHHMM string) string {
	h, m := parseResetHHMM(resetHHMM)
	boundary := time.Date(now.Year(), now.Month(), now.Day(), h, m, 0, 0, now.Location())
	if now.Before(boundary) && boundary.Sub(now) <= 90*time.Minute {
		return now.Format("2006-01-02")
	}
	return ComputeDailyCycleKey(now, resetHHMM)
}

func (d *dailyTracker) effectiveCycleLocked(server string, now time.Time, resetHHMM string) string {
	base := ComputeDailyCycleKey(now, resetHHMM)
	svKey := strings.ToLower(strings.TrimSpace(server))
	if maintKey, ok := d.state.MaintResetBySv[svKey]; ok && maintKey > base {
		return maintKey
	}
	return base
}

func (d *dailyTracker) ensureRecordLocked(accountID, server string, now time.Time, resetHHMM string) *dailyAccountRecord {
	svKey := strings.ToLower(strings.TrimSpace(server))
	cycle := d.effectiveCycleLocked(svKey, now, resetHHMM)
	rec, ok := d.state.Accounts[accountID]
	if !ok {
		rec = &dailyAccountRecord{
			CycleKey: cycle,
			Server:   svKey,
		}
		d.state.Accounts[accountID] = rec
		d.dirty = true
		return rec
	}
	if rec.Server != svKey && svKey != "" {
		rec.Server = svKey
		d.dirty = true
	}
	if rec.CycleKey != cycle {
		rec.CycleKey = cycle
		rec.OnlineSec = 0
		rec.FirstStartUnix = 0
		rec.LastTickUnix = 0
		rec.AutoStoppedCycle = ""
		d.dirty = true
	}
	return rec
}

// RecordServerMaintenance đánh dấu cụm server vừa phát thông báo bảo trì trong game.
func (m *Manager) RecordServerMaintenance(accountID, notice string) {
	cfg := m.store.GetSettings()
	if !cfg.AutoDetectMaintenance || m.daily == nil {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	svKey := strings.ToLower(strings.TrimSpace(acc.Server))
	now := time.Now()
	cleanNotice := strings.TrimSpace(notice)
	if rs := []rune(cleanNotice); len(rs) > 100 {
		cleanNotice = string(rs[:100])
	}

	accs := m.store.GetAccounts()
	logged := false
	m.mu.Lock()
	// Kiểm tra có acc nào trên cụm server này đang thực sự ở trong world không:
	// - Nếu đang ở trong world (vd "Server sẽ bảo trì sau 10 phút"): giữ sawDrop=false cho tới khi server thật sự rớt mạng.
	// - Nếu không có acc nào đang ở trong world (vd kẹt màn hình login "Server đang bảo trì"): đánh dấu sawDrop=true luôn để khi vào lại map sẽ reset.
	anyInWorld := false
	for _, a := range accs {
		if !strings.EqualFold(a.Server, svKey) {
			continue
		}
		if rt, ex := m.runtimes[a.ID]; ex && rt.Status == "running" && rt.Connected && rt.MapID >= 0 {
			anyInWorld = true
			break
		}
	}
	prevTs := m.daily.state.MaintPendingBySv[svKey]
	if prevTs == 0 || now.Sub(time.Unix(prevTs, 0)) > 15*time.Minute {
		m.daily.state.MaintPendingBySv[svKey] = now.Unix()
		m.daily.state.MaintSawDropBySv[svKey] = !anyInWorld
		m.daily.state.LastMaintNoticeSv[svKey] = cleanNotice
		m.daily.dirty = true
		m.daily.saveLocked(true)
		logged = true
	} else if !anyInWorld && !m.daily.state.MaintSawDropBySv[svKey] {
		m.daily.state.MaintSawDropBySv[svKey] = true
		m.daily.dirty = true
		m.daily.saveLocked(true)
	}
	m.mu.Unlock()

	if logged {
		m.addLog("WARN", strings.ToUpper(svKey),
			fmt.Sprintf("🛠 Bắt được thông báo bảo trì (%s) — sẽ tự reset giờ online ngày khi server mở lại", cleanNotice))
	}
}

// noteAccountDisconnectedForMaint đánh dấu server có rớt kết nối trong thời gian bảo trì.
func (m *Manager) noteAccountDisconnectedForMaint(accountID string) {
	if m.daily == nil {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	svKey := strings.ToLower(strings.TrimSpace(acc.Server))
	now := time.Now()
	m.mu.Lock()
	if ts := m.daily.state.MaintPendingBySv[svKey]; ts > 0 && now.Sub(time.Unix(ts, 0)) <= maintPendingExpireGap {
		m.daily.state.MaintSawDropBySv[svKey] = true
		m.daily.dirty = true
	}
	m.mu.Unlock()
}

// maybeCompleteMaintResetLocked kiểm tra nếu server đã mở lại sau bảo trì thì reset toàn bộ giờ ngày của cụm server đó.
func (m *Manager) maybeCompleteMaintResetLocked(svKey string, now time.Time, resetHHMM string) (bool, string) {
	ts := m.daily.state.MaintPendingBySv[svKey]
	if ts == 0 {
		return false, ""
	}
	since := now.Sub(time.Unix(ts, 0))
	if since > maintPendingExpireGap {
		delete(m.daily.state.MaintPendingBySv, svKey)
		delete(m.daily.state.MaintSawDropBySv, svKey)
		m.daily.dirty = true
		return false, ""
	}
	// Bắt buộc phải thực sự có rớt kết nối/chặn login bảo trì (sawDrop==true) mới reset khi server mở lại
	if !m.daily.state.MaintSawDropBySv[svKey] {
		return false, ""
	}
	newCycle := upcomingMaintCycleKey(now, resetHHMM)
	delete(m.daily.state.MaintPendingBySv, svKey)
	delete(m.daily.state.MaintSawDropBySv, svKey)
	m.daily.state.MaintResetBySv[svKey] = newCycle

	for accID, rec := range m.daily.state.Accounts {
		if strings.EqualFold(rec.Server, svKey) {
			rec.CycleKey = newCycle
			rec.OnlineSec = 0
			rec.FirstStartUnix = 0
			rec.LastTickUnix = 0
			rec.AutoStoppedCycle = ""
			if rt, ok := m.runtimes[accID]; ok {
				rt.DailyOnlineSec = 0
				rt.DailyLimitHit = false
			}
		}
	}
	m.daily.dirty = true
	m.daily.saveLocked(true)
	return true, newCycle
}

// TickDailyLimits cộng dồn giờ online thực tế từng acc, xử lý reset sau bảo trì và tự tắt acc khi chạm giới hạn giờ ngày.
func (m *Manager) TickDailyLimits() {
	if m.daily == nil {
		return
	}
	cfg := m.store.GetSettings()
	accs := m.store.GetAccounts()
	now := time.Now()
	nowUnix := now.Unix()
	limitSec := int64(cfg.MaxOnlineMinutes) * 60

	type stopReq struct {
		id       string
		username string
		reason   string
	}
	var toStop []stopReq
	var maintResetLogs []string

	m.mu.Lock()
	for _, a := range accs {
		svKey := strings.ToLower(strings.TrimSpace(a.Server))
		rt := m.runtimes[a.ID]
		isOnline := rt != nil && rt.Status == "running" && rt.Connected && rt.MapID >= 0

		if isOnline && cfg.AutoDetectMaintenance {
			if resetDone, cyc := m.maybeCompleteMaintResetLocked(svKey, now, cfg.DailyResetTime); resetDone {
				maintResetLogs = append(maintResetLogs,
					fmt.Sprintf("🔄 Server %s đã mở lại sau bảo trì → reset giờ online ngày (chu kỳ %s)", strings.ToUpper(svKey), cyc))
			}
		}

		rec := m.daily.ensureRecordLocked(a.ID, svKey, now, cfg.DailyResetTime)
		if isOnline {
			if rec.FirstStartUnix == 0 {
				rec.FirstStartUnix = nowUnix
			}
			delta := int64(4)
			if rec.LastTickUnix > 0 {
				d := nowUnix - rec.LastTickUnix
				if d > 0 && d <= dailyMaxTickDeltaSec {
					delta = d
				} else if d <= 0 {
					delta = 0
				}
			}
			if delta > 0 {
				rec.OnlineSec += delta
				m.daily.dirty = true
			}
			rec.LastTickUnix = nowUnix
		} else {
			rec.LastTickUnix = 0
		}

		if rt != nil {
			m.applyDailyFieldsToRuntimeLocked(rt, rec, limitSec, now)
		}

		if limitSec > 0 && rec.OnlineSec >= limitSec && rt != nil && (rt.Status == "running" || rt.Status == "starting") {
			rec.AutoStoppedCycle = rec.CycleKey
			m.daily.dirty = true
			toStop = append(toStop, stopReq{
				id:       a.ID,
				username: a.Username,
				reason:   fmt.Sprintf("đủ %s online trong ngày (reset sau %s)", formatHoursMins(limitSec), cfg.DailyResetTime),
			})
		}
	}
	m.daily.saveLocked(len(toStop) > 0)
	m.mu.Unlock()

	for _, msg := range maintResetLogs {
		m.addLog("INFO", "BẢO TRÌ", msg)
	}
	for _, st := range toStop {
		m.stopOneInternal(st.id, st.reason, false)
		m.addLog("INFO", st.username, "⏰ Tự tắt acc: "+st.reason)
		m.sendTelegramAlert(fmt.Sprintf("⏰ [MOD X UpSM Pro] %s đã %s — tự tắt acc.", st.username, st.reason))
	}
	if len(toStop) > 0 || len(maintResetLogs) > 0 {
		m.emitState()
	}
}

func (m *Manager) applyDailyFieldsToRuntimeLocked(rt *model.AccountRuntime, rec *dailyAccountRecord, limitSec int64, now time.Time) {
	rt.DailyOnlineSec = rec.OnlineSec
	rt.DailyLimitSec = limitSec
	rt.DailyLimitHit = limitSec > 0 && rec.OnlineSec >= limitSec
	if limitSec > 0 && rec.OnlineSec < limitSec && (rt.Status == "running" || rt.Status == "starting") {
		rem := time.Duration(limitSec-rec.OnlineSec) * time.Second
		rt.DailyOffAt = now.Add(rem).Format("15:04")
	} else {
		rt.DailyOffAt = ""
	}
}

// HasReachedDailyLimit trả về true nếu acc đã chạm giới hạn giờ online của chu kỳ hôm nay.
func (m *Manager) HasReachedDailyLimit(accountID string) bool {
	if m.daily == nil {
		return false
	}
	cfg := m.store.GetSettings()
	limitSec := int64(cfg.MaxOnlineMinutes) * 60
	if limitSec <= 0 {
		return false
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return false
	}
	now := time.Now()
	m.mu.Lock()
	defer m.mu.Unlock()
	rec := m.daily.ensureRecordLocked(accountID, acc.Server, now, cfg.DailyResetTime)
	return rec.OnlineSec >= limitSec
}

// ResetDailyTime đặt lại đồng hồ online ngày về 0 cho 1 acc hoặc "all".
func (m *Manager) ResetDailyTime(accountID string) int {
	if m.daily == nil {
		return 0
	}
	cfg := m.store.GetSettings()
	accs := m.store.GetAccounts()
	now := time.Now()
	limitSec := int64(cfg.MaxOnlineMinutes) * 60
	count := 0

	m.mu.Lock()
	for _, a := range accs {
		if accountID != "" && accountID != "all" && a.ID != accountID {
			continue
		}
		rec := m.daily.ensureRecordLocked(a.ID, a.Server, now, cfg.DailyResetTime)
		rec.OnlineSec = 0
		rec.FirstStartUnix = 0
		rec.LastTickUnix = 0
		rec.AutoStoppedCycle = ""
		if rt, ok := m.runtimes[a.ID]; ok {
			m.applyDailyFieldsToRuntimeLocked(rt, rec, limitSec, now)
		}
		count++
	}
	if count > 0 {
		m.daily.dirty = true
		m.daily.saveLocked(true)
	}
	m.mu.Unlock()

	if count > 0 {
		targetLbl := "toàn dàn"
		if accountID != "" && accountID != "all" {
			if a, ok := m.store.GetAccountByID(accountID); ok {
				targetLbl = a.Username
			}
		}
		m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("↺ Đã reset đồng hồ online ngày cho %s (%d acc)", targetLbl, count))
		m.emitState()
	}
	return count
}

func (d *dailyTracker) readSnapshotLocked(accountID, server string, now time.Time, resetHHMM string, limitSec int64, running bool) (onlineSec int64, limitHit bool, offAt string) {
	svKey := strings.ToLower(strings.TrimSpace(server))
	cycle := d.effectiveCycleLocked(svKey, now, resetHHMM)
	if rec, ok := d.state.Accounts[accountID]; ok && rec.CycleKey == cycle {
		onlineSec = rec.OnlineSec
	}
	limitHit = limitSec > 0 && onlineSec >= limitSec
	if limitSec > 0 && onlineSec < limitSec && running {
		rem := time.Duration(limitSec-onlineSec) * time.Second
		offAt = now.Add(rem).Format("15:04")
	}
	return onlineSec, limitHit, offAt
}

func formatHoursMins(sec int64) string {
	if sec < 60 {
		return fmt.Sprintf("%ds", sec)
	}
	h := sec / 3600
	min := (sec % 3600) / 60
	if h > 0 && min > 0 {
		return fmt.Sprintf("%dg%02dp", h, min)
	}
	if h > 0 {
		return fmt.Sprintf("%dg", h)
	}
	return fmt.Sprintf("%dp", min)
}
