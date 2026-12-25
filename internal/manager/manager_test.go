package manager

import (
	"encoding/json"
	"testing"
	"time"

	"auto-up-sm-pro/internal/model"
	"auto-up-sm-pro/internal/socket"
	"auto-up-sm-pro/internal/store"
)

func TestResolveProxyFlashFailClosedAndRotate(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	acc, err := st.UpsertAccount(model.Account{
		Username:  "flash_tester",
		Password:  "pw",
		Server:    "sv1",
		ProxyMode: "flash",
		Enabled:   true,
	})
	if err != nil {
		t.Fatalf("UpsertAccount: %v", err)
	}

	mgr := New(st, nil)
	cfg := st.GetSettings()
	cfg.FlashProxy.Enabled = true
	cfg.FlashProxy.FailClosed = true
	cfg.FlashProxy.Key = ""
	if _, err := mgr.resolveProxyForAccount(acc, cfg, false); err == nil {
		t.Fatalf("expected FailClosed error when FlashProxy key is empty")
	}

	cfg.FlashProxy.Key = "lite.flashproxy.io:9696:myuser-country-US-session-111111111111-time-10:mypass"
	cfg.FlashProxy.Package = "lite"
	cfg.FlashProxy.Country = "VN"
	_, _ = st.SaveSettings(cfg)

	p1, err := mgr.resolveProxyForAccount(acc, cfg, false)
	if err != nil {
		t.Fatalf("resolveProxyForAccount failed: %v", err)
	}
	p2, err := mgr.resolveProxyForAccount(acc, cfg, false)
	if err != nil || p1.FlashSession != p2.FlashSession {
		t.Fatalf("sticky lease should remain same without forceRotate: %s vs %s", p1.FlashSession, p2.FlashSession)
	}
	p3, err := mgr.resolveProxyForAccount(acc, cfg, true)
	if err != nil || p3.FlashSession == p1.FlashSession {
		t.Fatalf("forceRotate must allocate brand new session: %s vs %s", p1.FlashSession, p3.FlashSession)
	}
}

func TestTelemetryETABossRadarAndGobackCapture(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	acc1, _ := st.UpsertAccount(model.Account{
		Username:    "u1",
		Password:    "p1",
		Server:      "sv1",
		Enabled:     true,
		FarmMapID:   -1,
		FarmZoneID:  -1,
		TargetPower: 1_000_000_000,
		TargetGold:  500_000_000,
	})
	acc2, _ := st.UpsertAccount(model.Account{
		Username:   "u2",
		Password:   "p2",
		Server:     "sv1",
		Enabled:    true,
		FarmMapID:  -1,
		FarmZoneID: -1,
	})

	mgr := New(st, nil)
	// Telemetry with PowerPerHour = 100M/h, current Power = 500M -> ETA should be 5h (18000s)
	mgr.handleTelemetry(acc1.ID, socket.TelemetryPayload{
		MapID:  29,
		ZoneID: 4,
		Power:  500_000_000,
		Gold:   100_000_000,
		Stats: model.TrainStats{
			PowerPerHour: 100_000_000,
			GoldPerHour:  200_000_000,
			GainedPower:  50_000_000,
			GainedGold:   25_000_000,
		},
	})
	snap := mgr.Snapshot()
	if snap.Accounts[0].Runtime.Stats.EtaPowerSec != 18000 {
		t.Fatalf("expected EtaPowerSec=18000, got %d", snap.Accounts[0].Runtime.Stats.EtaPowerSec)
	}
	if snap.Accounts[0].Runtime.Stats.EtaGoldSec != 7200 {
		t.Fatalf("expected EtaGoldSec=7200, got %d", snap.Accounts[0].Runtime.Stats.EtaGoldSec)
	}
	if snap.Summary.TotalPowerPerHour != 100_000_000 {
		t.Fatalf("expected fleet power/h=100M, got %.0f", snap.Summary.TotalPowerPerHour)
	}

	// Cross-account Boss Radar on same server
	mgr.handleEvent(acc1.ID, socket.EventPayload{Kind: "boss_spotted", Message: "29|7|Fide"})
	avoidForAcc2 := mgr.AvoidFarmZonesFor(acc2.ID)
	foundBossZone := false
	for _, z := range avoidForAcc2 {
		if z == 7 {
			foundBossZone = true
		}
	}
	if !foundBossZone {
		t.Fatalf("expected zone 7 in AvoidFarmZonesFor acc2, got %v", avoidForAcc2)
	}

	// Goback captured event persists to store
	mgr.handleEvent(acc1.ID, socket.EventPayload{Kind: "goback_captured", Message: "29|4|612|336"})
	reloaded, ok := st.GetAccountByID(acc1.ID)
	if !ok || reloaded.GobackMapID != 29 || reloaded.GobackZoneID != 4 || reloaded.GobackX != 612 || reloaded.GobackY != 336 || !reloaded.GobackUseCoords {
		t.Fatalf("goback_captured failed to persist: %+v", reloaded)
	}
}

