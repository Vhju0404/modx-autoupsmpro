package manager

import (
	"context"
	"fmt"
	"strings"
	"sync"
	"time"

	"auto-up-sm-pro/internal/desktop"
	"auto-up-sm-pro/internal/model"
	"auto-up-sm-pro/internal/notify"
	"auto-up-sm-pro/internal/proxy"
	"auto-up-sm-pro/internal/socket"
	"auto-up-sm-pro/internal/store"
)

const maxLogEntries = 260

type EventEmitter func(eventName string, payload interface{})

type Manager struct {
	mu              sync.RWMutex
	store           *store.Store
	hub             *socket.Hub
	swarm           *desktop.SwarmDaemon
	flashPool       *proxy.FlashPool
	capGate         *captchaGateState
	daily           *dailyTracker
	runtimes        map[string]*model.AccountRuntime
	desiredRun      map[string]bool
	desiredHeadless map[string]bool
	launching       map[string]bool
	bossZones       map[string]time.Time
	bossAlertSentAt map[string]time.Time
	lastZoneSplitAt map[string]time.Time
	arrangeMu       sync.Mutex
	arrangePending  bool
	logs            []model.LogEntry
	emitEvent       EventEmitter
	ctx                context.Context
	cancel             context.CancelFunc
	started            bool
	socketPortOverride int
}

func (m *Manager) SetSocketPortOverride(port int) {
	m.mu.Lock()
	m.socketPortOverride = port
	m.mu.Unlock()
}

func (m *Manager) effectiveSocketPort() int {
	if m.socketPortOverride > 1024 && m.socketPortOverride <= 65535 {
		return m.socketPortOverride
	}
	return m.store.GetSettings().SocketPort
}

func New(st *store.Store, emit EventEmitter) *Manager {
	ctx, cancel := context.WithCancel(context.Background())
	m := &Manager{
		store:           st,
		flashPool:       proxy.NewFlashPool(),
		capGate:         newCaptchaGate(),
		daily:           newDailyTracker(st.DataDir()),
		runtimes:        make(map[string]*model.AccountRuntime),
		desiredRun:      make(map[string]bool),
		desiredHeadless: make(map[string]bool),
		launching:       make(map[string]bool),
		bossZones:       make(map[string]time.Time),
		bossAlertSentAt: make(map[string]time.Time),
		lastZoneSplitAt: make(map[string]time.Time),
		logs:            make([]model.LogEntry, 0, maxLogEntries),
		emitEvent:       emit,
		ctx:             ctx,
		cancel:          cancel,
	}
	m.swarm = desktop.NewSwarmDaemon(m.handleSwarmExit)
	return m
}

func (m *Manager) Start() error {
	m.mu.Lock()
	if m.started {
		m.mu.Unlock()
		return nil
	}
	port := m.effectiveSocketPort()
	m.hub = socket.NewHub(port, socket.Handlers{
		VerifySig: func(accountID, sig string) bool {
			return strings.EqualFold(strings.TrimSpace(sig), store.ComputeSessionSig(accountID))
		},
		OnHello:      m.handleHello,
		OnTelemetry:  m.handleTelemetry,
		OnEvent:      m.handleEvent,
		OnCaptcha:    m.handleCaptcha,
		OnDisconnect: m.handleDisconnect,
	})
	m.started = true
	m.mu.Unlock()

	if err := m.hub.Start(); err != nil {
		m.mu.Lock()
		m.started = false
		m.mu.Unlock()
		return err
	}
	go m.supervisorLoop()
	m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("Socket Hub sẵn sàng tại 127.0.0.1:%d", port))
	return nil
}

func (m *Manager) Stop() {
	m.cancel()
	m.StopAll("đóng ứng dụng")
	if m.swarm != nil {
		m.swarm.Shutdown()
	}
	if m.hub != nil {
		m.hub.Stop()
	}
}

func (m *Manager) StartAccountWithMode(accountID string, headless bool) error {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return fmt.Errorf("không tìm thấy tài khoản %s", accountID)
	}
	return m.startOneInternal(acc.ID, headless, false)
}

func (m *Manager) StartAccount(accountID string) error {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return fmt.Errorf("không tìm thấy tài khoản %s", accountID)
	}
	cfg := m.store.GetSettings()
	headless := cfg.Headless
	if acc.RunMode == "headless" {
		headless = true
	} else if acc.RunMode == "visible" {
		headless = false
	}
	return m.startOneInternal(acc.ID, headless, false)
}

