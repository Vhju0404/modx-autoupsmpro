package main

import (
	"fmt"
	"net/http"
	"strings"

	"auto-up-sm-pro/internal/model"
)

func (a *App) handleAccounts(w http.ResponseWriter, r *http.Request) {
	switch r.Method {
	case http.MethodGet:
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "accounts": a.State().Accounts})
	case http.MethodPost, http.MethodPut:
		var acc model.Account
		if err := decodeJSON(r, &acc); err != nil {
			writeJSONError(w, http.StatusBadRequest, "dữ liệu tài khoản không hợp lệ: "+err.Error())
			return
		}
		if strings.TrimSpace(acc.Username) == "" {
			writeJSONError(w, http.StatusBadRequest, "tên đăng nhập không được trống")
			return
		}
		if acc.ID == "" && strings.TrimSpace(acc.Password) == "" {
			writeJSONError(w, http.StatusBadRequest, "mật khẩu không được trống")
			return
		}
		saved, err := a.Store.UpsertAccount(acc)
		if err != nil {
			writeJSONError(w, http.StatusInternalServerError, err.Error())
			return
		}
		a.Manager.SendConfigSyncTo(saved.ID)
		a.NotifyStateChanged()
		saved.Password = ""
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "account": saved})
	default:
		writeJSONError(w, http.StatusMethodNotAllowed, "phương thức không hỗ trợ")
	}
}

func (a *App) handleImportAccounts(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		Text          string `json:"text"`
		DefaultServer string `json:"default_server"`
		DefaultMapID  *int   `json:"default_map_id"`
	}
	if err := decodeJSON(r, &req); err != nil {
		writeJSONError(w, http.StatusBadRequest, "JSON không hợp lệ")
		return
	}
	if req.DefaultServer == "" {
		req.DefaultServer = "sv1"
	}
	defMapID := -1
	if req.DefaultMapID != nil && *req.DefaultMapID >= -1 && *req.DefaultMapID <= 250 {
		defMapID = *req.DefaultMapID
	}
	added, updated, err := a.Store.ImportAccountsText(req.Text, req.DefaultServer, defMapID)
	if err != nil {
		writeJSONError(w, http.StatusInternalServerError, err.Error())
		return
	}
	a.Manager.AddLog("INFO", "HỆ THỐNG", fmt.Sprintf("Nhập tài khoản: +%d mới, %d cập nhật", added, updated))
	a.NotifyStateChanged()
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "added": added, "updated": updated})
}

func (a *App) handleBulkDeleteAccounts(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		IDs []string `json:"ids"`
	}
	if err := decodeJSON(r, &req); err != nil {
		writeJSONError(w, http.StatusBadRequest, "JSON không hợp lệ")
		return
	}
	for _, id := range req.IDs {
		a.Manager.StopAccount(id)
	}
	deleted, err := a.Store.DeleteAccounts(req.IDs)
	if err != nil {
		writeJSONError(w, http.StatusInternalServerError, err.Error())
		return
	}
	a.NotifyStateChanged()
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "deleted": deleted})
}

