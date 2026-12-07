package proxy

import (
	"bufio"
	"context"
	"encoding/base64"
	"errors"
	"fmt"
	"io"
	"net"
	"strconv"
	"strings"
	"sync"
	"time"

	"auto-up-sm-pro/internal/model"
)

// ParseLine phân tích 1 dòng proxy tĩnh HTTP/SOCKS5 hỗ trợ nhiều định dạng phổ biến.
func ParseLine(raw string, defaultType string) (model.ProxyItem, error) {
	p, _, err := ParseLineDetailed(raw, defaultType)
	return p, err
}

func ParseLineDetailed(raw string, defaultType string) (model.ProxyItem, bool, error) {
	line := strings.TrimSpace(strings.Map(func(r rune) rune {
		if r == '\u200b' || r == '\ufeff' || r == '\r' || r == '"' || r == '\'' {
			return -1
		}
		return r
	}, raw))
	if line == "" || strings.HasPrefix(line, "#") {
		return model.ProxyItem{}, false, errors.New("dòng trống")
	}

	pType := strings.ToLower(strings.TrimSpace(defaultType))
	if pType != "socks5" {
		pType = "http"
	}
	explicitType := false
	work := strings.TrimRight(line, "/")
	low := strings.ToLower(work)
	switch {
	case strings.HasPrefix(low, "socks5h://"):
		pType, explicitType, work = "socks5", true, work[10:]
	case strings.HasPrefix(low, "socks5://"):
		pType, explicitType, work = "socks5", true, work[9:]
	case strings.HasPrefix(low, "socks://"):
		pType, explicitType, work = "socks5", true, work[8:]
	case strings.HasPrefix(low, "https://"):
		pType, explicitType, work = "http", true, work[8:]
	case strings.HasPrefix(low, "http://"):
		pType, explicitType, work = "http", true, work[7:]
	}

	var host, user, pass string
	var port int
	if strings.Contains(work, "@") {
		at := strings.LastIndex(work, "@")
		left, right := strings.TrimSpace(work[:at]), strings.TrimSpace(work[at+1:])
		if h, p, ok := splitHostPort(right); ok {
			host, port = h, p
			user, pass = splitCred(left)
		} else if h, p, ok := splitHostPort(left); ok {
			host, port = h, p
			user, pass = splitCred(right)
		} else {
			return model.ProxyItem{}, explicitType, fmt.Errorf("sai host:port trong %s", line)
		}
	} else {
		fields := strings.FieldsFunc(work, func(r rune) bool {
			return r == ':' || r == '|' || r == ',' || r == ';' || r == ' ' || r == '\t'
		})
		if len(fields) >= 3 && (strings.EqualFold(fields[0], "http") || strings.EqualFold(fields[0], "socks5")) {
			if strings.EqualFold(fields[0], "socks5") {
				pType = "socks5"
			} else {
				pType = "http"
			}
			explicitType = true
			fields = fields[1:]
		}
		if len(fields) < 2 {
			return model.ProxyItem{}, explicitType, fmt.Errorf("sai định dạng proxy: %s", line)
		}
		if p, ok := parseValidPort(fields[1]); ok && looksLikeHost(fields[0]) {
			host, port = fields[0], p
			if len(fields) >= 3 {
				user = fields[2]
			}
			if len(fields) >= 4 {
				pass = strings.Join(fields[3:], ":")
			}
		} else if len(fields) >= 4 {
			if p, ok := parseValidPort(fields[len(fields)-1]); ok && looksLikeHost(fields[len(fields)-2]) {
				host, port = fields[len(fields)-2], p
				user = fields[0]
				pass = strings.Join(fields[1:len(fields)-2], ":")
			} else {
				return model.ProxyItem{}, explicitType, fmt.Errorf("port/host không hợp lệ: %s", line)
			}
		} else {
			return model.ProxyItem{}, explicitType, fmt.Errorf("port không hợp lệ: %s", line)
		}
	}

	if host == "" || !looksLikeHost(host) {
		return model.ProxyItem{}, explicitType, errors.New("host/IP không hợp lệ")
	}
	return model.ProxyItem{
		Raw:      line,
		Type:     pType,
		Host:     host,
		Port:     port,
		Username: user,
		Password: pass,
		Status:   "unknown",
	}, explicitType, nil
}

