package captcha

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

func TestEffectiveURLAndParseAnswer(t *testing.T) {
	if got := EffectiveURL(""); got != DefaultAPIURL {
		t.Fatalf("empty URL must fallback to %q, got %q", DefaultAPIURL, got)
	}
	if got := EffectiveURL(" http://127.0.0.1:8000/api/solve "); got != "http://127.0.0.1:8000/api/solve" {
		t.Fatalf("custom URL mismatch: %q", got)
	}

	cases := []struct {
		raw  string
		want string
	}{
		{"true|373991", "373991"},
		{"OK|15973", "15973"},
		{`{"ok":true,"captcha":"91357"}`, "91357"},
		{`{"status":0,"text":"75319"}`, "75319"},
		{"false|Sai API key", ""},
		{`{"ok":false,"error":"Key bị khóa"}`, ""},
	}
	for _, tc := range cases {
		got, _ := ParseAnswer(tc.raw)
		if got != tc.want {
			t.Fatalf("ParseAnswer(%q) = %q, want %q", tc.raw, got, tc.want)
		}
	}
}

func TestSolveAndCheckKey(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/api/solve-text":
			if r.Header.Get("X-API-Key") != "ab_good" {
				w.WriteHeader(http.StatusUnauthorized)
				_, _ = w.Write([]byte("false|Sai key"))
				return
			}
			if err := r.ParseForm(); err != nil || r.FormValue("captcha") == "" {
				w.WriteHeader(http.StatusBadRequest)
				_, _ = w.Write([]byte("false|Thiếu ảnh"))
				return
			}
			_, _ = w.Write([]byte("true|735131"))
		case "/api/key-info":
			w.Header().Set("Content-Type", "application/json")
			if r.URL.Query().Get("key") == "ab_good" {
				_ = json.NewEncoder(w).Encode(map[string]interface{}{
					"ok": true, "label": "Khach A", "enabled": true, "expired": false,
					"daily_limit": 500, "today_used": 10, "rpm_limit": 60,
				})
				return
			}
			w.WriteHeader(http.StatusNotFound)
			_ = json.NewEncoder(w).Encode(map[string]interface{}{"ok": false, "error": "API key không tồn tại."})
		default:
			http.NotFound(w, r)
		}
	}))
	defer srv.Close()

	solveURL := srv.URL + "/api/solve-text"
	ans, _, err := SolveBase64(context.Background(), solveURL, "ab_good", "iVBORw0KGgo=")
	if err != nil || ans != "735131" {
		t.Fatalf("SolveBase64 failed: ans=%q err=%v", ans, err)
	}
	if _, _, err := SolveBase64(context.Background(), solveURL, "ab_bad", "iVBORw0KGgo="); err == nil {
		t.Fatal("expected error for bad key")
	}

	okRes := CheckKey(context.Background(), solveURL, "ab_good")
	if !okRes.Alive || okRes.Protocol != "key-info" || !strings.Contains(okRes.Detail, "10/500") {
		t.Fatalf("CheckKey alive mismatch: %+v", okRes)
	}
	badRes := CheckKey(context.Background(), solveURL, "ab_bad")
	if badRes.Alive || badRes.Status != "dead" {
		t.Fatalf("CheckKey dead mismatch: %+v", badRes)
	}
}

func TestSolveWithMetaAndFeedbackLoop(t *testing.T) {
	imgB64 := "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
	wantSID := SHA256Base64Bytes(imgB64)
	if !IsValidSampleID(wantSID) {
		t.Fatalf("invalid computed sha256: %q", wantSID)
	}

	var gotFeedbacks []map[string]interface{}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/api/solve-text":
			w.Header().Set("X-Sample-Id", wantSID)
			_, _ = w.Write([]byte("true|13579"))
		case "/api/feedback":
			if r.Header.Get("X-API-Key") != "ab_good" {
				w.WriteHeader(http.StatusForbidden)
				return
			}
			var payload map[string]interface{}
			if err := json.NewDecoder(r.Body).Decode(&payload); err != nil {
				w.WriteHeader(http.StatusBadRequest)
				return
			}
			gotFeedbacks = append(gotFeedbacks, payload)
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"ok":true,"recorded":true}`))
		default:
			http.NotFound(w, r)
		}
	}))
	defer srv.Close()

	solveURL := srv.URL + "/api/solve-text"
	res, err := SolveBase64WithMeta(context.Background(), solveURL, "ab_good", imgB64)
	if err != nil || res.Answer != "13579" || res.SampleID != wantSID {
		t.Fatalf("SolveBase64WithMeta mismatch: res=%+v err=%v", res, err)
	}

	// ok=true must NOT upload image_base64
	if err := SendFeedback(context.Background(), solveURL, "ab_good", FeedbackPayload{
		SampleID: res.SampleID, OK: true, Predicted: res.Answer, ImageB64: imgB64,
	}); err != nil {
		t.Fatalf("SendFeedback ok=true error: %v", err)
	}
	// ok=false MUST attach predicted + image_base64
	if err := SendFeedback(context.Background(), solveURL, "ab_good", FeedbackPayload{
		SampleID: res.SampleID, OK: false, Predicted: res.Answer, ImageB64: imgB64,
	}); err != nil {
		t.Fatalf("SendFeedback ok=false error: %v", err)
	}
	// Empty sample_id (e.g. third-party service) must be silent no-op
	if err := SendFeedback(context.Background(), solveURL, "ab_good", FeedbackPayload{
		SampleID: "", OK: true,
	}); err != nil {
		t.Fatalf("SendFeedback empty sample_id should be no-op: %v", err)
	}

	if len(gotFeedbacks) != 2 {
		t.Fatalf("expected 2 feedback POSTs, got %d", len(gotFeedbacks))
	}
	if gotFeedbacks[0]["ok"] != true || gotFeedbacks[0]["image_base64"] != nil {
		t.Fatalf("ok=true payload unexpected: %+v", gotFeedbacks[0])
	}
	if gotFeedbacks[1]["ok"] != false || gotFeedbacks[1]["predicted"] != "13579" || gotFeedbacks[1]["image_base64"] != imgB64 {
		t.Fatalf("ok=false payload unexpected: %+v", gotFeedbacks[1])
	}
}
