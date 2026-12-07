package store

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"auto-up-sm-pro/internal/model"
)

func TestStoreVaultEncryptDecryptAndNormalize(t *testing.T) {
	dir := t.TempDir()
	st, err := New(dir)
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}

	cfg := st.GetSettings()
	cfg.CaptchaAPIKey = "secret_cap_key_123"
	cfg.TelegramToken = "123456:ABCDEF_secret"
	cfg.FlashProxy.Key = "flashuser:flashpass_secret"
	cfg.FlashProxy.Enabled = true
	cfg.WindowWidth = 90 // phải clamp lên 120
	cfg.WindowHeight = 50 // phải clamp lên 90
	cfg.AttackPaceMode = "turbo"
	cfg.MobKindFilter = "FLY"
	saved, err := st.SaveSettings(cfg)
	if err != nil {
		t.Fatalf("SaveSettings failed: %v", err)
	}
	if saved.WindowWidth != 120 || saved.WindowHeight != 90 {
		t.Fatalf("expected 120x90 clamp, got %dx%d", saved.WindowWidth, saved.WindowHeight)
	}
	if saved.MobKindFilter != "fly" {
		t.Fatalf("expected normalized mob_kind_filter=fly, got %q", saved.MobKindFilter)
	}
	if def := model.DefaultSettings(); !def.TeleToMobTDLT || def.MobKindFilter != "all" || def.AttackPaceMode != "auto" {
		t.Fatalf("expected default TeleToMobTDLT=true, MobKindFilter=all, AttackPaceMode=auto, got %+v", def)
	}

	rawBytes, err := os.ReadFile(filepath.Join(dir, "settings.json"))
	if err != nil {
		t.Fatalf("read settings.json: %v", err)
	}
	rawStr := string(rawBytes)
	if strings.Contains(rawStr, "secret_cap_key_123") || strings.Contains(rawStr, "flashpass_secret") {
		t.Fatalf("secrets leaked in plaintext inside settings.json!")
	}

	// Reload from disk and verify secrets decrypt cleanly
	st2, err := New(dir)
	if err != nil {
		t.Fatalf("reload store failed: %v", err)
	}
	cfg2 := st2.GetSettings()
	if cfg2.CaptchaAPIKey != "secret_cap_key_123" || cfg2.FlashProxy.Key != "flashuser:flashpass_secret" {
		t.Fatalf("secrets failed roundtrip decrypt: cap=%q flash=%q", cfg2.CaptchaAPIKey, cfg2.FlashProxy.Key)
	}
}

func TestImportAccountsAndSessionSig(t *testing.T) {
	st, err := New(t.TempDir())
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}
	added, updated, err := st.ImportAccountsText("acc1|pass1|sv2\nacc2:pass2:3\nacc1|newpass1|sv2", "sv1", 29)
	if err != nil {
		t.Fatalf("ImportAccountsText: %v", err)
	}
	if added != 2 || updated != 1 {
		t.Fatalf("expected added=2 updated=1, got %d/%d", added, updated)
	}
	accs := st.GetAccounts()
	if len(accs) != 2 || accs[0].Password != "newpass1" || accs[1].Server != "sv3" {
		t.Fatalf("unexpected accounts: %+v", accs)
	}

	sig1 := ComputeSessionSig("acc_abc")
	sig2 := ComputeSessionSig("acc_abc")
	if len(sig1) != 16 || sig1 != sig2 {
		t.Fatalf("ComputeSessionSig invalid: %q", sig1)
	}
	if sig1 == ComputeSessionSig("acc_xyz") {
		t.Fatalf("session sig collision")
	}

	acc, err := st.UpsertAccount(model.Account{ID: accs[0].ID, Username: accs[0].Username, Server: "sv2"})
	if err != nil || acc.Password != "newpass1" {
		t.Fatalf("empty password upsert should preserve password: %v %+v", err, acc)
	}
}
