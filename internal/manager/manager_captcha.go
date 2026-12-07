package manager

import (
	"context"
	"fmt"
	"strings"
	"sync"
	"time"

	"auto-up-sm-pro/internal/captcha"
	"auto-up-sm-pro/internal/socket"
)

type pendingCaptcha struct {
	req     socket.CaptchaPayload
	savedAt time.Time
}

type captchaGateState struct {
	mu       sync.Mutex
	inFlight map[string]bool
	lastAt   map[string]time.Time
	lastWarn map[string]time.Time
	pending  map[string]pendingCaptcha
}

func newCaptchaGate() *captchaGateState {
	return &captchaGateState{
		inFlight: make(map[string]bool),
		lastAt:   make(map[string]time.Time),
		lastWarn: make(map[string]time.Time),
		pending:  make(map[string]pendingCaptcha),
	}
}

func (m *Manager) ClearPendingCaptcha(accountID string) {
	m.capGate.mu.Lock()
	delete(m.capGate.pending, accountID)
	delete(m.capGate.inFlight, accountID)
	m.capGate.mu.Unlock()
}

// RetryPendingCaptchas giải ngay mọi ảnh captcha còn treo sau khi người dùng vừa lưu/bật API Key.
func (m *Manager) RetryPendingCaptchas() {
	cfg := m.store.GetSettings()
	if !cfg.CaptchaAutoSolve {
		return
	}
	apiKey := strings.TrimSpace(cfg.CaptchaAPIKey)
	apiURL := captcha.EffectiveURL(cfg.CaptchaURL)
	if apiKey == "" && strings.EqualFold(apiURL, captcha.DefaultAPIURL) {
		return
	}

	now := time.Now()
	type item struct {
		accID string
		req   socket.CaptchaPayload
	}
	var list []item
	m.capGate.mu.Lock()
	for accID, pc := range m.capGate.pending {
		if now.Sub(pc.savedAt) > 4*time.Minute {
			delete(m.capGate.pending, accID)
			continue
		}
		if m.capGate.inFlight[accID] {
			continue
		}
		delete(m.capGate.lastAt, accID)
		list = append(list, item{accID: accID, req: pc.req})
	}
	m.capGate.mu.Unlock()

	for _, it := range list {
		if m.hub != nil && m.hub.IsConnected(it.accID) {
			m.handleCaptcha(it.accID, it.req)
		}
	}
}

func (m *Manager) SubmitManualCaptcha(accountID, answer string) error {
	ans := strings.TrimSpace(answer)
	if ans == "" {
		return fmt.Errorf("mã captcha không được rỗng")
	}
	m.ClearPendingCaptcha(accountID)
	return m.hub.SendTo(accountID, socket.ServerCmd{
		Cmd:  "captcha_answer",
		Data: map[string]interface{}{"answer": ans},
	})
}

func (m *Manager) handleCaptcha(accountID string, req socket.CaptchaPayload) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	uname := acc.Username
	cfg := m.store.GetSettings()

	if strings.TrimSpace(req.ImageB64) != "" {
		m.capGate.mu.Lock()
		m.capGate.pending[accountID] = pendingCaptcha{req: req, savedAt: time.Now()}
		m.capGate.mu.Unlock()
	}

	if !cfg.CaptchaAutoSolve {
		return
	}
	apiKey := strings.TrimSpace(cfg.CaptchaAPIKey)
	apiURL := captcha.EffectiveURL(cfg.CaptchaURL)
	if apiKey == "" && strings.EqualFold(apiURL, captcha.DefaultAPIURL) {
		m.capGate.mu.Lock()
		shouldWarn := time.Since(m.capGate.lastWarn[accountID]) >= 30*time.Second
		if shouldWarn {
			m.capGate.lastWarn[accountID] = time.Now()
		}
		m.capGate.mu.Unlock()
		if shouldWarn {
			m.addLog("WARN", uname, "Gặp Captcha nhưng chưa nhập API Key Captcha (dán key & Lưu sẽ tự giải ngay)")
		}
		_ = m.hub.SendTo(accountID, socket.ServerCmd{
			Cmd:  "captcha_answer",
			Data: map[string]interface{}{"request_id": req.RequestID, "error": "chưa nhập API Key Captcha"},
		})
		return
	}

	m.capGate.mu.Lock()
	if m.capGate.inFlight[accountID] || time.Since(m.capGate.lastAt[accountID]) < 2*time.Second {
		m.capGate.mu.Unlock()
		return
	}
	m.capGate.inFlight[accountID] = true
	m.capGate.lastAt[accountID] = time.Now()
	m.capGate.mu.Unlock()

	go func() {
		defer func() {
			m.capGate.mu.Lock()
			delete(m.capGate.inFlight, accountID)
			m.capGate.mu.Unlock()
		}()
		ctx, cancel := context.WithTimeout(m.ctx, 18*time.Second)
		defer cancel()
		ans, ms, err := captcha.SolveBase64(ctx, apiURL, apiKey, req.ImageB64)
		if err != nil {
			m.addLog("WARN", uname, fmt.Sprintf("Lỗi giải Captcha: %v", err))
			_ = m.hub.SendTo(accountID, socket.ServerCmd{
				Cmd:  "captcha_answer",
				Data: map[string]interface{}{"request_id": req.RequestID, "error": err.Error()},
			})
			return
		}
		m.capGate.mu.Lock()
		delete(m.capGate.pending, accountID)
		m.capGate.mu.Unlock()

		m.mu.Lock()
		rt := m.getOrCreateRuntimeLocked(accountID)
		appendAccHistoryLocked(rt, fmt.Sprintf("[CAPTCHA] Đã giải %s (%dms)", ans, ms))
		m.mu.Unlock()

		m.addLog("INFO", uname, fmt.Sprintf("✅ Đã giải Captcha (%dms)", ms))
		_ = m.hub.SendTo(accountID, socket.ServerCmd{
			Cmd:  "captcha_answer",
			Data: map[string]interface{}{"request_id": req.RequestID, "answer": ans},
		})
	}()
}
