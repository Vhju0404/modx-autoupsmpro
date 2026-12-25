package manager

import (
	"fmt"
	"strconv"
	"strings"
	"time"

	"auto-up-sm-pro/internal/model"
	"auto-up-sm-pro/internal/socket"
)

func (m *Manager) handleHello(accountID, username string, pid int, sig string) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	m.mu.Lock()
	if !m.desiredRun[accountID] && time.Now().Before(m.stoppedUntil[accountID]) {
		m.mu.Unlock()
		return
	}
	rt := m.getOrCreateRuntimeLocked(accountID)
	rt.Connected = true
	rt.Status = "running"
	if pid > 0 && rt.PID == 0 {
		rt.PID = pid
	}
	rt.LastHeartbeat = model.NowUnixMs()
	m.mu.Unlock()

	m.SendConfigSyncTo(accountID)
	m.SendActiveBossAlertsTo(accountID)
	_ = acc
	m.emitState()
}

func (m *Manager) handleTelemetry(accountID string, t socket.TelemetryPayload) {
	acc, hasAcc := m.store.GetAccountByID(accountID)
	cfg := m.store.GetSettings()

	m.mu.Lock()
	if !m.desiredRun[accountID] && time.Now().Before(m.stoppedUntil[accountID]) {
		m.mu.Unlock()
		return
	}
	rt := m.getOrCreateRuntimeLocked(accountID)
	prevMap, prevZone := rt.MapID, rt.ZoneID
	rt.Connected = true
	rt.Status = "running"
	rt.CharID = t.CharID
	if t.CharName != "" {
		rt.CharName = t.CharName
	}
	rt.Gender = t.Gender
	rt.MapID = t.MapID
	rt.MapName = t.MapName
	rt.ZoneID = t.ZoneID
	rt.CX = t.CX
	rt.CY = t.CY
	rt.HP = t.HP
	rt.HPFull = t.HPFull
	rt.MP = t.MP
	rt.MPFull = t.MPFull
	rt.Stamina = t.Stamina
	rt.MaxStamina = t.MaxStamina
	rt.Power = t.Power
	rt.Potential = t.Potential
	rt.Gold = t.Gold
	rt.GoldBars = t.GoldBars
	rt.Gems = t.Gems
	rt.Luong = t.Luong
	rt.LuongKhoa = t.LuongKhoa
	rt.BagFree = t.BagFree
	rt.BagMax = t.BagMax
	rt.TdltActive = t.TdltActive
	rt.FSMState = t.FSMState
	rt.StatusText = t.StatusText
	rt.Paused = t.Paused
	rt.BlackScreen = t.BlackScreen
	if t.EcoMode != "" {
		rt.EcoMode = t.EcoMode
	}
	if len(t.LearnedSkills) > 0 {
		rt.LearnedSkills = append([]model.SkillInfo(nil), t.LearnedSkills...)
	}
	relogs := rt.Stats.Relogs
	rt.Stats = t.Stats
	rt.Stats.Relogs = relogs

	// Tính ETA mục tiêu SM / Vàng ngay tại trung tâm để luôn đồng bộ với cấu hình mới nhất
	targetPow := cfg.TargetPower
	targetGold := cfg.TargetGold
	if hasAcc {
		if acc.TargetPower > 0 {
			targetPow = acc.TargetPower
		}
		if acc.TargetGold > 0 {
			targetGold = acc.TargetGold
		}
	}
	if targetPow > 0 && rt.Power < targetPow && rt.Stats.PowerPerHour > 1 {
		rem := float64(targetPow - rt.Power)
		rt.Stats.EtaPowerSec = int64((rem / rt.Stats.PowerPerHour) * 3600.0)
	} else {
		rt.Stats.EtaPowerSec = 0
	}
	if targetGold > 0 && rt.Gold < targetGold && rt.Stats.GoldPerHour > 1 {
		rem := float64(targetGold - rt.Gold)
		rt.Stats.EtaGoldSec = int64((rem / rt.Stats.GoldPerHour) * 3600.0)
	} else {
		rt.Stats.EtaGoldSec = 0
	}

	rt.LastHeartbeat = model.NowUnixMs()
	m.mu.Unlock()

	if t.MapID >= 0 {
		m.maybeAutoOpenRelay(accountID)
	}
	if prevMap != t.MapID || prevZone != t.ZoneID {
		m.checkZoneCollision(accountID)
	}
	m.emitState()
}