func NormalizeRaw(p model.ProxyItem) string {
	if p.Host == "" || p.Port <= 0 {
		return ""
	}
	scheme := "http"
	if strings.EqualFold(p.Type, "socks5") {
		scheme = "socks5"
	}
	if p.Username != "" {
		return fmt.Sprintf("%s://%s:%s@%s:%d", scheme, p.Username, p.Password, p.Host, p.Port)
	}
	return fmt.Sprintf("%s://%s:%d", scheme, p.Host, p.Port)
}

func MaskProxy(raw string) string {
	raw = strings.TrimSpace(raw)
	if raw == "" {
		return "Mạng nhà"
	}
	p, err := ParseLine(raw, "http")
	if err != nil {
		return "Proxy ***"
	}
	return fmt.Sprintf("%s %s:%d", strings.ToUpper(p.Type), p.Host, p.Port)
}

func parseValidPort(s string) (int, bool) {
	p, err := strconv.Atoi(strings.TrimSpace(s))
	return p, err == nil && p >= 1 && p <= 65535
}

func splitHostPort(s string) (string, int, bool) {
	parts := strings.FieldsFunc(s, func(r rune) bool { return r == ':' || r == '|' || r == ' ' })
	if len(parts) != 2 {
		return "", 0, false
	}
	p, ok := parseValidPort(parts[1])
	return parts[0], p, ok && looksLikeHost(parts[0])
}

func splitCred(s string) (string, string) {
	if i := strings.IndexAny(s, ":|;"); i >= 0 {
		return strings.TrimSpace(s[:i]), strings.TrimSpace(s[i+1:])
	}
	return strings.TrimSpace(s), ""
}

func looksLikeHost(h string) bool {
	h = strings.TrimSpace(h)
	if h == "" || strings.ContainsAny(h, " \t/\\") {
		return false
	}
	if net.ParseIP(h) != nil {
		return true
	}
	return strings.Contains(h, ".") || strings.EqualFold(h, "localhost")
}

// CheckOne kiểm tra kết nối TCP qua HTTP CONNECT hoặc SOCKS5 tới máy chủ đích.
func CheckOne(ctx context.Context, p model.ProxyItem, targetHost string, targetPort int, timeout time.Duration) (bool, int64, error) {
	if timeout <= 0 {
		timeout = 5 * time.Second
	}
	if targetHost == "" {
		targetHost, targetPort = "dragon1.teamobi.com", 14445
	}
	start := time.Now()
	dialer := net.Dialer{Timeout: timeout}
	conn, err := dialer.DialContext(ctx, "tcp", net.JoinHostPort(p.Host, strconv.Itoa(p.Port)))
	if err != nil {
		return false, 0, err
	}
	defer conn.Close()
	_ = conn.SetDeadline(time.Now().Add(timeout))

	if strings.EqualFold(p.Type, "socks5") {
		if err := handshakeSocks5(conn, p.Username, p.Password, targetHost, targetPort); err != nil {
			return false, 0, err
		}
	} else {
		if err := handshakeHTTPConnect(conn, p.Username, p.Password, targetHost, targetPort); err != nil {
			return false, 0, err
		}
	}
	return true, time.Since(start).Milliseconds(), nil
}

func CheckBatch(ctx context.Context, items []model.ProxyItem, targetHost string, targetPort int, concurrency int) []model.ProxyItem {
	if concurrency <= 0 {
		concurrency = 10
	}
	out := make([]model.ProxyItem, len(items))
	copy(out, items)
	sem := make(chan struct{}, concurrency)
	var wg sync.WaitGroup
	for i := range out {
		wg.Add(1)
		sem <- struct{}{}
		go func(idx int) {
			defer wg.Done()
			defer func() { <-sem }()
			ok, ping, _ := CheckOne(ctx, out[idx], targetHost, targetPort, 5*time.Second)
			out[idx].LastCheckAt = model.NowUnixMs()
			if ok {
				out[idx].Status = "live"
				out[idx].PingMs = ping
			} else {
				out[idx].Status = "die"
				out[idx].PingMs = 0
			}
		}(i)
	}
	wg.Wait()
	return out
}