func (m *Manager) StartAllWithMode(headless bool) (int, error) {
	accs := m.store.GetAccounts()
	cfg := m.store.GetSettings()
	stagger := time.Duration(cfg.StaggerMs) * time.Millisecond
	if stagger < 200*time.Millisecond {
		stagger = 200 * time.Millisecond
	}
	started := 0
	for _, a := range accs {
		if !a.Enabled {
			continue
		}
		if m.HasReachedDailyLimit(a.ID) {
			m.addLog("INFO", a.Username, "⏰ Bỏ qua Chạy Hết: đã đủ giới hạn giờ online hôm nay (bấm ↺ Reset giờ ngày nếu muốn chạy thêm)")
			continue
		}
		if started >= cfg.MaxTabs {
			break
		}
		m.mu.RLock()
		rt := m.runtimes[a.ID]
		already := rt != nil && (rt.Status == "running" || rt.Status == "starting")
		m.mu.RUnlock()
		if already {
			continue
		}
		go func(id string, delay time.Duration) {
			if delay > 0 {
				select {
				case <-time.After(delay):
				case <-m.ctx.Done():
					return
				}
			}
			_ = m.startOneInternal(id, headless, false)
		}(a.ID, time.Duration(started)*stagger)
		started++
	}
	return started, nil
}

func (m *Manager) SwitchAccountMode(accountID string, toHeadless bool) error {
	m.StopAccount(accountID)
	time.Sleep(200 * time.Millisecond)
	return m.StartAccountWithMode(accountID, toHeadless)
}

func (m *Manager) StopAccount(accountID string) {
	m.stopOneInternal(accountID, "người dùng dừng", false)
}

func (m *Manager) StopAll(reason string) {
	accs := m.store.GetAccounts()
	for _, a := range accs {
		m.stopOneInternal(a.ID, reason, false)
	}
	m.emitState()
}

func (m *Manager) startOneInternal(accountID string, headless bool, isRelog bool) error {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return fmt.Errorf("không tìm thấy tài khoản %s", accountID)
	}
	if m.HasReachedDailyLimit(accountID) {
		return fmt.Errorf("%s đã đủ giới hạn giờ online hôm nay — bấm ↺ Reset giờ ngày nếu muốn chạy thêm", acc.Username)
	}
	m.mu.Lock()
	if m.launching[accountID] {
		m.mu.Unlock()
		return nil
	}
	m.launching[accountID] = true
	m.desiredRun[accountID] = true
	m.desiredHeadless[accountID] = headless
	rt := m.getOrCreateRuntimeLocked(accountID)
	rt.Status = "starting"
	rt.LastError = ""
	if headless {
		rt.RunningMode = "headless"
	} else {
		rt.RunningMode = "visible"
	}
	if isRelog {
		rt.RestartCount++
		rt.Stats.Relogs++
	}
	m.mu.Unlock()

	defer func() {
		m.mu.Lock()
		delete(m.launching, accountID)
		m.mu.Unlock()
		m.emitState()
	}()

	cfg := m.store.GetSettings()
	sv, _ := m.store.GetServerByID(acc.Server)
	forceRotate := isRelog && cfg.FlashProxy.RotateOnRelog
	prx, err := m.resolveProxyForAccount(acc, cfg, forceRotate)
	if err != nil {
		m.mu.Lock()
		r := m.getOrCreateRuntimeLocked(accountID)
		r.Status = "error"
		r.LastError = err.Error()
		delete(m.desiredRun, accountID)
		m.mu.Unlock()
		m.addLog("ERROR", acc.Username, err.Error())
		return err
	}

	m.mu.Lock()
	r0 := m.getOrCreateRuntimeLocked(accountID)
	r0.ActiveProxy = prx.DisplayLabel
	r0.FlashSession = prx.FlashSession
	r0.FlashExpires = prx.FlashExpires
	m.mu.Unlock()

	avoidZones := m.AvoidFarmZonesFor(accountID)
	launchCfg := cfg
	launchCfg.MaxOnlineMinutes = 0 // Go Manager quản lý đồng hồ ngày bền qua relog & bảo trì
	if headless {
		req := desktop.SwarmStartReq{
			AccountID:       acc.ID,
			Username:        acc.Username,
			Password:        acc.Password,
			Host:            sv.Host,
			Port:            sv.Port,
			Proxy:           prx.URI,
			HubPort:         m.hub.Port(),
			FarmMapID:       acc.FarmMapID,
			FarmZoneID:      acc.FarmZoneID,
			AvoidFarmZones:  avoidZones,
			GobackEnabled:   acc.GobackEnabled,
			GobackMapID:     acc.GobackMapID,
			GobackZoneID:    acc.GobackZoneID,
			GobackUseCoords: acc.GobackUseCoords,
			GobackX:         acc.GobackX,
			GobackY:         acc.GobackY,
			TargetPower:     acc.TargetPower,
			TargetGold:      acc.TargetGold,
			Settings:        launchCfg,
		}
		pid, err := m.swarm.StartSession(cfg.GameExePath, req)
		if err != nil {
			m.mu.Lock()
			r := m.getOrCreateRuntimeLocked(accountID)
			r.Status = "error"
			r.LastError = err.Error()
			m.mu.Unlock()
			m.addLog("ERROR", acc.Username, "Lỗi mở phiên ẩn Rust: "+err.Error())
			return err
		}
		m.mu.Lock()
		r := m.getOrCreateRuntimeLocked(accountID)
		r.PID = pid
		r.HWND = 0
		r.Status = "running"
		r.RunningMode = "headless"
		r.LastHeartbeat = model.NowUnixMs()
		m.mu.Unlock()
		m.addLog("INFO", acc.Username, fmt.Sprintf("👻 Chạy ẩn Rust PID=%d (%s · %s)", pid, sv.Name, prx.DisplayLabel))
		return nil
	}

	res, err := desktop.StartGame(desktop.LaunchSpec{
		GameExePath:  cfg.GameExePath,
		RuntimeDir:   m.store.RuntimeDir(),
		Account:      acc,
		Server:       sv,
		Settings:     launchCfg,
		ProxyStr:     prx.URI,
		ProxyType:    prx.Type,
		SocketPort:   m.hub.Port(),
		WindowWidth:  cfg.WindowWidth,
		WindowHeight: cfg.WindowHeight,
		Headless:     false,
		PrivacyMode:  cfg.PrivacyMode,
		DisplayAlias: m.aliasForAccount(acc),
		TitlePrefix:  cfg.WindowTitlePrefix,
		OnProcessStarted: func(pid int) {
			m.mu.Lock()
			r := m.getOrCreateRuntimeLocked(accountID)
			r.PID = pid
			r.Status = "running"
			r.RunningMode = "visible"
			r.LastHeartbeat = model.NowUnixMs()
			m.mu.Unlock()
		},
	})
	if err != nil {
		m.mu.Lock()
		r := m.getOrCreateRuntimeLocked(accountID)
		r.Status = "error"
		r.LastError = err.Error()
		m.mu.Unlock()
		m.addLog("ERROR", acc.Username, "Lỗi mở tab game: "+err.Error())
		return err
	}
	if res.HWND != 0 {
		m.mu.Lock()
		r := m.getOrCreateRuntimeLocked(accountID)
		r.HWND = res.HWND
		m.mu.Unlock()
		m.ScheduleAutoArrange()
	}
	m.addLog("INFO", acc.Username, fmt.Sprintf("👁 Mở tab game PID=%d (%s · %s)", res.PID, sv.Name, prx.DisplayLabel))
	return nil
}