func (m *Manager) handleEvent(accountID string, e socket.EventPayload) {
	acc, ok := m.store.GetAccountByID(accountID)
	uname := accountID
	if ok {
		uname = acc.Username
	}
	switch strings.ToLower(strings.TrimSpace(e.Kind)) {
	case "boss_spotted":
		mapID, zoneID := -1, -1
		bossName := strings.TrimSpace(e.Message)
		parts := strings.SplitN(bossName, "|", 3)
		if len(parts) >= 2 {
			if mid, err := strconv.Atoi(strings.TrimSpace(parts[0])); err == nil {
				mapID = mid
			}
			if zid, err := strconv.Atoi(strings.TrimSpace(parts[1])); err == nil {
				zoneID = zid
			}
			if len(parts) >= 3 {
				bossName = strings.TrimSpace(parts[2])
			} else {
				bossName = "Boss/PK"
			}
		}
		if mapID < 0 || zoneID < 0 {
			m.mu.RLock()
			if rt, ex := m.runtimes[accountID]; ex {
				if mapID < 0 {
					mapID = rt.MapID
				}
				if zoneID < 0 {
					zoneID = rt.ZoneID
				}
			}
			m.mu.RUnlock()
		}
		if mapID >= 0 && zoneID >= 0 {
			m.RecordBossSpotted(accountID, mapID, zoneID, bossName)
		}

	case "goback_captured":
		// Format: "mapId|zoneId|x|y"
		parts := strings.Split(strings.TrimSpace(e.Message), "|")
		if ok && len(parts) >= 4 {
			mid, e1 := strconv.Atoi(parts[0])
			zid, e2 := strconv.Atoi(parts[1])
			gx, e3 := strconv.Atoi(parts[2])
			gy, e4 := strconv.Atoi(parts[3])
			if e1 == nil && e2 == nil && e3 == nil && e4 == nil {
				on := true
				acc.GobackEnabled = &on
				acc.GobackMapID = mid
				acc.GobackZoneID = zid
				acc.GobackUseCoords = true
				acc.GobackX = gx
				acc.GobackY = gy
				_, _ = m.store.UpsertAccount(acc)
				m.SendConfigSyncTo(accountID)
				m.addLog("INFO", uname, fmt.Sprintf("📍 Đã lưu Goback: M%d K%d (%d,%d)", mid, zid, gx, gy))
			}
		}

	case "target_reached":
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "[MỤC TIÊU] "+e.Message)
		m.mu.Unlock()
		m.addLog("INFO", uname, "🏁 Đạt mục tiêu: "+e.Message)
		m.sendTelegramAlert(fmt.Sprintf("🏁 [MOD X UpSM Pro] %s đạt mục tiêu: %s", uname, e.Message))
		if m.store.GetSettings().StopOnTarget {
			go m.StopAccount(accountID)
		}

	case "loot_rare":
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "[LOOT] "+e.Message)
		m.mu.Unlock()
		m.addLog("INFO", uname, "✨ Nhặt đồ hiếm: "+e.Message)
		m.sendTelegramAlert(fmt.Sprintf("✨ [MOD X UpSM Pro] %s nhặt: %s", uname, e.Message))

	case "server_maintenance":
		m.RecordServerMaintenance(accountID, e.Message)

	case "relay_ready":
		go m.handleRelayReady(accountID, e.Message)

	case "relay_detached":
		go m.handleRelayDetached(accountID)

	case "captcha_result":
		msg := strings.ToLower(strings.TrimSpace(e.Message))
		if msg == "ok" || msg == "true" {
			m.ReportCaptchaOutcome(accountID, true)
		} else if msg == "wrong" || msg == "false" {
			m.ReportCaptchaOutcome(accountID, false)
		}
		return

	case "stuck", "error":
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "["+strings.ToUpper(e.Kind)+"] "+e.Message)
		m.mu.Unlock()
		m.addLog("WARN", uname, e.Message)
	default:
		m.addLog("INFO", uname, e.Message)
	}
	m.emitState()
}

func (m *Manager) handleDisconnect(accountID string) {
	m.ClearPendingCaptcha(accountID)
	m.noteAccountDisconnectedForMaint(accountID)
	m.mu.Lock()
	if rt, ok := m.runtimes[accountID]; ok {
		rt.Connected = false
	}
	m.mu.Unlock()
	m.emitState()
}

func (m *Manager) SendConfigSyncTo(accountID string) {
	if m.hub == nil || !m.hub.IsConnected(accountID) {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	cfg := m.store.GetSettings()
	// Khi QLTK kết nối hub: Go làm chủ hẹn giờ theo ngày (bền qua relog + reset bảo trì), tránh client tự dừng lệch pha
	cfg.MaxOnlineMinutes = 0
	_ = m.hub.SendTo(accountID, socket.ServerCmd{
		Cmd: "config_sync",
		Data: map[string]interface{}{
			"farm_map_id":       acc.FarmMapID,
			"farm_zone_id":      acc.FarmZoneID,
			"avoid_farm_zones":  m.AvoidFarmZonesFor(accountID),
			"goback_enabled":    acc.GobackEnabled,
			"goback_map_id":     acc.GobackMapID,
			"goback_zone_id":    acc.GobackZoneID,
			"goback_use_coords": acc.GobackUseCoords,
			"goback_x":          acc.GobackX,
			"goback_y":          acc.GobackY,
			"target_power":      acc.TargetPower,
			"target_gold":       acc.TargetGold,
			"settings":          cfg,
		},
	})
}

func (m *Manager) BroadcastConfigSync() {
	for _, acc := range m.store.GetAccounts() {
		m.SendConfigSyncTo(acc.ID)
	}
}
