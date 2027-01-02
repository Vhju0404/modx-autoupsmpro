package main

import (
	"encoding/json"
	"fmt"
	"io"
	"io/fs"
	"net/http"
	"strings"
	"time"

	"auto-up-sm-pro/internal/model"
)

func (a *App) HTTPHandler() http.Handler {
	mux := http.NewServeMux()

	mux.HandleFunc("/api/health", a.handleHealth)
	mux.HandleFunc("/api/state", a.handleGetState)
	mux.HandleFunc("/api/events", a.handleSSE)

	// Tài khoản
	mux.HandleFunc("/api/accounts", a.handleAccounts)
	mux.HandleFunc("/api/accounts/import", a.handleImportAccounts)
	mux.HandleFunc("/api/accounts/bulk-delete", a.handleBulkDeleteAccounts)
	mux.HandleFunc("/api/accounts/bulk-update", a.handleBulkUpdateAccounts)
	mux.HandleFunc("/api/accounts/start", a.handleStartAccounts)
	mux.HandleFunc("/api/accounts/stop", a.handleStopAccounts)
	mux.HandleFunc("/api/accounts/switch-mode", a.handleSwitchMode)
	mux.HandleFunc("/api/accounts/soi", a.handleOpenSoi)

	// Cấu hình & Máy chủ
	mux.HandleFunc("/api/settings", a.handleSettings)
	mux.HandleFunc("/api/servers", a.handleServers)

	// Proxy tĩnh & FlashProxy xoay
	mux.HandleFunc("/api/proxies/import", a.handleImportProxies)
	mux.HandleFunc("/api/proxies/check", a.handleCheckProxies)
	mux.HandleFunc("/api/proxies/delete", a.handleDeleteProxies)
	mux.HandleFunc("/api/flashproxy/test", a.handleFlashProxyTest)
	mux.HandleFunc("/api/flashproxy/rotate", a.handleFlashProxyRotate)
	mux.HandleFunc("/api/flashproxy/rotate-all", a.handleFlashProxyRotateAll)

	// Captcha, Telegram, Cập nhật tự động & Lệnh nóng điều khiển live
	mux.HandleFunc("/api/captcha/test", a.handleCaptchaTest)
	mux.HandleFunc("/api/captcha/manual", a.handleCaptchaManual)
	mux.HandleFunc("/api/telegram/test", a.handleTelegramTest)
	mux.HandleFunc("/api/action", a.handleHotAction)
	mux.HandleFunc("/api/update/check", a.handleUpdateCheck)
	mux.HandleFunc("/api/update/apply", a.handleUpdateApply)

	// Tài nguyên Web QLTK nhúng sẵn
	sub, err := fs.Sub(embeddedFrontend, "frontend")
	if err == nil {
		fileServer := http.FileServer(http.FS(sub))
		mux.Handle("/", http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			if strings.HasPrefix(r.URL.Path, "/api/") {
				writeJSONError(w, http.StatusNotFound, "không tìm thấy API")
				return
			}
			if r.URL.Path == "/" || strings.HasSuffix(r.URL.Path, ".html") || strings.HasSuffix(r.URL.Path, ".js") || strings.HasSuffix(r.URL.Path, ".css") {
				w.Header().Set("Cache-Control", "no-store")
			}
			fileServer.ServeHTTP(w, r)
		}))
	}

	return mux
}

func (a *App) handleHealth(w http.ResponseWriter, r *http.Request) {
	writeJSON(w, http.StatusOK, map[string]interface{}{
		"ok":          true,
		"app":         "MOD X · H TEAM — Auto Up SM & Vàng Pro",
		"version":     AppVersion,
		"web_port":    a.WebPort(),
		"socket_port": a.Store.GetSettings().SocketPort,
		"time":        model.NowUnixMs(),
	})
}

func (a *App) handleGetState(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodGet {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ GET")
		return
	}
	writeJSON(w, http.StatusOK, a.State())
}

func (a *App) handleSSE(w http.ResponseWriter, r *http.Request) {
	flusher, ok := w.(http.Flusher)
	if !ok {
		writeJSONError(w, http.StatusInternalServerError, "trình duyệt không hỗ trợ SSE")
		return
	}
	w.Header().Set("Content-Type", "text/event-stream; charset=utf-8")
	w.Header().Set("Cache-Control", "no-cache")
	w.Header().Set("Connection", "keep-alive")

	if snap, err := json.Marshal(a.State()); err == nil {
		_, _ = fmt.Fprintf(w, "event: state\ndata: %s\n\n", snap)
		flusher.Flush()
	}

	ch, cancel := a.Subscribe()
	defer cancel()

	ping := time.NewTicker(15 * time.Second)
	defer ping.Stop()

	ctx := r.Context()
	for {
		select {
		case <-ctx.Done():
			return
		case <-a.stopCh:
			return
		case <-ping.C:
			_, _ = io.WriteString(w, ": ping\n\n")
			flusher.Flush()
		case msg, ok := <-ch:
			if !ok {
				return
			}
			_, _ = fmt.Fprintf(w, "event: %s\ndata: %s\n\n", msg.Event, msg.Data)
			flusher.Flush()
		}
	}
}

func decodeJSON(r *http.Request, dst interface{}) error {
	defer r.Body.Close()
	lim := io.LimitReader(r.Body, 2*1024*1024)
	dec := json.NewDecoder(lim)
	return dec.Decode(dst)
}

func writeJSON(w http.ResponseWriter, code int, v interface{}) {
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	w.Header().Set("Cache-Control", "no-store")
	w.WriteHeader(code)
	_ = json.NewEncoder(w).Encode(v)
}

func writeJSONError(w http.ResponseWriter, code int, msg string) {
	writeJSON(w, code, map[string]interface{}{
		"ok":    false,
		"error": msg,
	})
}
