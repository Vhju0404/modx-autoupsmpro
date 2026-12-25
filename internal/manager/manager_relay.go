package manager

import (
	"fmt"
	"strconv"
	"strings"
	"time"

	"auto-up-sm-pro/internal/desktop"
	"auto-up-sm-pro/internal/socket"
)

// OpenRelayViewer mở cửa sổ xem Pure Rust 30 FPS gắn trực tiếp vào phiên Master nro-swarm
// qua loopback TCP relay (0ms ngắt mạng TeaMobi, 0 relog, 0 cooldown đăng nhập).
func (m *Manager) OpenRelayViewer(accountID string) error {
	m.mu.Lock()
	rt := m.runtimes[accountID]
	running := rt != nil && (rt.Status == "running" || rt.Status == "starting")
	if !running {
		m.mu.Unlock()
		return fmt.Errorf("tài khoản chưa chạy")
	}
	m.wantViewer[accountID] = true
	m.desiredHeadless[accountID] = false
	rt.RunningMode = "visible"

	if pid := m.relayPIDs[accountID]; pid > 0 {
		if desktop.IsProcessAlive(pid) {
			hwnd := m.relayHWNDs[accountID]
			m.mu.Unlock()
			if hwnd == 0 {
				hwnd = desktop.FindMainWindowByPID(pid)
			}
			if hwnd != 0 {
				desktop.FocusWindow(hwnd)
			}
			m.emitState()
			return nil
		}
		delete(m.relayPIDs, accountID)
		delete(m.relayHWNDs, accountID)
		rt.HWND = 0
	}
	inWorld := rt.MapID >= 0
	if inWorld {
		m.relayPendingAt[accountID] = time.Now()
	}
	m.mu.Unlock()
	m.emitState()

	if !inWorld {
		// Đang đăng nhập: giữ wantViewer=true để handleTelemetry tự bật cửa sổ ngay khi vào map!
		return nil
	}
	if m.hub == nil || !m.hub.IsConnected(accountID) {
		return fmt.Errorf("phiên Rust chưa kết nối xong tới QLTK Hub — chờ vài giây rồi bấm lại")
	}
	return m.hub.SendTo(accountID, socket.ServerCmd{
		Cmd:  "hot_cmd",
		Data: map[string]interface{}{"action": "open_relay"},
	})
}

// maybeAutoOpenRelay tự động bật cửa sổ Pure Rust 30 FPS ngay khi phiên đang chọn Chạy Hiện đặt chân vào map.
func (m *Manager) maybeAutoOpenRelay(accountID string) {
	m.mu.Lock()
	if !m.desiredRun[accountID] || !m.wantViewer[accountID] {
		m.mu.Unlock()
		return
	}
	rt := m.runtimes[accountID]
	if rt == nil || rt.Status != "running" || rt.MapID < 0 {
		m.mu.Unlock()
		return
	}
	if pid := m.relayPIDs[accountID]; pid > 0 && desktop.IsProcessAlive(pid) {
		m.mu.Unlock()
		return
	}
	if lastReq, ok := m.relayPendingAt[accountID]; ok && time.Since(lastReq) < 3*time.Second {
		m.mu.Unlock()
		return
	}
	m.relayPendingAt[accountID] = time.Now()
	m.mu.Unlock()

	if m.hub != nil && m.hub.IsConnected(accountID) {
		_ = m.hub.SendTo(accountID, socket.ServerCmd{
			Cmd:  "hot_cmd",
			Data: map[string]interface{}{"action": "open_relay"},
		})
	}
}

func (m *Manager) handleRelayReady(accountID, portRaw string) {
	port, err := strconv.Atoi(strings.TrimSpace(portRaw))
	if err != nil || port <= 0 || port > 65535 {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	m.mu.Lock()
	rt := m.runtimes[accountID]
	if rt == nil || rt.Status != "running" || !m.desiredRun[accountID] || !m.wantViewer[accountID] {
		m.mu.Unlock()
		return
	}
	if oldPID := m.relayPIDs[accountID]; oldPID > 0 && desktop.IsProcessAlive(oldPID) {
		hwnd := m.relayHWNDs[accountID]
		m.mu.Unlock()
		if hwnd == 0 {
			hwnd = desktop.FindMainWindowByPID(oldPID)
		}
		if hwnd != 0 {
			desktop.FocusWindow(hwnd)
		}
		return
	}
	m.mu.Unlock()

	cfg := m.store.GetSettings()
	sv, _ := m.store.GetServerByID(acc.Server)
	res, err := desktop.StartGame(desktop.LaunchSpec{
		GameExePath:  cfg.GameExePath,
		RuntimeDir:   m.store.RuntimeDir(),
		Account:      acc,
		Server:       sv,
		Settings:     cfg,
		RelayPort:    port,
		WindowWidth:  cfg.WindowWidth,
		WindowHeight: cfg.WindowHeight,
		Headless:     false,
		PrivacyMode:  cfg.PrivacyMode,
		DisplayAlias: m.aliasForAccount(acc),
		TitlePrefix:  cfg.WindowTitlePrefix,
	})
	if err != nil {
		m.addLog("ERROR", acc.Username, "Lỗi mở cửa sổ game Rust: "+err.Error())
		return
	}
	m.mu.Lock()
	rtNow := m.runtimes[accountID]
	if !m.desiredRun[accountID] || !m.wantViewer[accountID] || rtNow == nil || rtNow.Status != "running" {
		m.mu.Unlock()
		if res.PID > 0 {
			_ = desktop.KillProcess(res.PID)
		}
		return
	}
	m.relayPIDs[accountID] = res.PID
	m.relayHWNDs[accountID] = res.HWND
	rtNow.RunningMode = "visible"
	rtNow.HWND = res.HWND
	m.mu.Unlock()

	if res.HWND != 0 {
		m.ScheduleAutoArrange()
	}
	m.addLog("INFO", acc.Username, fmt.Sprintf("👁 Đã mở cửa sổ Live 30 FPS (0ms ngắt mạng · PID=%d · relay :%d)", res.PID, port))
	m.emitState()
}

// handleRelayDetached được gọi khi người dùng tự đóng cửa sổ xem (X): tự chuyển sạch về chạy ẩn không ngắt mạng.
func (m *Manager) handleRelayDetached(accountID string) {
	m.mu.Lock()
	hadViewer := m.relayPIDs[accountID] > 0 || m.wantViewer[accountID]
	m.wantViewer[accountID] = false
	m.desiredHeadless[accountID] = true
	delete(m.relayPIDs, accountID)
	delete(m.relayHWNDs, accountID)
	delete(m.relayPendingAt, accountID)
	if rt, ok := m.runtimes[accountID]; ok {
		rt.HWND = 0
		if rt.Status == "running" || rt.Status == "starting" {
			rt.RunningMode = "headless"
		}
	}
	m.mu.Unlock()

	if hadViewer {
		if acc, ok := m.store.GetAccountByID(accountID); ok {
			m.addLog("INFO", acc.Username, "👻 Đã đóng cửa sổ xem — acc vẫn tiếp tục chạy ẩn (0ms ngắt mạng)")
		}
		m.ScheduleAutoArrange()
		m.emitState()
	}
}

func (m *Manager) closeRelayViewer(accountID string) bool {
	m.mu.Lock()
	pid := m.relayPIDs[accountID]
	delete(m.relayPIDs, accountID)
	delete(m.relayHWNDs, accountID)
	m.mu.Unlock()
	if pid > 0 && desktop.IsProcessAlive(pid) {
		_ = desktop.KillProcess(pid)
		return true
	}
	return pid > 0
}
