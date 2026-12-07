package manager

import (
	"testing"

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