func (m *Manager) stopOneInternal(accountID, reason string, keepDesired bool) {
	acc, hasAcc := m.store.GetAccountByID(accountID)
	m.ClearPendingCaptcha(accountID)

	m.mu.Lock()
	if !keepDesired {
		delete(m.desiredRun, accountID)
	}
	rt, ok := m.runtimes[accountID]
	var pid int
	var mode string
	if ok {
		pid = rt.PID
		mode = rt.RunningMode
		rt.Status = "stopped"
		rt.Connected = false
		rt.PID = 0
		rt.HWND = 0
		rt.RamMB = 0
	}
	m.mu.Unlock()

	if mode == "headless" {
		if m.swarm != nil {
			m.swarm.StopSession(accountID)
		}
	} else {
		if m.hub != nil && m.hub.IsConnected(accountID) {
			_ = m.hub.SendTo(accountID, socket.ServerCmd{Cmd: "exit"})
		}
		if pid > 0 {
			go func(p int) {
				time.Sleep(400 * time.Millisecond)
				if desktop.IsProcessAlive(p) {
					_ = desktop.KillProcess(p)
				}
			}(pid)
		}
	}

	if hasAcc && pid > 0 {
		m.addLog("INFO", acc.Username, fmt.Sprintf("Đã dừng phiên (%s)", reason))
		if mode != "headless" {
			m.ScheduleAutoArrange()
		}
	}
}

func (m *Manager) handleSwarmExit(accountID, reason string) {
	m.mu.Lock()
	rt, ok := m.runtimes[accountID]
	wantRelog := m.desiredRun[accountID]
	if ok && rt.RunningMode == "headless" {
		rt.Status = "stopped"
		rt.Connected = false
		rt.PID = 0
	}
	m.mu.Unlock()
	if wantRelog && m.store.GetSettings().AutoRelog {
		go func() {
			time.Sleep(3 * time.Second)
			m.mu.RLock()
			stillWant := m.desiredRun[accountID]
			m.mu.RUnlock()
			if stillWant {
				_ = m.startOneInternal(accountID, true, true)
			}
		}()
	}
	m.emitState()
}

