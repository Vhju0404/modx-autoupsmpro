package main

import (
	"context"
	"fmt"
	"net/http"
	"strings"
	"time"

	"auto-up-sm-pro/internal/captcha"
	"auto-up-sm-pro/internal/model"
	"auto-up-sm-pro/internal/notify"
	"auto-up-sm-pro/internal/proxy"
)

func (a *App) handleSettings(w http.ResponseWriter, r *http.Request) {
	switch r.Method {
	case http.MethodGet:
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "settings": a.Store.GetSettings()})
	case http.MethodPost, http.MethodPut:
		prev := a.Store.GetSettings()
		var next model.Settings
		if err := decodeJSON(r, &next); err != nil {
			writeJSONError(w, http.StatusBadRequest, "JSON cấu hình không hợp lệ: "+err.Error())
			return
		}
		saved, err := a.Store.SaveSettings(next)
		if err != nil {
			writeJSONError(w, http.StatusInternalServerError, err.Error())
			return
		}
		// Nếu người dùng đổi Map/Khu chung -> tự gỡ khóa riêng/Goback bị trùng mốc cũ để toàn dàn acc đi theo ngay
		if prev.FarmMapID != saved.FarmMapID || prev.FarmZoneID != saved.FarmZoneID {
			accs := a.Store.GetAccounts()
			for i := range accs {
				changed := false
				if prev.FarmMapID != saved.FarmMapID && accs[i].FarmMapID == prev.FarmMapID {
					accs[i].FarmMapID = -1
					changed = true
				}
				if prev.FarmZoneID != saved.FarmZoneID && accs[i].FarmZoneID == prev.FarmZoneID {
					accs[i].FarmZoneID = -1
					changed = true
				}
				if prev.FarmMapID != saved.FarmMapID && accs[i].GobackMapID == prev.FarmMapID {
					accs[i].GobackMapID = -1
					accs[i].GobackUseCoords = false
					changed = true
				}
				if prev.FarmZoneID != saved.FarmZoneID && accs[i].GobackZoneID == prev.FarmZoneID {
					accs[i].GobackZoneID = -1
					changed = true
				}
				if changed {
					_, _ = a.Store.UpsertAccount(accs[i])
				}
			}
		}
		// Nếu người dùng đổi Key/Gói/Quốc gia FlashProxy -> xóa pool cũ để lượt sau lấy đúng lease mới
		if prev.FlashProxy.Key != saved.FlashProxy.Key ||
			prev.FlashProxy.Package != saved.FlashProxy.Package ||
			prev.FlashProxy.Country != saved.FlashProxy.Country {
			a.Manager.ClearFlashPool()
		}
		a.Manager.BroadcastConfigSync()
		if prev.EcoMode != saved.EcoMode || prev.FpsLimit != saved.FpsLimit {
			a.Manager.BroadcastHotCommand("eco_mode", map[string]interface{}{
				"mode": saved.EcoMode,
				"fps":  saved.FpsLimit,
			})
		}
		if prev.WindowWidth != saved.WindowWidth || prev.WindowHeight != saved.WindowHeight {
			a.Manager.BroadcastHotCommand("resize", map[string]interface{}{
				"width":  saved.WindowWidth,
				"height": saved.WindowHeight,
			})
			if saved.AutoArrangeWindows {
				a.Manager.ScheduleAutoArrange()
			}
		}
		if prev.PrivacyMode != saved.PrivacyMode {
			a.Manager.SetPrivacyMode(saved.PrivacyMode)
		}
		if saved.CaptchaAutoSolve && (prev.CaptchaAPIKey != saved.CaptchaAPIKey || !prev.CaptchaAutoSolve) {
			go a.Manager.RetryPendingCaptchas()
		}
		a.NotifyStateChanged()
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "settings": saved})
	default:
		writeJSONError(w, http.StatusMethodNotAllowed, "phương thức không hỗ trợ")
	}
}

func (a *App) handleServers(w http.ResponseWriter, r *http.Request) {
	switch r.Method {
	case http.MethodGet:
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "servers": a.Store.GetServers()})
	case http.MethodPost, http.MethodPut:
		var list []model.ServerConfig
		if err := decodeJSON(r, &list); err != nil {
			writeJSONError(w, http.StatusBadRequest, "danh sách máy chủ không hợp lệ")
			return
		}
		if err := a.Store.SaveServers(list); err != nil {
			writeJSONError(w, http.StatusInternalServerError, err.Error())
			return
		}
		a.NotifyStateChanged()
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "servers": a.Store.GetServers()})
	default:
		writeJSONError(w, http.StatusMethodNotAllowed, "phương thức không hỗ trợ")
	}
}