func TestDailyCycleMaintenanceResetAndSpreadZones(t *testing.T) {
	loc := time.FixedZone("VN", 7*3600)
	before4 := time.Date(2026, 12, 8, 3, 45, 0, 0, loc)
	after4 := time.Date(2026, 12, 8, 4, 1, 0, 0, loc)
	if k := ComputeDailyCycleKey(before4, "04:00"); k != "2026-12-07" {
		t.Fatalf("03:45 should belong to previous cycle 2026-12-07, got %q", k)
	}
	if k := ComputeDailyCycleKey(after4, "04:00"); k != "2026-12-08" {
		t.Fatalf("04:01 should belong to new cycle 2026-12-08, got %q", k)
	}
	// Server mở sớm lúc 03:58 -> upcomingMaintCycleKey phải ra 2026-12-08 để 04:00 không reset lần 2
	earlyOpen := time.Date(2026, 12, 8, 3, 58, 0, 0, loc)
	if k := upcomingMaintCycleKey(earlyOpen, "04:00"); k != "2026-12-08" {
		t.Fatalf("03:58 early maintenance reopen should stamp 2026-12-08, got %q", k)
	}

	dir := t.TempDir()
	st, err := store.New(dir)
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	cfg := st.GetSettings()
	cfg.MaxOnlineMinutes = 480 // 8h
	cfg.DailyResetTime = "04:00"
	cfg.AutoDetectMaintenance = true
	_, _ = st.SaveSettings(cfg)

	a1, _ := st.UpsertAccount(model.Account{Username: "sv1_a", Password: "p", Server: "sv1", Enabled: true, FarmMapID: 29, FarmZoneID: -1})
	a2, _ := st.UpsertAccount(model.Account{Username: "sv1_b", Password: "p", Server: "sv1", Enabled: true, FarmMapID: 29, FarmZoneID: -1})
	a3, _ := st.UpsertAccount(model.Account{Username: "sv2_a", Password: "p", Server: "sv2", Enabled: true, FarmMapID: 29, FarmZoneID: -1})

	mgr := New(st, nil)
	// Chia khu đều theo từng cụm (SV, Map): sv1_a->K1, sv1_b->K2, sv2_a->K1
	n, err := mgr.SpreadAccountZones(nil, 1, 1, false)
	if err != nil || n != 3 {
		t.Fatalf("SpreadAccountZones failed: n=%d err=%v", n, err)
	}
	g1, _ := st.GetAccountByID(a1.ID)
	g2, _ := st.GetAccountByID(a2.ID)
	g3, _ := st.GetAccountByID(a3.ID)
	if g1.FarmZoneID != 1 || g2.FarmZoneID != 2 || g3.FarmZoneID != 1 {
		t.Fatalf("unexpected spread zones: g1=%d g2=%d g3=%d", g1.FarmZoneID, g2.FarmZoneID, g3.FarmZoneID)
	}

	// Simulate online accumulation & persistence across reload
	mgr.mu.Lock()
	r1 := mgr.daily.ensureRecordLocked(a1.ID, a1.Server, time.Now(), "04:00")
	r1.OnlineSec = 480 * 60 // 8h
	r3 := mgr.daily.ensureRecordLocked(a3.ID, a3.Server, time.Now(), "04:00")
	r3.OnlineSec = 1000
	mgr.daily.dirty = true
	mgr.daily.saveLocked(true)
	mgr.mu.Unlock()

	if !mgr.HasReachedDailyLimit(a1.ID) {
		t.Fatalf("expected a1 to hit daily 8h limit")
	}
	if mgr.HasReachedDailyLimit(a3.ID) {
		t.Fatalf("expected a3 under daily limit")
	}

	// Live maintenance while accs are STILL ONLINE (e.g. "Server sẽ bảo trì sau 10 phút") MUST NOT reset before an actual disconnect!
	mgr.mu.Lock()
	mgr.runtimes[a2.ID] = &model.AccountRuntime{AccountID: a2.ID, Status: "running", Connected: true, MapID: 29, ZoneID: 2}
	mgr.mu.Unlock()
	longNotice := "Thông báo hệ thống: Server sẽ bảo trì định kỳ sau 10 phút nữa, các chiến binh hãy thoát game an toàn để bảo toàn dữ liệu tiếng Việt không bị lỗi UTF-8!"
	mgr.RecordServerMaintenance(a1.ID, longNotice)
	// Giả lập đã trôi 5 phút nhưng server chưa rớt mạng -> tuyệt đối KHÔNG được reset sớm!
	mgr.mu.Lock()
	mgr.daily.state.MaintPendingBySv["sv1"] = time.Now().Add(-5 * time.Minute).Unix()
	mgr.mu.Unlock()
	mgr.TickDailyLimits()
	if !mgr.HasReachedDailyLimit(a1.ID) {
		t.Fatalf("must NOT reset daily timer before an actual server disconnect")
	}

	// Verify UTF-8 rune-safe truncation in LastMaintNoticeSv (no invalid replacement rune)
	mgr.mu.RLock()
	savedNotice := mgr.daily.state.LastMaintNoticeSv["sv1"]
	mgr.mu.RUnlock()
	for _, r := range savedNotice {
		if r == '\uFFFD' {
			t.Fatalf("UTF-8 notice corrupted by byte slice: %q", savedNotice)
		}
	}

	// Now actual disconnect happens -> server comes back online -> sv1 resets, sv2 stays intact!
	mgr.noteAccountDisconnectedForMaint(a1.ID)
	mgr.TickDailyLimits()

	if mgr.HasReachedDailyLimit(a1.ID) {
		t.Fatalf("expected sv1 maintenance reset to clear a1 daily counter after real disconnect")
	}

	// Verify AvoidFarmZonesFor uses target farm map (29), NOT intermediate xmap transit map (27)
	mgr.mu.Lock()
	mgr.runtimes[a1.ID] = &model.AccountRuntime{AccountID: a1.ID, Status: "running", Connected: true, MapID: 27, ZoneID: 9}
	mgr.runtimes[a2.ID] = &model.AccountRuntime{AccountID: a2.ID, Status: "running", Connected: true, MapID: 29, ZoneID: 5}
	mgr.mu.Unlock()
	avoidA1 := mgr.AvoidFarmZonesFor(a1.ID)
	found5 := false
	for _, z := range avoidA1 {
		if z == 5 {
			found5 = true
		}
	}
	if !found5 {
		t.Fatalf("expected AvoidFarmZonesFor while xmapping through M27 to still return target M29 zone 5, got %v", avoidA1)
	}
	snap := mgr.Snapshot()
	var sv2Sec int64
	for _, row := range snap.Accounts {
		if row.Account.ID == a3.ID {
			sv2Sec = row.Runtime.DailyOnlineSec
		}
	}
	if sv2Sec != 1000 {
		t.Fatalf("sv2 counter should remain untouched at 1000s, got %d", sv2Sec)
	}

	// Reload new dailyTracker from disk and verify persistence
	dt2 := newDailyTracker(dir)
	if rec := dt2.state.Accounts[a3.ID]; rec == nil || rec.OnlineSec != 1000 {
		t.Fatalf("daily_runtime.json did not persist sv2 online seconds: %+v", rec)
	}

	// ResetAuto restores all FarmZoneID to -1
	if _, err := mgr.SpreadAccountZones(nil, 0, 1, true); err != nil {
		t.Fatalf("SpreadAccountZones resetAuto failed: %v", err)
	}
	g1After, _ := st.GetAccountByID(a1.ID)
	if g1After.FarmZoneID != -1 {
		t.Fatalf("expected FarmZoneID=-1 after resetAuto, got %d", g1After.FarmZoneID)
	}

	// SpreadAccountMaps: rải xoay vòng 2 map cho 3 acc -> [155, 29, 155], rồi trả về Map chung (-1)
	if n, err := mgr.SpreadAccountMaps(nil, []int{155, 29}, false, true); err != nil || n != 3 {
		t.Fatalf("SpreadAccountMaps failed: n=%d err=%v", n, err)
	}
	m1, _ := st.GetAccountByID(a1.ID)
	m2, _ := st.GetAccountByID(a2.ID)
	m3, _ := st.GetAccountByID(a3.ID)
	if m1.FarmMapID != 155 || m2.FarmMapID != 29 || m3.FarmMapID != 155 {
		t.Fatalf("unexpected spread maps: [%d,%d,%d]", m1.FarmMapID, m2.FarmMapID, m3.FarmMapID)
	}
	if _, err := mgr.SpreadAccountMaps([]string{a2.ID}, nil, true, true); err != nil {
		t.Fatalf("SpreadAccountMaps resetCommon failed: %v", err)
	}
	m2After, _ := st.GetAccountByID(a2.ID)
	if m2After.FarmMapID != -1 {
		t.Fatalf("expected a2 FarmMapID=-1 after resetCommon, got %d", m2After.FarmMapID)
	}
}

