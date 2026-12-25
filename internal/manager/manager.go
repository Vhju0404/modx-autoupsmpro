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
	relayPIDs       map[string]int
	relayHWNDs      map[string]uintptr
	wantViewer      map[string]bool
	relayPendingAt  map[string]time.Time
	desiredRun      map[string]bool
	desiredHeadless map[string]bool
	launching       map[string]bool
	stoppedUntil    map[string]time.Time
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
		relayPIDs:       make(map[string]int),
		relayHWNDs:      make(map[string]uintptr),
		wantViewer:      make(map[string]bool),
		relayPendingAt:  make(map[string]time.Time),
		desiredRun:      make(map[string]bool),
		desiredHeadless: make(map[string]bool),
		launching:       make(map[string]bool),
		stoppedUntil:    make(map[string]time.Time),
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
	m.mu.Lock()
	rt := m.runtimes[accountID]
	running := rt != nil && (rt.Status == "running" || rt.Status == "starting")
	if !running {
		m.mu.Unlock()
		return m.StartAccountWithMode(accountID, toHeadless)
	}
	if toHeadless {
		// Chuyển 👁 Hiện -> 👻 Ẩn: chỉ đóng cửa sổ xem relay, giữ nguyên 100% phiên Rust IOCP (0ms ngắt mạng, 0 relog)!
		m.wantViewer[accountID] = false
		m.desiredHeadless[accountID] = true
		delete(m.relayPendingAt, accountID)
		rt.RunningMode = "headless"
		rt.HWND = 0
		m.mu.Unlock()
		m.closeRelayViewer(accountID)
		if acc, ok := m.store.GetAccountByID(accountID); ok {
			m.addLog("INFO", acc.Username, "👻 Đã ẩn về chạy ngầm Rust (0ms ngắt mạng, giữ nguyên khu & chỉ số)")
		}
		m.ScheduleAutoArrange()
		m.emitState()
		return nil
	}
	m.mu.Unlock()
	// Chuyển 👻 Ẩn -> 👁 Hiện: mở cửa sổ xem Pure Rust 30 FPS qua loopback Live Relay (0ms ngắt mạng, 0 relog)!
	return m.OpenRelayViewer(accountID)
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
	m.wantViewer[accountID] = !headless
	delete(m.relayPendingAt, accountID)
	delete(m.stoppedUntil, accountID)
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
	if !m.desiredRun[accountID] {
		m.mu.Unlock()
		return nil
	}
	r0 := m.getOrCreateRuntimeLocked(accountID)
	r0.ActiveProxy = prx.DisplayLabel
	r0.FlashSession = prx.FlashSession
	r0.FlashExpires = prx.FlashExpires
	m.mu.Unlock()

	avoidZones := m.AvoidFarmZonesFor(accountID)
	launchCfg := cfg
	launchCfg.MaxOnlineMinutes = 0 // Go Manager quản lý đồng hồ ngày bền qua relog & bảo trì
	// Kiến trúc Unified Master: MỌI tài khoản (cả Hiện lẫn Ẩn) đều giữ phiên TCP TeaMobi duy nhất trong nro-swarm.exe
	// để chuyển đổi 👁 Hiện <-> 👻 Ẩn tức thì 0ms ngắt mạng, 0 relog, 0 đổi khu!
	req := desktop.SwarmStartReq{
		AccountID:       acc.ID,
		Username:        acc.Username,
		Password:        acc.Password,
		Host:            sv.Host,
		Port:            sv.Port,
		Proxy:           prx.URI,
		HubPort:         m.hub.Port(),
		PrivacyMode:     cfg.PrivacyMode,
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
		m.addLog("ERROR", acc.Username, "Lỗi mở phiên Rust: "+err.Error())
		return err
	}
	m.mu.Lock()
	if !m.desiredRun[accountID] {
		m.mu.Unlock()
		m.swarm.StopSession(accountID)
		return nil
	}
	r := m.getOrCreateRuntimeLocked(accountID)
	r.PID = pid
	r.HWND = 0
	r.Status = "running"
	if m.wantViewer[accountID] {
		r.RunningMode = "visible"
	} else {
		r.RunningMode = "headless"
	}
	r.LastHeartbeat = model.NowUnixMs()
	m.mu.Unlock()
	if headless {
		m.addLog("INFO", acc.Username, fmt.Sprintf("👻 Chạy ẩn Rust PID=%d (%s · %s)", pid, sv.Name, prx.DisplayLabel))
	} else {
		m.addLog("INFO", acc.Username, fmt.Sprintf("👁 Chạy hiện Rust PID=%d (%s · %s · mở cửa sổ tự động khi vào map)", pid, sv.Name, prx.DisplayLabel))
	}
	return nil
}

