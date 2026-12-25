package manager

import (
	"encoding/base64"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"sync"
	"testing"
	"time"

	"auto-up-sm-pro/internal/captcha"
	"auto-up-sm-pro/internal/model"
	"auto-up-sm-pro/internal/socket"
	"auto-up-sm-pro/internal/store"
)

func TestCaptchaFeedbackAutoOkWrongAndManualGuard(t *testing.T) {
	img1 := base64.StdEncoding.EncodeToString([]byte{0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x01, 0x02})
	img2 := base64.StdEncoding.EncodeToString([]byte{0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x09, 0x08})
	sid1 := captcha.SHA256Base64Bytes(img1)
	sid2 := captcha.SHA256Base64Bytes(img2)

	var mu sync.Mutex
	var feedbacks []map[string]interface{}
	fbCh := make(chan map[string]interface{}, 8)

	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/api/solve-text":
			_ = r.ParseForm()
			raw := r.FormValue("captcha")
			sid := captcha.SHA256Base64Bytes(raw)
			w.Header().Set("X-Sample-Id", sid)
			_, _ = w.Write([]byte("true|13579"))
		case "/api/feedback":
			var m map[string]interface{}
			if err := json.NewDecoder(r.Body).Decode(&m); err == nil {
				mu.Lock()
				feedbacks = append(feedbacks, m)
				mu.Unlock()
				fbCh <- m
			}
			_, _ = w.Write([]byte(`{"ok":true,"recorded":true}`))
		default:
			http.NotFound(w, r)
		}
	}))
	defer srv.Close()

	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	acc, err := st.UpsertAccount(model.Account{Username: "fb_tester", Password: "pw", Server: "sv1", Enabled: true})
	if err != nil {
		t.Fatalf("UpsertAccount: %v", err)
	}
	cfg := st.GetSettings()
	cfg.CaptchaAutoSolve = true
	cfg.CaptchaAPIKey = "ab_test_key"
	cfg.CaptchaURL = srv.URL + "/api/solve-text"
	_, _ = st.SaveSettings(cfg)

	mgr := New(st, nil)
	defer mgr.cancel()

	waitSolved := func(wantSID string) {
		deadline := time.Now().Add(3 * time.Second)
		for time.Now().Before(deadline) {
			mgr.capGate.mu.Lock()
			rec, ok := mgr.capGate.lastSolved[acc.ID]
			mgr.capGate.mu.Unlock()
			if ok && rec.sampleID == wantSID {
				return
			}
			time.Sleep(15 * time.Millisecond)
		}
		t.Fatalf("timeout waiting lastSolved=%s", wantSID)
	}

	// 1. Solve img1 -> client emits captcha_result: ok -> sends ok=true exactly once
	mgr.handleCaptcha(acc.ID, socket.CaptchaPayload{RequestID: "r1", ImageB64: img1})
	waitSolved(sid1)
	mgr.handleEvent(acc.ID, socket.EventPayload{Kind: "captcha_result", Message: "ok"})
	mgr.handleEvent(acc.ID, socket.EventPayload{Kind: "captcha_result", Message: "ok"}) // duplicate must be ignored
	select {
	case fb := <-fbCh:
		if fb["sample_id"] != sid1 || fb["ok"] != true || fb["image_base64"] != nil {
			t.Fatalf("unexpected ok feedback: %+v", fb)
		}
	case <-time.After(3 * time.Second):
		t.Fatal("timeout waiting ok feedback")
	}

	// 2. Solve img1 -> server sends NEW image img2 (different sha256) -> auto-reports img1 as ok=false with image_base64!
	mgr.capGate.mu.Lock()
	delete(mgr.capGate.lastAt, acc.ID)
	mgr.capGate.mu.Unlock()
	mgr.handleCaptcha(acc.ID, socket.CaptchaPayload{RequestID: "r2", ImageB64: img1})
	waitSolved(sid1)
	mgr.handleCaptcha(acc.ID, socket.CaptchaPayload{RequestID: "r3", ImageB64: img2})
	select {
	case fb := <-fbCh:
		if fb["sample_id"] != sid1 || fb["ok"] != false || fb["image_base64"] != img1 || fb["predicted"] != "13579" {
			t.Fatalf("unexpected replacement wrong feedback: %+v", fb)
		}
	case <-time.After(3 * time.Second):
		t.Fatal("timeout waiting replacement wrong feedback")
	}
	waitSolved(sid2)

	// 3. User submits manual captcha -> clears lastSolved -> subsequent ok event MUST NOT credit AI
	_ = mgr.SubmitManualCaptcha(acc.ID, "97531")
	mgr.handleEvent(acc.ID, socket.EventPayload{Kind: "captcha_result", Message: "ok"})
	time.Sleep(120 * time.Millisecond)

	mu.Lock()
	total := len(feedbacks)
	mu.Unlock()
	if total != 2 {
		t.Fatalf("expected exactly 2 feedbacks (no duplicate, no manual-poison), got %d", total)
	}
}