func (m *Manager) supervisorLoop() {
	tk := time.NewTicker(4 * time.Second)
	defer tk.Stop()
	for {
		select {
		case <-m.ctx.Done():
			return
		case <-tk.C:
			m.sampleRamAndCheckLag()
			m.TickDailyLimits()
			m.SweepZoneCollisions()
		}
	}
}

func (m *Manager) sampleRamAndCheckLag() {
	cfg := m.store.GetSettings()
	nowMs := model.NowUnixMs()
	lagMs := int64(cfg.CheckLagSec) * 1000
	if lagMs < 15000 {
		lagMs = 45000
	}
	var toRelog []struct {
		id       string
		headless bool
		reason   string
	}
	swarmRam := 0
	if m.swarm != nil && m.swarm.PID() > 0 {
		swarmRam = desktop.GetProcessMemoryMB(m.swarm.PID())
	}

	m.mu.Lock()
	headlessRunning := 0
	for _, rt := range m.runtimes {
		if rt.Status == "running" && rt.RunningMode == "headless" {
			headlessRunning++
		}
	}
	for id, rt := range m.runtimes {
		if rt.Status != "running" {
			continue
		}
		if rt.RunningMode == "headless" {
			if headlessRunning > 0 {
				rt.RamMB = maxInt(1, swarmRam/headlessRunning)
			}
			continue
		}
		if rt.PID > 0 && !desktop.IsProcessAlive(rt.PID) {
			rt.Status = "stopped"
			rt.Connected = false
			rt.PID = 0
			rt.HWND = 0
			rt.RamMB = 0
			if m.desiredRun[id] && cfg.AutoRelog {
				toRelog = append(toRelog, struct {
					id       string
					headless bool
					reason   string
				}{id: id, headless: false, reason: "tiến trình tự tắt"})
			}
			continue
		}
		if rt.PID > 0 {
			rt.RamMB = desktop.GetProcessMemoryMB(rt.PID)
		}
		if cfg.AutoRelog && rt.Connected && rt.LastHeartbeat > 0 && nowMs-rt.LastHeartbeat > lagMs {
			toRelog = append(toRelog, struct {
				id       string
				headless bool
				reason   string
			}{id: id, headless: false, reason: fmt.Sprintf("treo quá %ds", cfg.CheckLagSec)})
		}
	}
	m.mu.Unlock()

	for _, r := range toRelog {
		m.stopOneInternal(r.id, r.reason, true)
		go func(accID string, hl bool) {
			time.Sleep(2 * time.Second)
			_ = m.startOneInternal(accID, hl, true)
		}(r.id, r.headless)
	}
	m.emitState()
}

func (m *Manager) sendTelegramAlert(text string) {
	cfg := m.store.GetSettings()
	if !cfg.TelegramEnabled || cfg.TelegramToken == "" || cfg.TelegramChatID == "" {
		return
	}
	go func() {
		_ = notify.SendTelegram(cfg.TelegramToken, cfg.TelegramChatID, text)
	}()
}

func (m *Manager) getOrCreateRuntimeLocked(accountID string) *model.AccountRuntime {
	rt, ok := m.runtimes[accountID]
	if !ok {
		rt = &model.AccountRuntime{AccountID: accountID, Status: "stopped", MapID: -1, ZoneID: -1}
		m.runtimes[accountID] = rt
	}
	return rt
}

func (m *Manager) addLog(level, account, msg string) {
	entry := model.LogEntry{
		Time:    time.Now().Format("15:04:05"),
		Level:   level,
		Account: account,
		Message: msg,
	}
	m.mu.Lock()
	m.logs = append(m.logs, entry)
	if len(m.logs) > maxLogEntries {
		m.logs = m.logs[len(m.logs)-maxLogEntries:]
	}
	m.mu.Unlock()
	if m.emitEvent != nil {
		m.emitEvent("log", entry)
	}
}

func (m *Manager) emitState() {
	if m.emitEvent != nil {
		m.emitEvent("state", nil)
	}
}

func (m *Manager) aliasForAccount(acc model.Account) string {
	accs := m.store.GetAccounts()
	for i, a := range accs {
		if a.ID == acc.ID {
			return fmt.Sprintf("Acc #%02d", i+1)
		}
	}
	return "Acc ***"
}

func appendAccHistoryLocked(rt *model.AccountRuntime, entry string) {
	line := time.Now().Format("15:04:05") + " " + entry
	rt.RecentEvents = append(rt.RecentEvents, line)
	if len(rt.RecentEvents) > 30 {
		rt.RecentEvents = rt.RecentEvents[len(rt.RecentEvents)-30:]
	}
}

func maxInt(a, b int) int {
	if a > b {
		return a
	}
	return b
}