func TestZoneCollisionIgnoresTransitShopMapsAndStopBlocksStaleTelemetry(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	cfg := st.GetSettings()
	cfg.FarmMapID = 10
	cfg.FarmZoneID = -1
	cfg.AutoSplitZones = true
	_, _ = st.SaveSettings(cfg)

	a1, _ := st.UpsertAccount(model.Account{Username: "kame1", Password: "p", Server: "super3", Enabled: true, FarmMapID: 10, FarmZoneID: -1, GobackMapID: -1, GobackZoneID: -1})
	a2, _ := st.UpsertAccount(model.Account{Username: "kame2", Password: "p", Server: "super3", Enabled: true, FarmMapID: 10, FarmZoneID: -1, GobackMapID: -1, GobackZoneID: -1})

	mgr := New(st, nil)
	mgr.hub = socket.NewHub(0, socket.Handlers{})
	mgr.mu.Lock()
	mgr.runtimes[a1.ID] = &model.AccountRuntime{AccountID: a1.ID, Status: "running", Connected: true, MapID: 5, ZoneID: 2, FSMState: "ShopBag"}
	mgr.runtimes[a2.ID] = &model.AccountRuntime{AccountID: a2.ID, Status: "running", Connected: true, MapID: 5, ZoneID: 2, FSMState: "NavigateFarm"}
	mgr.mu.Unlock()

	// Both accs are on Đảo Kamê M5 != target M10 -> MUST NOT record any zone split!
	mgr.checkZoneCollision(a1.ID)
	mgr.mu.RLock()
	splitsOnKame := len(mgr.lastZoneSplitAt)
	mgr.mu.RUnlock()
	if splitsOnKame != 0 {
		t.Fatalf("must NOT split accounts standing on Đảo Kamê M5 (target M10), got %d splits", splitsOnKame)
	}

	// Once both arrive on target M10 K2 in TrainCombat -> second acc MUST split!
	mgr.mu.Lock()
	mgr.runtimes[a1.ID].MapID = 10
	mgr.runtimes[a1.ID].FSMState = "TrainCombat"
	mgr.runtimes[a2.ID].MapID = 10
	mgr.runtimes[a2.ID].FSMState = "TrainCombat"
	mgr.mu.Unlock()
	mgr.checkZoneCollision(a1.ID)
	mgr.mu.RLock()
	splitsOnTarget := len(mgr.lastZoneSplitAt)
	mgr.mu.RUnlock()
	if splitsOnTarget != 1 {
		t.Fatalf("expected 1 split when colliding on target farm map M10, got %d", splitsOnTarget)
	}

	// Stopping a1 must block stale telemetry from flipping status back to running!
	mgr.StopAccount(a1.ID)
	mgr.handleTelemetry(a1.ID, socket.TelemetryPayload{MapID: 10, ZoneID: 2, Power: 1000})
	mgr.mu.RLock()
	stAfter := mgr.runtimes[a1.ID].Status
	mgr.mu.RUnlock()
	if stAfter != "stopped" {
		t.Fatalf("stale telemetry after StopAccount must not revive status, got %q", stAfter)
	}
}

