package manager

import (
	"fmt"
	"sort"
	"strconv"
	"strings"
	"time"

	"auto-up-sm-pro/internal/model"
	"auto-up-sm-pro/internal/socket"
)

const (
	zoneSplitCooldown     = 7 * time.Second
	bossZoneBlacklistTTL  = 10 * time.Minute
	bossAlertBroadcastGap = 15 * time.Second
)

func isOfflineFarmMap(mapID int) bool {
	switch mapID {
	case 21, 22, 23, 39, 40, 41:
		return true
	default:
		return false
	}
}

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

// AvoidFarmZonesFor trả về danh sách khu cần né tại map farm đích của acc (không bị lệch sang map đường đi lúc đang xmap).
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
	return m.avoidFarmZonesForMap(accountID, target.Server, targetMap)
}

func (m *Manager) avoidFarmZonesForMap(accountID, server string, targetMap int) []int {
	cfg := m.store.GetSettings()
	seen := make(map[int]bool)
	all := m.store.GetAccounts()
	m.mu.RLock()
	if targetMap < 0 {
		if rtSelf, ex := m.runtimes[accountID]; ex && rtSelf.Connected && rtSelf.MapID >= 0 && !isOfflineFarmMap(rtSelf.MapID) {
			targetMap = rtSelf.MapID
		}
	}
	if cfg.AutoSplitZones && targetMap >= 0 {
		for _, a := range all {
			if a.ID == accountID || !strings.EqualFold(a.Server, server) {
				continue
			}
			rt, exists := m.runtimes[a.ID]
			if !exists || (rt.Status != "running" && rt.Status != "starting") {
				continue
			}
			// Khu acc khác đang thực sự đứng
			if rt.MapID == targetMap && rt.ZoneID >= 0 {
				seen[rt.ZoneID] = true
			}
			// Khu acc khác đã ghim riêng cho cùng map (kể cả lúc đang chạy tới)
			otherMap := a.FarmMapID
			if otherMap < 0 {
				otherMap = cfg.FarmMapID
			}
			if otherMap == targetMap && a.FarmZoneID >= 0 {
				seen[a.FarmZoneID] = true
			}
		}
	}
	now := time.Now()
	svLow := strings.ToLower(strings.TrimSpace(server))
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

func resolveAccountTargetFarmMap(acc model.Account, cfg model.Settings) int {
	gbOn := cfg.GobackEnabled
	if acc.GobackEnabled != nil {
		gbOn = *acc.GobackEnabled
	}
	if gbOn {
		if acc.GobackMapID >= 0 {
			return acc.GobackMapID
		}
		if cfg.GobackMapID >= 0 {
			return cfg.GobackMapID
		}
	}
	if acc.FarmMapID >= 0 {
		return acc.FarmMapID
	}
	return cfg.FarmMapID
}

func isBusyTransitFSM(state string) bool {
	switch state {
	case "ShopBag", "GobackHome", "NavigateFarm", "Dead", "Connecting", "LoadingMap", "Transport", "Captcha":
		return true
	default:
		return false
	}
}

func (m *Manager) checkZoneCollision(accountID string) {
	cfg := m.store.GetSettings()
	if !cfg.AutoSplitZones || cfg.LockZone || cfg.FarmZoneID >= 0 || m.hub == nil {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	targetMap := resolveAccountTargetFarmMap(acc, cfg)
	all := m.store.GetAccounts()

	m.mu.Lock()
	rt, exists := m.runtimes[accountID]
	if !exists || !rt.Connected || rt.MapID < 0 || rt.ZoneID < 0 || isOfflineFarmMap(rt.MapID) || isBusyTransitFSM(rt.FSMState) {
		m.mu.Unlock()
		return
	}
	// Chỉ tách khu khi acc đang đứng ĐÚNG map farm đích (cấm đá acc đang mua đồ tại Đảo Kamê M5 hay đang chạy Xmap/Goback!)
	if targetMap >= 0 && rt.MapID != targetMap {
		m.mu.Unlock()
		return
	}
	myMap, myZone := rt.MapID, rt.ZoneID
	// Gom mọi acc cùng SV + Map + Zone đang đứng đúng map farm đích
	type peer struct {
		id       string
		username string
		pinned   bool
	}
	group := []peer{{id: acc.ID, username: acc.Username, pinned: acc.FarmZoneID == myZone}}
	for _, o := range all {
		if o.ID == accountID || !strings.EqualFold(o.Server, acc.Server) {
			continue
		}
		ort, ok2 := m.runtimes[o.ID]
		if !ok2 || !ort.Connected || ort.MapID != myMap || ort.ZoneID != myZone || isBusyTransitFSM(ort.FSMState) {
			continue
		}
		if oTarget := resolveAccountTargetFarmMap(o, cfg); oTarget >= 0 && ort.MapID != oTarget {
			continue
		}
		group = append(group, peer{id: o.ID, username: o.Username, pinned: o.FarmZoneID == myZone})
	}
	if len(group) < 2 {
		m.mu.Unlock()
		return
	}
	// Chọn đúng 1 acc được giữ khu (ưu tiên acc ghim cứng khu đó, sau đó acc ID nhỏ nhất); các acc không ghim còn lại tách ngay
	keeperIdx := 0
	for i := 1; i < len(group); i++ {
		if group[i].pinned && !group[keeperIdx].pinned {
			keeperIdx = i
		} else if group[i].pinned == group[keeperIdx].pinned && group[i].id < group[keeperIdx].id {
			keeperIdx = i
		}
	}
	var toSplit []peer
	for i, p := range group {
		if i == keeperIdx || p.pinned {
			continue
		}
		if last, has := m.lastZoneSplitAt[p.id]; has && time.Since(last) < zoneSplitCooldown {
			continue
		}
		m.lastZoneSplitAt[p.id] = time.Now()
		toSplit = append(toSplit, p)
	}
	m.mu.Unlock()

	for _, p := range toSplit {
		avoid := m.avoidFarmZonesForMap(p.id, acc.Server, myMap)
		hasMyZone := false
		for _, z := range avoid {
			if z == myZone {
				hasMyZone = true
				break
			}
		}
		if !hasMyZone {
			avoid = append(avoid, myZone)
			sort.Ints(avoid)
		}
		_ = m.hub.SendTo(p.id, socket.ServerCmd{
			Cmd:  "switch_zone",
			Data: map[string]interface{}{"zone_id": -1, "avoid_zones": avoid},
		})
		m.addLog("INFO", p.username, fmt.Sprintf("🔀 Trùng khu M%d K%d → tự tách sang khu vắng (né %v)", myMap, myZone, avoid))
	}
}

// SweepZoneCollisions quét định kỳ toàn bộ dàn acc đang chạy để tách ngay mọi cặp vẫn trùng khu (chống kẹt sau khi 5 acc cùng spawn K0).
func (m *Manager) SweepZoneCollisions() {
	cfg := m.store.GetSettings()
	if !cfg.AutoSplitZones || cfg.LockZone || cfg.FarmZoneID >= 0 || m.hub == nil {
		return
	}
	accs := m.store.GetAccounts()
	for _, a := range accs {
		if a.FarmZoneID >= 0 {
			continue
		}
		m.checkZoneCollision(a.ID)
	}
}

// SpreadAccountZones gán khu tuần tự (vd K0, K1, K2...) hoặc đặt lại Auto (-1) cho danh sách acc.
func (m *Manager) SpreadAccountZones(ids []string, startZone int, step int, resetAuto bool) (int, error) {
	accs := m.store.GetAccounts()
	idSet := make(map[string]bool, len(ids))
	for _, id := range ids {
		idSet[id] = true
	}
	if step <= 0 {
		step = 1
	}
	if startZone < 0 {
		startZone = 0
	}
	nextBySvMap := make(map[string]int)
	cfg := m.store.GetSettings()
	updated := 0
	for i := range accs {
		if len(idSet) > 0 && !idSet[accs[i].ID] {
			continue
		}
		if resetAuto {
			accs[i].FarmZoneID = -1
			accs[i].GobackZoneID = -1
		} else {
			mid := accs[i].FarmMapID
			if mid < 0 {
				mid = cfg.FarmMapID
			}
			groupKey := fmt.Sprintf("%s|%d", strings.ToLower(accs[i].Server), mid)
			cur, exists := nextBySvMap[groupKey]
			if !exists {
				cur = startZone
			}
			z := cur
			if z > 99 {
				z = z % 100
			}
			accs[i].FarmZoneID = z
			if accs[i].GobackZoneID >= 0 {
				accs[i].GobackZoneID = z
			}
			nextBySvMap[groupKey] = cur + step
		}
		updated++
	}
	if err := m.store.SaveAccounts(accs); err != nil {
		return 0, err
	}
	m.BroadcastConfigSync()
	m.emitState()
	if resetAuto {
		m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("🔀 Đã chuyển %d acc về Tự động tách khu (K-1)", updated))
	} else {
		m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("🔀 Đã chia khu đều cho %d acc (bắt đầu từ K%d, bước +%d)", updated, startZone, step))
	}
	return updated, nil
}

