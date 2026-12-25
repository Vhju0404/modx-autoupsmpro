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

const captchaFeedbackTTL = 45 * time.Second

type pendingCaptcha struct {
	req     socket.CaptchaPayload
	savedAt time.Time
}

type solvedCaptchaRecord struct {
	sampleID string
	answer   string
	imageB64 string
	apiURL   string
	apiKey   string
	solvedAt time.Time
}

type captchaGateState struct {
	mu         sync.Mutex
	inFlight   map[string]bool
	lastAt     map[string]time.Time
	lastWarn   map[string]time.Time
	pending    map[string]pendingCaptcha
	lastSolved map[string]solvedCaptchaRecord
}

func newCaptchaGate() *captchaGateState {
	return &captchaGateState{
		inFlight:   make(map[string]bool),
		lastAt:     make(map[string]time.Time),
		lastWarn:   make(map[string]time.Time),
		pending:    make(map[string]pendingCaptcha),
		lastSolved: make(map[string]solvedCaptchaRecord),
	}
}

func (m *Manager) ClearPendingCaptcha(accountID string) {
	m.capGate.mu.Lock()
	delete(m.capGate.pending, accountID)
	delete(m.capGate.inFlight, accountID)
	delete(m.capGate.lastSolved, accountID)
	m.capGate.mu.Unlock()
}

// ReportCaptchaOutcome tiêu thụ kết quả giải gần nhất (chỉ 1 lần) và gửi phản hồi đúng/sai nền tới /api/feedback.
func (m *Manager) ReportCaptchaOutcome(accountID string, ok bool) {
	m.capGate.mu.Lock()
	rec, exists := m.capGate.lastSolved[accountID]
	if exists {
		delete(m.capGate.lastSolved, accountID)
	}
	m.capGate.mu.Unlock()
	if !exists || rec.sampleID == "" || time.Since(rec.solvedAt) > captchaFeedbackTTL {
		return
	}
	m.dispatchCaptchaFeedback(rec, ok)
}

func (m *Manager) dispatchCaptchaFeedback(rec solvedCaptchaRecord, ok bool) {
	go func() {
		ctx, cancel := context.WithTimeout(m.ctx, 7*time.Second)
		defer cancel()
		_ = captcha.SendFeedback(ctx, rec.apiURL, rec.apiKey, captcha.FeedbackPayload{
			SampleID:  rec.sampleID,
			OK:        ok,
			Predicted: rec.answer,
			ImageB64:  rec.imageB64,
		})
	}()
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
	if m.hub == nil {
		return nil
	}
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
		newSha := captcha.SHA256Base64Bytes(req.ImageB64)
		var replacedWrong *solvedCaptchaRecord
		m.capGate.mu.Lock()
		m.capGate.pending[accountID] = pendingCaptcha{req: req, savedAt: time.Now()}
		if prev, hasPrev := m.capGate.lastSolved[accountID]; hasPrev {
			if newSha != "" && !strings.EqualFold(newSha, prev.sampleID) && time.Since(prev.solvedAt) <= captchaFeedbackTTL {
				cp := prev
				replacedWrong = &cp
				delete(m.capGate.lastSolved, accountID)
				delete(m.capGate.lastAt, accountID)
			}
		}
		m.capGate.mu.Unlock()
		if replacedWrong != nil {
			m.dispatchCaptchaFeedback(*replacedWrong, false)
		}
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
		if m.hub != nil {
			_ = m.hub.SendTo(accountID, socket.ServerCmd{
				Cmd:  "captcha_answer",
				Data: map[string]interface{}{"request_id": req.RequestID, "error": "chưa nhập API Key Captcha"},
			})
		}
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
		res, err := captcha.SolveBase64WithMeta(ctx, apiURL, apiKey, req.ImageB64)
		if err != nil {
			m.addLog("WARN", uname, fmt.Sprintf("Lỗi giải Captcha: %v", err))
			if m.hub != nil {
				_ = m.hub.SendTo(accountID, socket.ServerCmd{
					Cmd:  "captcha_answer",
					Data: map[string]interface{}{"request_id": req.RequestID, "error": err.Error()},
				})
			}
			return
		}
		ans, ms := res.Answer, res.LatencyMs
		m.capGate.mu.Lock()
		delete(m.capGate.pending, accountID)
		if res.SampleID != "" {
			m.capGate.lastSolved[accountID] = solvedCaptchaRecord{
				sampleID: res.SampleID,
				answer:   ans,
				imageB64: req.ImageB64,
				apiURL:   apiURL,
				apiKey:   apiKey,
				solvedAt: time.Now(),
			}
		}
		m.capGate.mu.Unlock()

		m.mu.Lock()
		rt := m.getOrCreateRuntimeLocked(accountID)
		appendAccHistoryLocked(rt, fmt.Sprintf("[CAPTCHA] Đã giải %s (%dms)", ans, ms))
		m.mu.Unlock()

		m.addLog("INFO", uname, fmt.Sprintf("✅ Đã giải Captcha (%dms)", ms))
		if m.hub != nil {
			_ = m.hub.SendTo(accountID, socket.ServerCmd{
				Cmd:  "captcha_answer",
				Data: map[string]interface{}{"request_id": req.RequestID, "answer": ans},
			})
		}
	}()
}