func (m *Manager) stopOneInternal(accountID, reason string, keepDesired bool) {
	acc, hasAcc := m.store.GetAccountByID(accountID)
	m.ClearPendingCaptcha(accountID)
	hadViewer := m.closeRelayViewer(accountID)

	m.mu.Lock()
	if !keepDesired {
		delete(m.desiredRun, accountID)
		delete(m.wantViewer, accountID)
		m.stoppedUntil[accountID] = time.Now().Add(4 * time.Second)
	}
	delete(m.relayPendingAt, accountID)
	rt, ok := m.runtimes[accountID]
	var pid int
	if ok {
		pid = rt.PID
		rt.Status = "stopped"
		rt.Connected = false
		rt.PID = 0
		rt.HWND = 0
		rt.RamMB = 0
	}
	m.mu.Unlock()

	if m.swarm != nil {
		m.swarm.StopSession(accountID)
	}

	if hasAcc && pid > 0 {
		m.addLog("INFO", acc.Username, fmt.Sprintf("Đã dừng phiên (%s)", reason))
		if hadViewer {
			m.ScheduleAutoArrange()
		}
	}
}

func (m *Manager) handleSwarmExit(accountID, reason string) {
	low := strings.ToLower(reason)
	nonRetryable := strings.Contains(low, "fatalauth") || strings.Contains(low, "proxy error") || strings.Contains(low, "targetreached")
	m.closeRelayViewer(accountID)

	m.mu.Lock()
	rt, ok := m.runtimes[accountID]
	if nonRetryable {
		delete(m.desiredRun, accountID)
		delete(m.wantViewer, accountID)
	}
	wantRelog := m.desiredRun[accountID]
	relogHeadless := !m.wantViewer[accountID]
	delete(m.relayPendingAt, accountID)
	if ok {
		if strings.Contains(low, "fatalauth") || strings.Contains(low, "proxy error") {
			rt.Status = "error"
			rt.LastError = reason
		} else {
			rt.Status = "stopped"
		}
		rt.Connected = false
		rt.PID = 0
		rt.HWND = 0
		rt.RamMB = 0
	}
	m.mu.Unlock()
	if wantRelog && !nonRetryable && m.store.GetSettings().AutoRelog {
		go func(hl bool) {
			time.Sleep(3 * time.Second)
			m.mu.RLock()
			stillWant := m.desiredRun[accountID]
			if stillWant {
				hl = !m.wantViewer[accountID]
			}
			m.mu.RUnlock()
			if stillWant {
				_ = m.startOneInternal(accountID, hl, true)
			}
		}(relogHeadless)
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
	swarmAlive := m.swarm != nil && m.swarm.IsAlive()
	swarmRam := 0
	if swarmAlive && m.swarm.PID() > 0 {
		swarmRam = desktop.GetProcessMemoryMB(m.swarm.PID())
	}

	m.mu.Lock()
	swarmRunning := 0
	for _, rt := range m.runtimes {
		if rt.Status == "running" {
			swarmRunning++
		}
	}
	for id, rt := range m.runtimes {
		if rt.Status != "running" {
			continue
		}
		if rt.PID > 0 && !swarmAlive && !desktop.IsProcessAlive(rt.PID) {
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
				}{id: id, headless: !m.wantViewer[id], reason: "tiến trình Rust tự tắt"})
			}
			continue
		}
		baseRam := 0
		if swarmRunning > 0 {
			baseRam = maxInt(1, swarmRam/swarmRunning)
		}
		viewerRam := 0
		if rpid := m.relayPIDs[id]; rpid > 0 {
			if desktop.IsProcessAlive(rpid) {
				viewerRam = desktop.GetProcessMemoryMB(rpid)
			} else {
				delete(m.relayPIDs, id)
				delete(m.relayHWNDs, id)
				rt.HWND = 0
			}
		}
		rt.RamMB = baseRam + viewerRam
		if cfg.AutoRelog && rt.Connected && rt.LastHeartbeat > 0 && nowMs-rt.LastHeartbeat > lagMs {
			toRelog = append(toRelog, struct {
				id       string
				headless bool
				reason   string
			}{id: id, headless: !m.wantViewer[id], reason: fmt.Sprintf("treo quá %ds", cfg.CheckLagSec)})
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