func (a *App) handleImportProxies(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		Text        string `json:"text"`
		DefaultType string `json:"default_type"`
	}
	if err := decodeJSON(r, &req); err != nil {
		writeJSONError(w, http.StatusBadRequest, "JSON không hợp lệ")
		return
	}
	existing := a.Store.GetProxies()
	seen := make(map[string]bool, len(existing))
	for _, p := range existing {
		seen[proxy.NormalizeRaw(p)] = true
	}
	added := 0
	for _, line := range strings.Split(strings.ReplaceAll(req.Text, "\r\n", "\n"), "\n") {
		parsed, err := proxy.ParseLine(line, req.DefaultType)
		if err != nil {
			continue
		}
		norm := proxy.NormalizeRaw(parsed)
		if seen[norm] {
			continue
		}
		seen[norm] = true
		parsed.ID = fmt.Sprintf("prx_%d_%d", time.Now().UnixNano(), added)
		existing = append(existing, parsed)
		added++
	}
	if err := a.Store.SaveProxies(existing); err != nil {
		writeJSONError(w, http.StatusInternalServerError, err.Error())
		return
	}
	a.Manager.AddLog("INFO", "PROXY", fmt.Sprintf("Đã nhập thêm %d proxy tĩnh", added))
	a.NotifyStateChanged()
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "added": added, "total": len(existing)})
}

func (a *App) handleCheckProxies(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	list := a.Store.GetProxies()
	if len(list) == 0 {
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "proxies": list, "live": 0, "die": 0})
		return
	}
	ctx, cancel := context.WithTimeout(r.Context(), 35*time.Second)
	defer cancel()
	checked := proxy.CheckBatch(ctx, list, "dragon1.teamobi.com", 14445, 12)
	_ = a.Store.SaveProxies(checked)
	live, die := 0, 0
	for _, p := range checked {
		if p.Status == "live" {
			live++
		} else {
			die++
		}
	}
	a.Manager.AddLog("INFO", "PROXY", fmt.Sprintf("Kiểm tra proxy tĩnh xong: %d live / %d die", live, die))
	a.NotifyStateChanged()
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "proxies": checked, "live": live, "die": die})
}

func (a *App) handleDeleteProxies(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		IDs     []string `json:"ids"`
		OnlyDie bool     `json:"only_die"`
		All     bool     `json:"all"`
	}
	if err := decodeJSON(r, &req); err != nil {
		writeJSONError(w, http.StatusBadRequest, "JSON không hợp lệ")
		return
	}
	list := a.Store.GetProxies()
	if req.All {
		_ = a.Store.SaveProxies([]model.ProxyItem{})
		a.NotifyStateChanged()
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "deleted": len(list)})
		return
	}
	idSet := make(map[string]bool, len(req.IDs))
	for _, id := range req.IDs {
		idSet[id] = true
	}
	kept := make([]model.ProxyItem, 0, len(list))
	deleted := 0
	for _, p := range list {
		if (req.OnlyDie && p.Status == "die") || idSet[p.ID] {
			deleted++
			continue
		}
		kept = append(kept, p)
	}
	_ = a.Store.SaveProxies(kept)
	a.NotifyStateChanged()
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "deleted": deleted})
}

func (a *App) handleFlashProxyTest(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	cfg := a.Store.GetSettings().FlashProxy
	var req model.FlashProxyConfig
	if err := decodeJSON(r, &req); err == nil {
		if strings.TrimSpace(req.Key) != "" {
			cfg.Key = req.Key
		}
		if strings.TrimSpace(req.Package) != "" {
			cfg.Package = req.Package
		}
		if strings.TrimSpace(req.Country) != "" {
			cfg.Country = req.Country
		}
		if req.HoldMinutes > 0 {
			cfg.HoldMinutes = req.HoldMinutes
		}
	}
	ctx, cancel := context.WithTimeout(r.Context(), 15*time.Second)
	defer cancel()
	res := proxy.CheckFlashLive(ctx, cfg)
	writeJSON(w, http.StatusOK, res)
}

func (a *App) handleFlashProxyRotate(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		AccountID string `json:"account_id"`
	}
	if err := decodeJSON(r, &req); err != nil || req.AccountID == "" {
		writeJSONError(w, http.StatusBadRequest, "thiếu account_id")
		return
	}
	masked, err := a.Manager.RotateFlashProxyAccount(req.AccountID)
	if err != nil {
		writeJSONError(w, http.StatusBadRequest, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "proxy": masked})
}

func (a *App) handleFlashProxyRotateAll(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	count, err := a.Manager.RotateAllFlashProxies()
	if err != nil {
		writeJSONError(w, http.StatusBadRequest, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "rotated": count})
}

func (a *App) handleCaptchaTest(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	cfg := a.Store.GetSettings()
	var req struct {
		APIKey string `json:"api_key"`
		URL    string `json:"url"`
	}
	if err := decodeJSON(r, &req); err == nil {
		if strings.TrimSpace(req.APIKey) != "" {
			cfg.CaptchaAPIKey = req.APIKey
		}
		if strings.TrimSpace(req.URL) != "" {
			cfg.CaptchaURL = req.URL
		}
	}
	ctx, cancel := context.WithTimeout(r.Context(), 10*time.Second)
	defer cancel()
	res := captcha.CheckKey(ctx, cfg.CaptchaURL, cfg.CaptchaAPIKey)
	writeJSON(w, http.StatusOK, res)
}

