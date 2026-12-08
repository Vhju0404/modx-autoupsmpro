package manager

import (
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
