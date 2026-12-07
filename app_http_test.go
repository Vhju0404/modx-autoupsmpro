package main

import (
	"bytes"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestHTTPAPIContract(t *testing.T) {
	app, err := NewApp(t.TempDir(), 0, 29308)
	if err != nil {
		t.Fatalf("NewApp: %v", err)
	}
	if err := app.Start(); err != nil {
		t.Fatalf("app.Start: %v", err)
	}
	defer app.Shutdown()

	h := app.HTTPHandler()

	// 1. Health endpoint
	rec := httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/api/health", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("GET /api/health code=%d", rec.Code)
	}

	// 2. Import accounts
	body := bytes.NewBufferString(`{"text":"demo1|pw1|sv1\ndemo2|pw2|sv2","default_server":"sv1","default_map_id":29}`)
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodPost, "/api/accounts/import", body))
	if rec.Code != http.StatusOK {
		t.Fatalf("POST /api/accounts/import code=%d body=%s", rec.Code, rec.Body.String())
	}

	// 3. Get state -> passwords stripped, 2 accounts present
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/api/state", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("GET /api/state code=%d", rec.Code)
	}
	var snap struct {
		Accounts []struct {
			Account struct {
				ID       string `json:"id"`
				Username string `json:"username"`
				Password string `json:"password"`
			} `json:"account"`
		} `json:"accounts"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &snap); err != nil {
		t.Fatalf("unmarshal state: %v", err)
	}
	if len(snap.Accounts) != 2 {
		t.Fatalf("expected 2 accounts, got %d", len(snap.Accounts))
	}
	if snap.Accounts[0].Account.Password != "" {
		t.Fatalf("password must never be exposed in /api/state")
	}

	// 4. Import static proxies
	pBody := bytes.NewBufferString(`{"text":"127.0.0.1:8080:u:p\nsocks5://127.0.0.1:1080","default_type":"http"}`)
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodPost, "/api/proxies/import", pBody))
	if rec.Code != http.StatusOK {
		t.Fatalf("POST /api/proxies/import code=%d body=%s", rec.Code, rec.Body.String())
	}

	// 5. Save settings with FlashProxy key and verify rotate works offline
	cfg := app.Store.GetSettings()
	cfg.FlashProxy.Enabled = true
	cfg.FlashProxy.Key = "fluser:flpass"
	cfg.FlashProxy.Package = "lite"
	cfgBytes, _ := json.Marshal(cfg)
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodPost, "/api/settings", bytes.NewReader(cfgBytes)))
	if rec.Code != http.StatusOK {
		t.Fatalf("POST /api/settings code=%d body=%s", rec.Code, rec.Body.String())
	}

	rotBody := bytes.NewBufferString(`{"account_id":"` + snap.Accounts[0].Account.ID + `"}`)
	rec = httptest.NewRecorder()
	h.ServeHTTP(rec, httptest.NewRequest(http.MethodPost, "/api/flashproxy/rotate", rotBody))
	if rec.Code != http.StatusOK {
		t.Fatalf("POST /api/flashproxy/rotate code=%d body=%s", rec.Code, rec.Body.String())
	}
}