func TestZeroDisconnectSwitchModeAndRelayDetached(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	a1, _ := st.UpsertAccount(model.Account{Username: "u_soi", Password: "p", Server: "super3", Enabled: true})
	mgr := New(st, nil)
	mgr.hub = socket.NewHub(0, socket.Handlers{})

	if err := mgr.OpenRelayViewer(a1.ID); err == nil {
		t.Fatalf("expected error when account is not running")
	}

	// 1. Account running in visible mode (Unified Swarm Master) -> SwitchAccountMode(true) switches to headless with 0ms disconnect & 0 relogs!
	mgr.mu.Lock()
	mgr.desiredRun[a1.ID] = true
	mgr.wantViewer[a1.ID] = true
	mgr.runtimes[a1.ID] = &model.AccountRuntime{AccountID: a1.ID, Status: "running", RunningMode: "visible", MapID: 82, ZoneID: 7, PID: 99999}
	mgr.mu.Unlock()

	if err := mgr.SwitchAccountMode(a1.ID, true); err != nil {
		t.Fatalf("SwitchAccountMode(visible->headless) failed: %v", err)
	}
	mgr.mu.RLock()
	rt1 := *mgr.runtimes[a1.ID]
	wantV1 := mgr.wantViewer[a1.ID]
	mgr.mu.RUnlock()
	if rt1.Status != "running" || rt1.RunningMode != "headless" || rt1.Stats.Relogs != 0 || wantV1 {
		t.Fatalf("visible->headless must keep running with 0 relogs: status=%q mode=%q relogs=%d wantV=%v", rt1.Status, rt1.RunningMode, rt1.Stats.Relogs, wantV1)
	}

	// 2. SwitchAccountMode(false) while still pre-world (MapID=-1) arms wantViewer=true without error or relog
	mgr.mu.Lock()
	mgr.runtimes[a1.ID].MapID = -1
	mgr.mu.Unlock()
	if err := mgr.SwitchAccountMode(a1.ID, false); err != nil {
		t.Fatalf("SwitchAccountMode(headless->visible pre-world) must arm viewer without error: %v", err)
	}
	mgr.mu.RLock()
	if !mgr.wantViewer[a1.ID] || mgr.runtimes[a1.ID].RunningMode != "visible" || mgr.runtimes[a1.ID].Status != "running" {
		mgr.mu.RUnlock()
		t.Fatalf("expected wantViewer=true, RunningMode=visible, Status=running")
	}
	mgr.mu.RUnlock()

	// 3. Once in-world (MapID=82) but Hub disconnected -> OpenRelayViewer reports hub not connected without killing session
	mgr.mu.Lock()
	mgr.runtimes[a1.ID].MapID = 82
	mgr.mu.Unlock()
	if err := mgr.SwitchAccountMode(a1.ID, false); err == nil {
		t.Fatalf("expected OpenRelayViewer to report hub not connected when in-world without Hub")
	}
	mgr.mu.RLock()
	stillRunning := mgr.runtimes[a1.ID].Status == "running" && mgr.runtimes[a1.ID].Stats.Relogs == 0
	mgr.mu.RUnlock()
	if !stillRunning {
		t.Fatalf("SwitchAccountMode(false) must NEVER kill running session")
	}

	// 4. User closes viewer window (X) -> swarm sends relay_detached -> flips cleanly to headless with 0 disconnect!
	mgr.handleRelayDetached(a1.ID)
	mgr.mu.RLock()
	rt4 := *mgr.runtimes[a1.ID]
	wantV4 := mgr.wantViewer[a1.ID]
	mgr.mu.RUnlock()
	if rt4.Status != "running" || rt4.RunningMode != "headless" || wantV4 || rt4.Stats.Relogs != 0 {
		t.Fatalf("relay_detached must transition cleanly to headless running: %+v wantV=%v", rt4, wantV4)
	}
}

