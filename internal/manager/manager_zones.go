package manager

import (
	"fmt"
	"sort"
	"strconv"
	"strings"
	"time"

	"auto-up-sm-pro/internal/socket"
)

const (
	zoneSplitCooldown     = 8 * time.Second
	bossZoneBlacklistTTL  = 10 * time.Minute
	bossAlertBroadcastGap = 15 * time.Second
)

func bossZoneKey(server string, mapID, zoneID int) string {
	return fmt.Sprintf("%s|%d|%d", strings.ToLower(strings.TrimSpace(server)), mapID, zoneID)
}

func parseBossZoneKey(k string) (server string, mapID, zoneID int, ok bool) {
	parts := strings.Split(k, "|")
	if len(parts) != 3 {
		return "", 0, 0, false
	}
	mid, err1 := strconv.Atoi(parts[1])
	zid, err2 := strconv.Atoi(parts[2])
	if err1 != nil || err2 != nil {
		return "", 0, 0, false
	}
	return parts[0], mid, zid, true
}

// RecordBossSpotted khóa khu có Boss/PK 10 phút và phát sóng boss_alert tới mọi acc cùng server.
func (m *Manager) RecordBossSpotted(accountID string, mapID, zoneID int, bossName string) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || mapID < 0 || zoneID < 0 {
		return
	}
	bossName = strings.TrimSpace(bossName)
	if bossName == "" {
		bossName = "Boss/PK"
	}
	now := time.Now()
	key := bossZoneKey(acc.Server, mapID, zoneID)
	shouldBroadcast := true

	m.mu.Lock()
	m.bossZones[key] = now.Add(bossZoneBlacklistTTL)
	if lastSent, has := m.bossAlertSentAt[key]; has && now.Sub(lastSent) < bossAlertBroadcastGap {
		shouldBroadcast = false
	} else {
		m.bossAlertSentAt[key] = now
	}
	for k, exp := range m.bossZones {
		if now.After(exp) {
			delete(m.bossZones, k)
			delete(m.bossAlertSentAt, k)
		}
	}
	m.mu.Unlock()

	if !shouldBroadcast {
		return
	}

	all := m.store.GetAccounts()
	notified := 0
	for _, other := range all {
		if m.hub == nil || !strings.EqualFold(other.Server, acc.Server) || !m.hub.IsConnected(other.ID) {
			continue
		}
		_ = m.hub.SendTo(other.ID, socket.ServerCmd{
			Cmd: "boss_alert",
			Data: map[string]interface{}{
				"map_id":    mapID,
				"zone_id":   zoneID,
				"boss_name": bossName,
				"ttl_sec":   int(bossZoneBlacklistTTL.Seconds()),
				"reporter":  acc.Username,
			},
		})
		notified++
	}
	m.addLog("WARN", acc.Username, fmt.Sprintf("⚠️ [BOSS RADAR] %s tại M%d K%d → Báo %d acc %s né K%d (10p)",
		bossName, mapID, zoneID, notified, strings.ToUpper(acc.Server), zoneID))
}

// SendActiveBossAlertsTo đẩy toàn bộ khu đang cảnh báo Boss cho acc mới kết nối cùng server.
func (m *Manager) SendActiveBossAlertsTo(accountID string) {
	if m.hub == nil || !m.hub.IsConnected(accountID) {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	type alertItem struct {
		mapID  int
		zoneID int
		ttlSec int
	}
	now := time.Now()
	svLow := strings.ToLower(strings.TrimSpace(acc.Server))
	var items []alertItem

	m.mu.RLock()
	for k, exp := range m.bossZones {
		if !exp.After(now) {
			continue
		}
		sv, mid, zid, valid := parseBossZoneKey(k)
		if !valid || sv != svLow {
			continue
		}
		if ttl := int(exp.Sub(now).Seconds()); ttl >= 5 {
			items = append(items, alertItem{mapID: mid, zoneID: zid, ttlSec: ttl})
		}
	}
	m.mu.RUnlock()

	for _, it := range items {
		_ = m.hub.SendTo(accountID, socket.ServerCmd{
			Cmd: "boss_alert",
			Data: map[string]interface{}{
				"map_id":    it.mapID,
				"zone_id":   it.zoneID,
				"boss_name": "Boss (đã cảnh báo)",
				"ttl_sec":   it.ttlSec,
			},
		})
	}
}

// AvoidFarmZonesFor trả về danh sách khu cần né (acc khác cùng SV+Map + khu Boss đang khóa).
func (m *Manager) AvoidFarmZonesFor(accountID string) []int {
	target, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return nil
	}
	cfg := m.store.GetSettings()
	targetMap := target.FarmMapID
	if targetMap < 0 {
		targetMap = cfg.FarmMapID
	}

	seen := make(map[int]bool)
	all := m.store.GetAccounts()
	m.mu.RLock()
	if cfg.AutoSplitZones {
		for _, a := range all {
			if a.ID == accountID || !strings.EqualFold(a.Server, target.Server) {
				continue
			}
			rt, exists := m.runtimes[a.ID]
			if !exists || (rt.Status != "running" && rt.Status != "starting") {
				continue
			}
			if rt.MapID == targetMap && rt.ZoneID >= 0 {
				seen[rt.ZoneID] = true
			}
		}
	}
	now := time.Now()
	svLow := strings.ToLower(strings.TrimSpace(target.Server))
	for k, exp := range m.bossZones {
		if !exp.After(now) {
			continue
		}
		sv, mid, zid, valid := parseBossZoneKey(k)
		if valid && sv == svLow && mid == targetMap && zid >= 0 {
			seen[zid] = true
		}
	}
	m.mu.RUnlock()

	if len(seen) == 0 {
		return nil
	}
	out := make([]int, 0, len(seen))
	for z := range seen {
		out = append(out, z)
	}
	sort.Ints(out)
	return out
}

func (m *Manager) checkZoneCollision(accountID string) {
	cfg := m.store.GetSettings()
	if !cfg.AutoSplitZones || cfg.LockZone {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || acc.FarmZoneID >= 0 {
		return
	}
	all := m.store.GetAccounts()

	m.mu.Lock()
	rt, exists := m.runtimes[accountID]
	if !exists || !rt.Connected || rt.MapID < 0 || rt.ZoneID < 0 {
		m.mu.Unlock()
		return
	}
	if last, has := m.lastZoneSplitAt[accountID]; has && time.Since(last) < zoneSplitCooldown {
		m.mu.Unlock()
		return
	}
	myMap, myZone := rt.MapID, rt.ZoneID
	collided := false
	for _, o := range all {
		if o.ID == accountID || !strings.EqualFold(o.Server, acc.Server) {
			continue
		}
		ort, ok2 := m.runtimes[o.ID]
		if ok2 && ort.Connected && ort.MapID == myMap && ort.ZoneID == myZone {
			if accountID > o.ID {
				collided = true
				break
			}
		}
	}
	if !collided {
		m.mu.Unlock()
		return
	}
	m.lastZoneSplitAt[accountID] = time.Now()
	m.mu.Unlock()

	if m.hub == nil {
		return
	}
	avoid := m.AvoidFarmZonesFor(accountID)
	_ = m.hub.SendTo(accountID, socket.ServerCmd{
		Cmd:  "switch_zone",
		Data: map[string]interface{}{"zone_id": -1, "avoid_zones": avoid},
	})
}
