package socket

import (
	"bufio"
	"encoding/json"
	"fmt"
	"net"
	"strings"
	"sync"
	"time"

	"auto-up-sm-pro/internal/model"
)

type ClientEnvelope struct {
	Type      string          `json:"type"`
	AccountID string          `json:"account_id"`
	Username  string          `json:"username,omitempty"`
	PID       int             `json:"pid,omitempty"`
	Sig       string          `json:"sig,omitempty"`
	Payload   json.RawMessage `json:"payload,omitempty"`
}

type ServerCmd struct {
	Cmd  string      `json:"cmd"`
	Data interface{} `json:"data,omitempty"`
}

type TelemetryPayload struct {
	CharID        int               `json:"char_id"`
	CharName      string            `json:"char_name"`
	Gender        int               `json:"gender"`
	MapID         int               `json:"map_id"`
	MapName       string            `json:"map_name"`
	ZoneID        int               `json:"zone_id"`
	CX            int               `json:"cx"`
	CY            int               `json:"cy"`
	HP            int64             `json:"hp"`
	HPFull        int64             `json:"hp_full"`
	MP            int64             `json:"mp"`
	MPFull        int64             `json:"mp_full"`
	Stamina       int               `json:"stamina"`
	MaxStamina    int               `json:"max_stamina"`
	Power         int64             `json:"power"`
	Potential     int64             `json:"potential"`
	Gold          int64             `json:"gold"`
	GoldBars      int               `json:"gold_bars"`
	Gems          int               `json:"gems"`
	Luong         int               `json:"luong"`
	LuongKhoa     int               `json:"luong_khoa"`
	BagFree       int               `json:"bag_free"`
	BagMax        int               `json:"bag_max"`
	TdltActive    bool              `json:"tdlt_active"`
	FSMState      string            `json:"fsm_state"`
	StatusText    string            `json:"status_text"`
	Paused        bool              `json:"paused"`
	BlackScreen   bool              `json:"black_screen"`
	EcoMode       string            `json:"eco_mode"`
	ActiveProxy   string            `json:"active_proxy"`
	Stats         model.TrainStats  `json:"stats"`
	LearnedSkills []model.SkillInfo `json:"learned_skills,omitempty"`
}

type EventPayload struct {
	Kind    string `json:"kind"`
	Message string `json:"message"`
}

type CaptchaPayload struct {
	RequestID string `json:"request_id"`
	ImageB64  string `json:"image_b64"`
	Hint      string `json:"hint"`
}

type Handlers struct {
	VerifySig    func(accountID, sig string) bool
	OnHello      func(accountID, username string, pid int, sig string)
	OnTelemetry  func(accountID string, t TelemetryPayload)
	OnEvent      func(accountID string, e EventPayload)
	OnCaptcha    func(accountID string, c CaptchaPayload)
	OnDisconnect func(accountID string)
}

type clientConn struct {
	accountID string
	conn      net.Conn
	writeMu   sync.Mutex
}

type Hub struct {
	mu       sync.RWMutex
	port     int
	ln       net.Listener
	clients  map[string]*clientConn
	handlers Handlers
	closed   bool
}

func NewHub(port int, h Handlers) *Hub {
	if port <= 0 {
		port = model.DefaultSocketPort
	}
	return &Hub{
		port:     port,
		clients:  make(map[string]*clientConn),
		handlers: h,
	}
}

func (h *Hub) Port() int { return h.port }

func (h *Hub) Start() error {
	ln, err := net.Listen("tcp", fmt.Sprintf("127.0.0.1:%d", h.port))
	if err != nil {
		return err
	}
	h.mu.Lock()
	h.ln = ln
	h.closed = false
	h.mu.Unlock()
	go h.acceptLoop(ln)
	return nil
}

func (h *Hub) Stop() {
	h.mu.Lock()
	h.closed = true
	ln := h.ln
	h.ln = nil
	conns := make([]*clientConn, 0, len(h.clients))
	for _, c := range h.clients {
		conns = append(conns, c)
	}
	h.clients = make(map[string]*clientConn)
	h.mu.Unlock()
	if ln != nil {
		_ = ln.Close()
	}
	for _, c := range conns {
		_ = c.conn.Close()
	}
}