func (a *App) handleBulkUpdateAccounts(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		IDs             []string `json:"ids"`
		FarmMapID       *int     `json:"farm_map_id,omitempty"`
		FarmZoneID      *int     `json:"farm_zone_id,omitempty"`
		ProxyMode       *string  `json:"proxy_mode,omitempty"`
		RunMode         *string  `json:"run_mode,omitempty"`
		GobackEnabled   *bool    `json:"goback_enabled,omitempty"`
		GobackMapID     *int     `json:"goback_map_id,omitempty"`
		GobackZoneID    *int     `json:"goback_zone_id,omitempty"`
		GobackUseCoords *bool    `json:"goback_use_coords,omitempty"`
		TargetPower     *int64   `json:"target_power,omitempty"`
		TargetGold      *int64   `json:"target_gold,omitempty"`
		Enabled         *bool    `json:"enabled,omitempty"`
	}
	if err := decodeJSON(r, &req); err != nil {
		writeJSONError(w, http.StatusBadRequest, "JSON không hợp lệ")
		return
	}
	idSet := make(map[string]bool, len(req.IDs))
	for _, id := range req.IDs {
		idSet[id] = true
	}
	accs := a.Store.GetAccounts()
	updated := 0
	for i := range accs {
		if len(idSet) > 0 && !idSet[accs[i].ID] {
			continue
		}
		if req.FarmMapID != nil {
			accs[i].FarmMapID = *req.FarmMapID
		}
		if req.FarmZoneID != nil {
			accs[i].FarmZoneID = *req.FarmZoneID
		}
		if req.ProxyMode != nil {
			accs[i].ProxyMode = strings.ToLower(strings.TrimSpace(*req.ProxyMode))
		}
		if req.RunMode != nil {
			accs[i].RunMode = strings.ToLower(strings.TrimSpace(*req.RunMode))
		}
		if req.GobackEnabled != nil {
			v := *req.GobackEnabled
			accs[i].GobackEnabled = &v
		}
		if req.GobackMapID != nil {
			accs[i].GobackMapID = *req.GobackMapID
		}
		if req.GobackZoneID != nil {
			accs[i].GobackZoneID = *req.GobackZoneID
		}
		if req.GobackUseCoords != nil {
			accs[i].GobackUseCoords = *req.GobackUseCoords
		}
		if req.TargetPower != nil {
			accs[i].TargetPower = *req.TargetPower
		}
		if req.TargetGold != nil {
			accs[i].TargetGold = *req.TargetGold
		}
		if req.Enabled != nil {
			accs[i].Enabled = *req.Enabled
		}
		updated++
	}
	if err := a.Store.SaveAccounts(accs); err != nil {
		writeJSONError(w, http.StatusInternalServerError, err.Error())
		return
	}
	a.Manager.BroadcastConfigSync()
	a.NotifyStateChanged()
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "updated": updated})
}

func (a *App) handleStartAccounts(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		IDs      []string `json:"ids"`
		All      bool     `json:"all"`
		Headless *bool    `json:"headless,omitempty"`
	}
	if err := decodeJSON(r, &req); err != nil {
		writeJSONError(w, http.StatusBadRequest, "JSON không hợp lệ")
		return
	}
	if req.All {
		hl := a.Store.GetSettings().Headless
		if req.Headless != nil {
			hl = *req.Headless
		}
		started, err := a.Manager.StartAllWithMode(hl)
		if err != nil {
			writeJSONError(w, http.StatusInternalServerError, err.Error())
			return
		}
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "started": started})
		return
	}
	started := 0
	var lastErr string
	for _, id := range req.IDs {
		var err error
		if req.Headless != nil {
			err = a.Manager.StartAccountWithMode(id, *req.Headless)
		} else {
			err = a.Manager.StartAccount(id)
		}
		if err != nil {
			lastErr = err.Error()
		} else {
			started++
		}
	}
	if started == 0 && lastErr != "" {
		writeJSONError(w, http.StatusBadRequest, lastErr)
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "started": started, "warning": lastErr})
}

func (a *App) handleStopAccounts(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		IDs []string `json:"ids"`
		All bool     `json:"all"`
	}
	if err := decodeJSON(r, &req); err != nil {
		writeJSONError(w, http.StatusBadRequest, "JSON không hợp lệ")
		return
	}
	if req.All {
		a.Manager.StopAll("dừng toàn bộ từ Web QLTK")
		writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true})
		return
	}
	for _, id := range req.IDs {
		a.Manager.StopAccount(id)
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true, "stopped": len(req.IDs)})
}

func (a *App) handleSwitchMode(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		AccountID string `json:"account_id"`
		Headless  bool   `json:"headless"`
	}
	if err := decodeJSON(r, &req); err != nil || req.AccountID == "" {
		writeJSONError(w, http.StatusBadRequest, "thiếu account_id")
		return
	}
	if err := a.Manager.SwitchAccountMode(req.AccountID, req.Headless); err != nil {
		writeJSONError(w, http.StatusBadRequest, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true})
}

func (a *App) handleOpenSoi(w http.ResponseWriter, r *http.Request) {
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
	if err := a.Manager.OpenRelayViewer(req.AccountID); err != nil {
		writeJSONError(w, http.StatusBadRequest, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{"ok": true})
}