func TestDetailedCombatStatsTelemetryRoundTripAndDeepCopy(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	acc, err := st.UpsertAccount(model.Account{
		Username: "combat_metrics_user",
		Password: "pw",
		Server:   "super3",
		Enabled:  true,
	})
	if err != nil {
		t.Fatalf("UpsertAccount: %v", err)
	}
	mgr := New(st, nil)

	// Wire JSON matching Rust swarm-rs TelemetryBody + TrainStatsWire 1-to-1
	raw := `{
		"char_id": 12345,
		"char_name": "dilec353",
		"gender": 0,
		"map_id": 27,
		"map_name": "Rừng Bamboo",
		"zone_id": 19,
		"hp": 56000,
		"hp_full": 56000,
		"mp": 28200,
		"mp_full": 50000,
		"power": 3011881399,
		"gold": 70500,
		"gems": 332,
		"luong": 26,
		"luong_khoa": 306,
		"stats": {
			"elapsed_sec": 146,
			"gained_power": 7399,
			"power_per_hour": 182441,
			"gained_potential": 7399,
			"potential_per_hour": 182441,
			"gained_gold": 62,
			"gold_per_hour": 1528,
			"mobs_killed": 104,
			"mobs_per_min": 42.7,
			"mobs_per_hour": 2564,
			"effective_cd_ms": 600,
			"pace_mode": "auto",
			"items_picked": 30,
			"shots_sent": 238,
			"shots_per_min": 97.8,
			"mob_touches": 108,
			"touches_per_min": 44.4,
			"mob_lasthits": 106,
			"lasthits_per_min": 43.6,
			"pet_touches": 15,
			"pet_touches_per_min": 6.2,
			"pet_lasthits": 2,
			"pet_lasthits_per_min": 0.8,
			"hits_per_mob": 1.9,
			"shots_per_mob": 2.2,
			"one_shot_kills": 14,
			"one_shot_pct": 13.2,
			"hit_not_dead_pct": 39.3,
			"miss_pct": 4.2,
			"corpse_shot_pct": 11.3,
			"unack_pct": 0.8,
			"recent_5m_mobs_per_min": 42.5,
			"recent_5m_shots_per_min": 98.2,
			"recent_5m_ack_pct": 85.0,
			"mob_breakdown": [
				{"template_id": 7, "name": "Heo rừng", "touches": 75, "lasthits": 73, "hits_per_mob": 1.8},
				{"template_id": 9, "name": "Thằn lằn mẹ", "touches": 33, "lasthits": 33, "hits_per_mob": 2.0}
			]
		}
	}`
	var p socket.TelemetryPayload
	if err := json.Unmarshal([]byte(raw), &p); err != nil {
		t.Fatalf("json.Unmarshal TelemetryPayload: %v", err)
	}
	mgr.handleTelemetry(acc.ID, p)

	snap := mgr.Snapshot()
	if len(snap.Accounts) != 1 {
		t.Fatalf("expected 1 account row, got %d", len(snap.Accounts))
	}
	rt := snap.Accounts[0].Runtime
	if rt.Luong != 26 || rt.LuongKhoa != 306 {
		t.Fatalf("expected luong=26 luong_khoa=306, got %d / %d", rt.Luong, rt.LuongKhoa)
	}
	if rt.Stats.MobTouches != 108 || rt.Stats.MobLasthits != 106 || rt.Stats.OneShotKills != 14 || rt.Stats.ItemsPicked != 30 {
		t.Fatalf("unexpected detailed stats: %+v", rt.Stats)
	}
	if rt.Stats.Recent5mAckPct != 85.0 || rt.Stats.CorpseShotPct != 11.3 || rt.Stats.UnackPct != 0.8 {
		t.Fatalf("unexpected percentages/5m window: %+v", rt.Stats)
	}
	if len(rt.Stats.MobBreakdown) != 2 || rt.Stats.MobBreakdown[0].Name != "Heo rừng" || rt.Stats.MobBreakdown[0].Lasthits != 73 {
		t.Fatalf("unexpected mob_breakdown: %+v", rt.Stats.MobBreakdown)
	}

	// Verify Snapshot() deep-copied MobBreakdown slice (mutating snapshot must not mutate manager state)
	snap.Accounts[0].Runtime.Stats.MobBreakdown[0].Name = "MUTATED"
	snap2 := mgr.Snapshot()
	if snap2.Accounts[0].Runtime.Stats.MobBreakdown[0].Name != "Heo rừng" {
		t.Fatalf("MobBreakdown was not deep-copied in Snapshot()")
	}
}