func handshakeHTTPConnect(conn net.Conn, user, pass, host string, port int) error {
	target := net.JoinHostPort(host, strconv.Itoa(port))
	var sb strings.Builder
	fmt.Fprintf(&sb, "CONNECT %s HTTP/1.1\r\nHost: %s\r\n", target, target)
	if user != "" {
		tok := base64.StdEncoding.EncodeToString([]byte(user + ":" + pass))
		fmt.Fprintf(&sb, "Proxy-Authorization: Basic %s\r\n", tok)
	}
	sb.WriteString("Proxy-Connection: Keep-Alive\r\n\r\n")
	if _, err := conn.Write([]byte(sb.String())); err != nil {
		return err
	}
	rd := bufio.NewReader(conn)
	statusLine, err := rd.ReadString('\n')
	if err != nil {
		return err
	}
	if !strings.Contains(statusLine, " 200") {
		return fmt.Errorf("HTTP CONNECT bị từ chối: %s", strings.TrimSpace(statusLine))
	}
	for {
		line, err := rd.ReadString('\n')
		if err != nil {
			return err
		}
		if line == "\r\n" || line == "\n" {
			break
		}
	}
	return nil
}

func handshakeSocks5(conn net.Conn, user, pass, host string, port int) error {
	methods := []byte{0x05, 0x01, 0x00}
	if user != "" {
		methods = []byte{0x05, 0x02, 0x00, 0x02}
	}
	if _, err := conn.Write(methods); err != nil {
		return err
	}
	resp := make([]byte, 2)
	if _, err := io.ReadFull(conn, resp); err != nil {
		return err
	}
	if resp[0] != 0x05 || resp[1] == 0xFF {
		return errors.New("SOCKS5 từ chối phương thức xác thực")
	}
	if resp[1] == 0x02 {
		if len(user) > 255 || len(pass) > 255 {
			return errors.New("SOCKS5 user/pass quá dài")
		}
		auth := make([]byte, 0, 3+len(user)+len(pass))
		auth = append(auth, 0x01, byte(len(user)))
		auth = append(auth, user...)
		auth = append(auth, byte(len(pass)))
		auth = append(auth, pass...)
		if _, err := conn.Write(auth); err != nil {
			return err
		}
		ar := make([]byte, 2)
		if _, err := io.ReadFull(conn, ar); err != nil || ar[1] != 0x00 {
			return errors.New("SOCKS5 sai tài khoản/mật khẩu")
		}
	}
	req := make([]byte, 0, 7+len(host))
	req = append(req, 0x05, 0x01, 0x00, 0x03, byte(len(host)))
	req = append(req, host...)
	req = append(req, byte(port>>8), byte(port&0xFF))
	if _, err := conn.Write(req); err != nil {
		return err
	}
	hdr := make([]byte, 4)
	if _, err := io.ReadFull(conn, hdr); err != nil {
		return err
	}
	if hdr[1] != 0x00 {
		return fmt.Errorf("SOCKS5 CONNECT thất bại (code %d)", hdr[1])
	}
	var skip int
	switch hdr[3] {
	case 0x01:
		skip = 6
	case 0x03:
		lb := make([]byte, 1)
		if _, err := io.ReadFull(conn, lb); err != nil {
			return err
		}
		skip = int(lb[0]) + 2
	case 0x04:
		skip = 18
	default:
		return errors.New("SOCKS5 atyp không hợp lệ")
	}
	if _, err := io.CopyN(io.Discard, conn, int64(skip)); err != nil {
		return err
	}
	return nil
}