func (a *App) handleCaptchaManual(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		AccountID string `json:"account_id"`
		Answer    string `json:"answer"`
	}
	if err := decodeJSON(r, &req); err != nil || req.AccountID == "" {
		writeJSONError(w, http.StatusBadRequest, "thiếu account_id hoặc answer")
		return
	}
	if err := a.Manager.SubmitManualCaptcha(req.AccountID, req.Answer); err != nil {
		writeJSONError(w, http.StatusBadRequest, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true})
}

func (a *App) handleTelegramTest(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	cfg := a.Store.GetSettings()
	var req struct {
		Token  string `json:"token"`
		ChatID string `json:"chat_id"`
	}
	if err := decodeJSON(r, &req); err == nil {
		if strings.TrimSpace(req.Token) != "" {
			cfg.TelegramToken = req.Token
		}
		if strings.TrimSpace(req.ChatID) != "" {
			cfg.TelegramChatID = req.ChatID
		}
	}
	err := notify.SendTelegram(cfg.TelegramToken, cfg.TelegramChatID,
		"✅ Kết nối thử nghiệm thành công từ MOD X · H TEAM — Auto Up SM & Vàng Pro v2.5.0")
	if err != nil {
		writeJSONError(w, http.StatusBadRequest, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true})
}

func (a *App) handleHotAction(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		AccountID string                 `json:"account_id"`
		Action    string                 `json:"action"`
		Params    map[string]interface{} `json:"params,omitempty"`
	}
	if err := decodeJSON(r, &req); err != nil || strings.TrimSpace(req.Action) == "" {
		writeJSONError(w, http.StatusBadRequest, "thiếu action")
		return
	}
	switch req.Action {
	case "arrange":
		n := a.Manager.ArrangeAllWindows()
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "arranged": n})
		return
	case "focus":
		ok := a.Manager.FocusWindow(req.AccountID)
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": ok})
		return
	case "privacy":
		cfg := a.Store.GetSettings()
		if v, ok := req.Params["enabled"].(bool); ok {
			cfg.PrivacyMode = v
		} else {
			cfg.PrivacyMode = !cfg.PrivacyMode
		}
		_, _ = a.Store.SaveSettings(cfg)
		a.Manager.SetPrivacyMode(cfg.PrivacyMode)
		a.NotifyStateChanged()
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "privacy_mode": cfg.PrivacyMode})
		return
	case "reset_daily_time":
		n := a.Manager.ResetDailyTime(req.AccountID)
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "reset": n})
		return
	case "spread_zones":
		var ids []string
		if rawIDs, ok := req.Params["ids"].([]interface{}); ok {
			for _, it := range rawIDs {
				if s, ok2 := it.(string); ok2 && strings.TrimSpace(s) != "" {
					ids = append(ids, s)
				}
			}
		}
		startZone := 0
		if v, ok := req.Params["start_zone"].(float64); ok {
			startZone = int(v)
		}
		step := 1
		if v, ok := req.Params["step"].(float64); ok && int(v) > 0 {
			step = int(v)
		}
		resetAuto, _ := req.Params["reset_auto"].(bool)
		n, err := a.Manager.SpreadAccountZones(ids, startZone, step, resetAuto)
		if err != nil {
			writeJSONError(w, http.StatusInternalServerError, err.Error())
			return
		}
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "updated": n})
		return
	case "spread_maps":
		var ids []string
		if rawIDs, ok := req.Params["ids"].([]interface{}); ok {
			for _, it := range rawIDs {
				if s, ok2 := it.(string); ok2 && strings.TrimSpace(s) != "" {
					ids = append(ids, s)
				}
			}
		}
		var mapIDs []int
		if rawMaps, ok := req.Params["map_ids"].([]interface{}); ok {
			for _, it := range rawMaps {
				if v, ok2 := it.(float64); ok2 {
					mapIDs = append(mapIDs, int(v))
				}
			}
		}
		resetCommon, _ := req.Params["reset_common"].(bool)
		resetGoback := true
		if v, ok := req.Params["reset_goback"].(bool); ok {
			resetGoback = v
		}
		n, err := a.Manager.SpreadAccountMaps(ids, mapIDs, resetCommon, resetGoback)
		if err != nil {
			writeJSONError(w, http.StatusBadRequest, err.Error())
			return
		}
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "updated": n})
		return
	}

	if req.AccountID == "" || req.AccountID == "all" {
		a.Manager.BroadcastHotCommand(req.Action, req.Params)
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true})
		return
	}
	if err := a.Manager.SendHotCommand(req.AccountID, req.Action, req.Params); err != nil {
		writeJSONError(w, http.StatusBadRequest, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true})
}
