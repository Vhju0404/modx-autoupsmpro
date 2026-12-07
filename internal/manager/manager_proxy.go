package manager

import (
	"errors"
	"fmt"
	"strings"

	"auto-up-sm-pro/internal/model"
	"auto-up-sm-pro/internal/proxy"
)

// resolvedProxy kết quả phân giải proxy cho 1 tài khoản (fail-closed nếu proxy bắt buộc mà lỗi).
type resolvedProxy struct {
	URI          string
	Type         string
	DisplayLabel string
	FlashSession string
	FlashExpires int64
}

func (m *Manager) resolveProxyForAccount(acc model.Account, cfg model.Settings, forceRotateFlash bool) (resolvedProxy, error) {
	mode := strings.ToLower(strings.TrimSpace(acc.ProxyMode))
	if mode == "" {
		mode = strings.ToLower(strings.TrimSpace(cfg.DefaultProxyMode))
		if mode == "" {
			if cfg.FlashProxy.Enabled {
				mode = "flash"
			} else if strings.TrimSpace(acc.Proxy) != "" {
				mode = "static"
			} else {
				mode = "direct"
			}
		}
	}

	switch mode {
	case "flash":
		if strings.TrimSpace(cfg.FlashProxy.Key) == "" {
			if cfg.FlashProxy.FailClosed {
				return resolvedProxy{}, errors.New("FlashProxy đang bật nhưng chưa nhập Key (Fail-Closed: chặn chạy IP thật)")
			}
			return resolvedProxy{DisplayLabel: "Mạng nhà"}, nil
		}
		lease, err := m.flashPool.GetOrAcquire(acc.ID, cfg.FlashProxy, forceRotateFlash)
		if err != nil {
			if cfg.FlashProxy.FailClosed {
				return resolvedProxy{}, fmt.Errorf("lỗi cấp IP FlashProxy (Fail-Closed): %w", err)
			}
			return resolvedProxy{DisplayLabel: "Mạng nhà"}, nil
		}
		return resolvedProxy{
			URI:          lease.ProxyURI,
			Type:         "http",
			DisplayLabel: lease.MaskedURI,
			FlashSession: lease.SessionID,
			FlashExpires: lease.ExpiresAt.UnixMilli(),
		}, nil

	case "static":
		raw := strings.TrimSpace(acc.Proxy)
		pType := acc.ProxyType
		if raw == "" {
			// Lấy proxy tĩnh live từ danh sách dùng chung theo vòng quay ổn định
			proxies := m.store.GetProxies()
			var live []model.ProxyItem
			for _, p := range proxies {
				if p.Status == "live" || p.Status == "unknown" {
					live = append(live, p)
				}
			}
			if len(live) > 0 {
				idx := stableHash(acc.ID) % len(live)
				raw = proxy.NormalizeRaw(live[idx])
				pType = live[idx].Type
			}
		}
		if raw == "" {
			return resolvedProxy{}, errors.New("tài khoản chọn Proxy tĩnh nhưng chưa gắn proxy hợp lệ")
		}
		parsed, err := proxy.ParseLine(raw, pType)
		if err != nil {
			return resolvedProxy{}, fmt.Errorf("proxy tĩnh sai định dạng: %w", err)
		}
		norm := proxy.NormalizeRaw(parsed)
		return resolvedProxy{
			URI:          norm,
			Type:         parsed.Type,
			DisplayLabel: proxy.MaskProxy(norm),
		}, nil

	default:
		if strings.TrimSpace(acc.Proxy) != "" && !strings.EqualFold(acc.Proxy, "home") && !strings.EqualFold(acc.Proxy, "direct") {
			parsed, err := proxy.ParseLine(acc.Proxy, acc.ProxyType)
			if err != nil {
				return resolvedProxy{}, fmt.Errorf("proxy riêng sai định dạng: %w", err)
			}
			norm := proxy.NormalizeRaw(parsed)
			return resolvedProxy{
				URI:          norm,
				Type:         parsed.Type,
				DisplayLabel: proxy.MaskProxy(norm),
			}, nil
		}
		return resolvedProxy{DisplayLabel: "Mạng nhà"}, nil
	}
}

// RotateFlashProxyAccount xoay IP FlashProxy mới tức thì (0 cooldown) và khởi động lại phiên nếu đang chạy.
func (m *Manager) RotateFlashProxyAccount(accountID string) (string, error) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return "", errors.New("không tìm thấy tài khoản")
	}
	cfg := m.store.GetSettings()
	if strings.TrimSpace(cfg.FlashProxy.Key) == "" {
		return "", errors.New("chưa nhập Key FlashProxy trong tab Proxy")
	}
	lease, err := m.flashPool.GetOrAcquire(accountID, cfg.FlashProxy, true)
	if err != nil {
		return "", err
	}

	m.mu.Lock()
	rt := m.getOrCreateRuntimeLocked(accountID)
	wasRunning := rt.Status == "running" || rt.Status == "starting"
	wasHeadless := rt.RunningMode == "headless"
	rt.ActiveProxy = lease.MaskedURI
	rt.FlashSession = lease.SessionID
	rt.FlashExpires = lease.ExpiresAt.UnixMilli()
	appendAccHistoryLocked(rt, "[FLASH] Xoay IP mới "+lease.MaskedURI)
	m.mu.Unlock()

	m.addLog("INFO", acc.Username, "🔄 Đã cấp IP FlashProxy mới: "+lease.MaskedURI)
	if wasRunning {
		m.StopAccount(accountID)
		_ = m.StartAccountWithMode(accountID, wasHeadless)
	}
	m.emitState()
	return lease.MaskedURI, nil
}

// RotateAllFlashProxies xoay IP FlashProxy mới cho toàn bộ tài khoản đang dùng chế độ FlashProxy.
func (m *Manager) RotateAllFlashProxies() (int, error) {
	cfg := m.store.GetSettings()
	if strings.TrimSpace(cfg.FlashProxy.Key) == "" {
		return 0, errors.New("chưa nhập Key FlashProxy trong tab Proxy")
	}
	accs := m.store.GetAccounts()
	count := 0
	for _, a := range accs {
		mode := strings.ToLower(strings.TrimSpace(a.ProxyMode))
		if mode == "" {
			mode = cfg.DefaultProxyMode
		}
		if mode != "flash" && !cfg.FlashProxy.Enabled {
			continue
		}
		if _, err := m.RotateFlashProxyAccount(a.ID); err == nil {
			count++
		}
	}
	return count, nil
}

func (m *Manager) ClearFlashPool() {
	if m.flashPool != nil {
		m.flashPool.ClearAll()
	}
}

func stableHash(s string) int {
	h := 2166136261
	for i := 0; i < len(s); i++ {
		h ^= int(s[i])
		h *= 16777619
	}
	if h < 0 {
		h = -h
	}
	return h
}
