package manager

import (
	"fmt"
	"strings"
	"time"

	"auto-up-sm-pro/internal/desktop"
	"auto-up-sm-pro/internal/model"
	"auto-up-sm-pro/internal/socket"
)

func (m *Manager) Snapshot() model.AppStateSnapshot {
	accs := m.store.GetAccounts()
	servers := m.store.GetServers()
	proxies := m.store.GetProxies()
	cfg := m.store.GetSettings()

	svMap := make(map[string]string, len(servers))
	for _, s := range servers {
		svMap[strings.ToLower(s.ID)] = s.Name
	}

	m.mu.RLock()
	rows := make([]model.AccountRow, 0, len(accs))
	summary := model.FleetSummary{
		TotalAccounts:     len(accs),
		FlashProxyEnabled: cfg.FlashProxy.Enabled || cfg.DefaultProxyMode == "flash",
	}
	now := time.Now()
	for _, exp := range m.bossZones {
		if exp.After(now) {
			summary.ActiveBossZones++
		}
	}

	for i, a := range accs {
		var rt model.AccountRuntime
		if ex, ok := m.runtimes[a.ID]; ok {
			rt = *ex
			if len(ex.LearnedSkills) > 0 {
				rt.LearnedSkills = append([]model.SkillInfo(nil), ex.LearnedSkills...)
			}
			if len(ex.RecentEvents) > 0 {
				rt.RecentEvents = append([]string(nil), ex.RecentEvents...)
			}
			if len(ex.Stats.MobBreakdown) > 0 {
				rt.Stats.MobBreakdown = append([]model.MobTypeStat(nil), ex.Stats.MobBreakdown...)
			}
		} else {
			rt = model.AccountRuntime{AccountID: a.ID, Status: "stopped", MapID: -1, ZoneID: -1}
		}
		if m.daily != nil {
			limitSec := int64(cfg.MaxOnlineMinutes) * 60
			onlineSec, hit, offAt := m.daily.readSnapshotLocked(a.ID, a.Server, now, cfg.DailyResetTime, limitSec, rt.Status == "running" || rt.Status == "starting")
			rt.DailyOnlineSec = onlineSec
			rt.DailyLimitSec = limitSec
			rt.DailyLimitHit = hit
			rt.DailyOffAt = offAt
		}
		if rt.Status == "running" || rt.Status == "starting" {
			summary.RunningCount++
			if rt.RunningMode == "headless" {
				summary.HeadlessCount++
			} else {
				summary.VisibleCount++
			}
			summary.TotalPowerPerHour += rt.Stats.PowerPerHour
			summary.TotalGoldPerHour += rt.Stats.GoldPerHour
			summary.TotalGainedPower += rt.Stats.GainedPower
			summary.TotalGainedGold += rt.Stats.GainedGold
			summary.TotalLootSKH += rt.Stats.LootSKH
			summary.TotalLootStar += rt.Stats.LootStar
			summary.TotalRamMB += rt.RamMB
		}
		svName := svMap[strings.ToLower(a.Server)]
		if svName == "" {
			svName = strings.ToUpper(a.Server)
		}
		label := a.Username
		if cfg.PrivacyMode {
			label = fmt.Sprintf("Acc #%02d", i+1)
		}
		safeAcc := a
		safeAcc.Password = ""
		rows = append(rows, model.AccountRow{
			Account:      safeAcc,
			Runtime:      rt,
			ServerName:   svName,
			DisplayLabel: label,
		})
	}
	logsCopy := append([]model.LogEntry(nil), m.logs...)
	m.mu.RUnlock()

	return model.AppStateSnapshot{
		Accounts: rows,
		Servers:  servers,
		Proxies:  proxies,
		Settings: cfg,
		Summary:  summary,
		Logs:     logsCopy,
	}
}

func (m *Manager) AddLog(level, account, msg string) {
	m.addLog(level, account, msg)
}

func (m *Manager) SendHotCommand(accountID, action string, extra map[string]interface{}) error {
	if action == "trim_memory" {
		m.mu.RLock()
		rpid := m.relayPIDs[accountID]
		m.mu.RUnlock()
		if rpid > 0 {
			desktop.TrimProcessWorkingSet(rpid)
		}
		if m.swarm != nil && m.swarm.PID() > 0 {
			desktop.TrimProcessWorkingSet(m.swarm.PID())
		}
		return nil
	}
	if m.hub == nil || !m.hub.IsConnected(accountID) {
		return fmt.Errorf("tài khoản %s chưa kết nối", accountID)
	}
	data := map[string]interface{}{"action": action}
	for k, v := range extra {
		data[k] = v
	}
	return m.hub.SendTo(accountID, socket.ServerCmd{Cmd: "hot_cmd", Data: data})
}