// SpreadAccountMaps gán 1 map chung hoặc rải xoay vòng nhiều map (mỗi acc 1 map) cho danh sách acc.
func (m *Manager) SpreadAccountMaps(ids []string, mapIDs []int, resetCommon bool, resetGoback bool) (int, error) {
	validMaps := make([]int, 0, len(mapIDs))
	for _, mid := range mapIDs {
		if mid >= 0 && mid <= 250 {
			validMaps = append(validMaps, mid)
		}
	}
	if !resetCommon && len(validMaps) == 0 {
		return 0, fmt.Errorf("hãy chọn ít nhất 1 map hợp lệ")
	}
	accs := m.store.GetAccounts()
	idSet := make(map[string]bool, len(ids))
	for _, id := range ids {
		idSet[id] = true
	}
	updated := 0
	for i := range accs {
		if len(idSet) > 0 && !idSet[accs[i].ID] {
			continue
		}
		nextMap := -1
		if !resetCommon {
			nextMap = validMaps[updated%len(validMaps)]
		}
		changed := accs[i].FarmMapID != nextMap
		accs[i].FarmMapID = nextMap
		if resetGoback && (changed || resetCommon) {
			accs[i].GobackMapID = -1
			accs[i].GobackUseCoords = false
		}
		updated++
	}
	if err := m.store.SaveAccounts(accs); err != nil {
		return 0, err
	}
	m.BroadcastConfigSync()
	m.emitState()
	if resetCommon {
		m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("🗺 Đã trả %d acc về theo Map chung", updated))
	} else if len(validMaps) == 1 {
		m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("🗺 Đã gán Map %d cho %d acc", validMaps[0], updated))
	} else {
		m.addLog("INFO", "HỆ THỐNG", fmt.Sprintf("🗺 Đã rải %d map xoay vòng cho %d acc (%v)", len(validMaps), updated, validMaps))
	}
	return updated, nil
}