func (h *Hub) IsConnected(accountID string) bool {
	h.mu.RLock()
	_, ok := h.clients[accountID]
	h.mu.RUnlock()
	return ok
}

func (h *Hub) SendTo(accountID string, cmd ServerCmd) error {
	h.mu.RLock()
	cc, ok := h.clients[accountID]
	h.mu.RUnlock()
	if !ok || cc == nil {
		return fmt.Errorf("client %s chưa kết nối", accountID)
	}
	b, err := json.Marshal(cmd)
	if err != nil {
		return err
	}
	b = append(b, '\n')
	cc.writeMu.Lock()
	defer cc.writeMu.Unlock()
	_ = cc.conn.SetWriteDeadline(time.Now().Add(3 * time.Second))
	_, err = cc.conn.Write(b)
	return err
}

func (h *Hub) Broadcast(cmd ServerCmd) {
	h.mu.RLock()
	ids := make([]string, 0, len(h.clients))
	for id := range h.clients {
		ids = append(ids, id)
	}
	h.mu.RUnlock()
	for _, id := range ids {
		_ = h.SendTo(id, cmd)
	}
}

func (h *Hub) acceptLoop(ln net.Listener) {
	for {
		conn, err := ln.Accept()
		if err != nil {
			h.mu.RLock()
			closed := h.closed
			h.mu.RUnlock()
			if closed {
				return
			}
			continue
		}
		go h.serveConn(conn)
	}
}

func (h *Hub) serveConn(conn net.Conn) {
	defer conn.Close()
	if tc, ok := conn.(*net.TCPConn); ok {
		_ = tc.SetNoDelay(true)
	}
	sc := bufio.NewScanner(conn)
	sc.Buffer(make([]byte, 0, 32*1024), 2*1024*1024)
	var accID string
	var cc *clientConn

	for sc.Scan() {
		line := strings.TrimSpace(sc.Text())
		if line == "" {
			continue
		}
		var env ClientEnvelope
		if err := json.Unmarshal([]byte(line), &env); err != nil {
			continue
		}
		switch env.Type {
		case "hello":
			id := strings.TrimSpace(env.AccountID)
			if id == "" {
				return
			}
			if h.handlers.VerifySig != nil && !h.handlers.VerifySig(id, env.Sig) {
				return
			}
			accID = id
			cc = &clientConn{accountID: id, conn: conn}
			h.mu.Lock()
			if prev, exists := h.clients[id]; exists && prev != cc {
				_ = prev.conn.Close()
			}
			h.clients[id] = cc
			h.mu.Unlock()
			if h.handlers.OnHello != nil {
				h.handlers.OnHello(id, env.Username, env.PID, env.Sig)
			}
		case "telemetry":
			if accID == "" {
				continue
			}
			var t TelemetryPayload
			if json.Unmarshal(env.Payload, &t) == nil && h.handlers.OnTelemetry != nil {
				h.handlers.OnTelemetry(accID, t)
			}
		case "event":
			if accID == "" {
				continue
			}
			var e EventPayload
			if json.Unmarshal(env.Payload, &e) == nil && h.handlers.OnEvent != nil {
				h.handlers.OnEvent(accID, e)
			}
		case "captcha":
			if accID == "" {
				continue
			}
			var c CaptchaPayload
			if json.Unmarshal(env.Payload, &c) == nil && h.handlers.OnCaptcha != nil {
				h.handlers.OnCaptcha(accID, c)
			}
		}
	}

	if accID != "" {
		removed := false
		h.mu.Lock()
		if cur, ok := h.clients[accID]; ok && cur == cc {
			delete(h.clients, accID)
			removed = true
		}
		h.mu.Unlock()
		if removed && h.handlers.OnDisconnect != nil {
			h.handlers.OnDisconnect(accID)
		}
	}
}