func (m *Manager) BroadcastHotCommand(action string, extra map[string]interface{}) {
	if action == "trim_memory" {
		m.mu.RLock()
		var pids []int
		for _, pid := range m.relayPIDs {
			if pid > 0 {
				pids = append(pids, pid)
			}
		}
		m.mu.RUnlock()
		if m.swarm != nil && m.swarm.PID() > 0 {
			pids = append(pids, m.swarm.PID())
		}
		for _, pid := range pids {
			desktop.TrimProcessWorkingSet(pid)
		}
		return
	}
	if action == "resize" {
		w, _ := extra["width"].(int)
		h, _ := extra["height"].(int)
		if w >= 120 && h >= 90 {
			m.mu.Lock()
			var relayHwnds []uintptr
			for id, pid := range m.relayPIDs {
				if pid > 0 && desktop.IsProcessAlive(pid) {
					rh := m.relayHWNDs[id]
					if rh == 0 {
						rh = desktop.FindMainWindowByPID(pid)
						m.relayHWNDs[id] = rh
					}
					if rh != 0 {
						relayHwnds = append(relayHwnds, rh)
					}
				}
			}
			m.mu.Unlock()
			for _, rh := range relayHwnds {
				desktop.ResizeWindow(rh, w, h)
			}
		}
	}
	if m.hub == nil {
		return
	}
	data := map[string]interface{}{"action": action}
	for k, v := range extra {
		data[k] = v
	}
	m.hub.Broadcast(socket.ServerCmd{Cmd: "hot_cmd", Data: data})
}

func (m *Manager) FocusWindow(accountID string) bool {
	m.mu.RLock()
	hwnd := m.relayHWNDs[accountID]
	pid := m.relayPIDs[accountID]
	m.mu.RUnlock()
	if hwnd == 0 && pid > 0 {
		hwnd = desktop.FindMainWindowByPID(pid)
	}
	if hwnd == 0 {
		return false
	}
	desktop.FocusWindow(hwnd)
	return true
}

func (m *Manager) ArrangeAllWindows() int {
	cfg := m.store.GetSettings()
	accs := m.store.GetAccounts()
	var hwnds []uintptr
	m.mu.Lock()
	for _, a := range accs {
		rpid := m.relayPIDs[a.ID]
		if rpid <= 0 || !desktop.IsProcessAlive(rpid) {
			continue
		}
		rh := m.relayHWNDs[a.ID]
		if rh == 0 {
			rh = desktop.FindMainWindowByPID(rpid)
			m.relayHWNDs[a.ID] = rh
		}
		if rh != 0 {
			if rt, ok := m.runtimes[a.ID]; ok {
				rt.HWND = rh
			}
			hwnds = append(hwnds, rh)
		}
	}
	m.mu.Unlock()
	if len(hwnds) > 0 {
		desktop.ArrangeGrid(hwnds, cfg.WindowWidth, cfg.WindowHeight)
	}
	return len(hwnds)
}

func (m *Manager) ScheduleAutoArrange() {
	if !m.store.GetSettings().AutoArrangeWindows {
		return
	}
	m.arrangeMu.Lock()
	if m.arrangePending {
		m.arrangeMu.Unlock()
		return
	}
	m.arrangePending = true
	m.arrangeMu.Unlock()

	go func() {
		defer func() {
			m.arrangeMu.Lock()
			m.arrangePending = false
			m.arrangeMu.Unlock()
		}()
		select {
		case <-time.After(650 * time.Millisecond):
		case <-m.ctx.Done():
			return
		}
		if m.store.GetSettings().AutoArrangeWindows {
			m.ArrangeAllWindows()
		}
	}()
}

func (m *Manager) SetPrivacyMode(on bool) {
	accs := m.store.GetAccounts()
	for _, a := range accs {
		sv, _ := m.store.GetServerByID(a.Server)
		m.mu.RLock()
		rt := m.runtimes[a.ID]
		var hwnd uintptr
		if rt != nil {
			hwnd = rt.HWND
		}
		rhwnd := m.relayHWNDs[a.ID]
		rpid := m.relayPIDs[a.ID]
		m.mu.RUnlock()
		if hwnd != 0 {
			desktop.SetWindowTitle(hwnd, m.windowTitleForAccount(a, sv, on))
		}
		if rpid > 0 && desktop.IsProcessAlive(rpid) {
			if rhwnd == 0 {
				rhwnd = desktop.FindMainWindowByPID(rpid)
			}
			if rhwnd != 0 {
				desktop.SetWindowTitle(rhwnd, m.windowTitleForAccount(a, sv, on))
			}
		}
		_ = m.SendHotCommand(a.ID, "set_privacy", map[string]interface{}{"enabled": on})
	}
}

func (m *Manager) windowTitleForAccount(acc model.Account, sv model.ServerConfig, privacy bool) string {
	cfg := m.store.GetSettings()
	pfx := strings.TrimSpace(cfg.WindowTitlePrefix)
	if pfx == "" {
		pfx = "MODX PRO"
	}
	name := acc.Username
	if privacy {
		name = m.aliasForAccount(acc)
	}
	return fmt.Sprintf("%s | %s | %s", pfx, name, sv.Name)
}
