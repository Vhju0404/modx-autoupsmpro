package proxy

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math/big"
	"net/http"
	"net/url"
	"regexp"
	"strconv"
	"strings"
	"sync"
	"time"

	"auto-up-sm-pro/internal/model"
)

var (
	reFlashCountry = regexp.MustCompile(`(?i)-country-([A-Za-z]+)`)
	reFlashFlags   = regexp.MustCompile(`(?i)-(country|session|time)-[A-Za-z0-9]+`)
)

// FlashCredentials thông tin đã tách sạch từ key FlashProxy (không còn cờ sticky cũ tránh lỗi 407).
type FlashCredentials struct {
	User            string
	Pass            string
	DetectedPackage string // "lite" | "premium" | "adam" | ""
	DetectedCountry string // "VN" | ... | ""
}

// FlashLease phiên IP dân cư xoay cấp riêng cho 1 tài khoản (0 cooldown).
type FlashLease struct {
	ProxyURI   string
	MaskedURI  string
	Host       string
	Port       int
	Package    string
	Country    string
	SessionID  string
	CreatedAt  time.Time
	ExpiresAt  time.Time
}

// ParseFlashAuto tách user, pass, gói (lite/premium/adam) và mã quốc gia từ mọi định dạng key FlashProxy:
//   - "username:password"
//   - "host:port:username:password"
//   - "username:password:host:port"
//   - "http://username:password@host:port"
//   - "username:password@host:port"
// Đồng thời tự gọt sạch các cờ -country- / -session- / -time- cũ để tránh trùng cờ gây HTTP 407.
func ParseFlashAuto(rawKey string) (FlashCredentials, error) {
	key := strings.TrimSpace(rawKey)
	if key == "" {
		return FlashCredentials{}, errors.New("key FlashProxy không được để trống")
	}

	var user, pass, pkg, country string

	if strings.Contains(key, "@") {
		authPart := ""
		hostPart := ""
		if strings.Contains(key, "://") {
			u, err := url.Parse(key)
			if err != nil {
				return FlashCredentials{}, fmt.Errorf("URL FlashProxy không hợp lệ: %w", err)
			}
			if u.User != nil {
				user = u.User.Username()
				pass, _ = u.User.Password()
			}
			hostPart = u.Host
		} else {
			at := strings.LastIndex(key, "@")
			authPart = key[:at]
			hostPart = key[at+1:]
			if sep := strings.Index(authPart, ":"); sep > 0 {
				user, _ = url.QueryUnescape(authPart[:sep])
				pass, _ = url.QueryUnescape(authPart[sep+1:])
			}
		}
		pkg = detectFlashPackageFromHostPort(hostPart, 0)
	} else {
		parts := strings.Split(key, ":")
		for i := range parts {
			parts[i] = strings.TrimSpace(parts[i])
		}
		switch len(parts) {
		case 2:
			user, pass = parts[0], parts[1]
		case 4:
			if p1, err := strconv.Atoi(parts[1]); err == nil && p1 >= 1 && p1 <= 65535 {
				pkg = detectFlashPackageFromHostPort(parts[0], p1)
				user, pass = parts[2], parts[3]
			} else if p3, err := strconv.Atoi(parts[3]); err == nil && p3 >= 1 && p3 <= 65535 {
				user, pass = parts[0], parts[1]
				pkg = detectFlashPackageFromHostPort(parts[2], p3)
			} else {
				user, pass = parts[2], parts[3]
			}
		default:
			return FlashCredentials{}, errors.New("định dạng key FlashProxy phải là user:pass hoặc host:port:user:pass")
		}
	}

	user = strings.TrimSpace(user)
	pass = strings.TrimSpace(pass)
	if user == "" || pass == "" {
		return FlashCredentials{}, errors.New("key FlashProxy thiếu username hoặc password (vd: user:pass)")
	}

	if m := reFlashCountry.FindStringSubmatch(user); len(m) > 1 {
		country = strings.ToUpper(m[1])
	}
	user = strings.TrimSpace(reFlashFlags.ReplaceAllString(user, ""))
	if user == "" {
		return FlashCredentials{}, errors.New("username FlashProxy rỗng sau khi làm sạch cờ sticky")
	}

	return FlashCredentials{
		User:            user,
		Pass:            pass,
		DetectedPackage: pkg,
		DetectedCountry: country,
	}, nil
}

func detectFlashPackageFromHostPort(host string, port int) string {
	low := strings.ToLower(strings.TrimSpace(host))
	if port == 8080 || strings.Contains(low, ":8080") || strings.Contains(low, "adam") {
		return "adam"
	}
	if port == 10000 || strings.Contains(low, ":10000") || strings.Contains(low, "premium") {
		return "premium"
	}
	if port == 9696 || strings.Contains(low, ":9696") || strings.Contains(low, "lite") {
		return "lite"
	}
	return ""
}

func randomDigits(n int) string {
	var sb strings.Builder
	sb.Grow(n)
	ten := big.NewInt(10)
	for i := 0; i < n; i++ {
		v, err := rand.Int(rand.Reader, ten)
		if err != nil {
			sb.WriteByte(byte('0' + (time.Now().UnixNano()+int64(i))%10))
		} else {
			sb.WriteByte(byte('0' + v.Int64()))
		}
	}
	return sb.String()
}

func randomHex(n int) string {
	buf := make([]byte, (n+1)/2)
	_, _ = rand.Read(buf)
	return hex.EncodeToString(buf)[:n]
}

// BuildFlashLease tạo tuyến IP dân cư xoay mới tức thì (0 cooldown) theo chuẩn FlashProxy (flashproxy.io).
func BuildFlashLease(cfg model.FlashProxyConfig) (FlashLease, error) {
	creds, err := ParseFlashAuto(cfg.Key)
	if err != nil {
		return FlashLease{}, err
	}

	pkg := strings.ToLower(strings.TrimSpace(cfg.Package))
	if creds.DetectedPackage != "" && (pkg == "" || pkg == "auto") {
		pkg = creds.DetectedPackage
	}
	if pkg != "adam" && pkg != "premium" && pkg != "lite" {
		if creds.DetectedPackage != "" {
			pkg = creds.DetectedPackage
		} else {
			pkg = "lite"
		}
	}

	country := strings.ToUpper(strings.TrimSpace(cfg.Country))
	if country == "" {
		country = creds.DetectedCountry
	}
	if country == "" {
		country = "VN"
	}
	ccFlag := ""
	if country != "ANY" && country != "ALL" {
		ccFlag = "-country-" + country
	}

	hold := cfg.HoldMinutes
	if hold <= 0 {
		hold = 30
	}
	if hold > 180 {
		hold = 180
	}

	var host string
	var port int
	var sessID string
	var sticky string

	switch pkg {
	case "adam":
		host = "adam.flashproxy.io"
		port = 8080
		sessID = randomHex(12)
		sticky = "-session-" + sessID + "-time-long"
	case "premium":
		host = "lite.flashproxy.io"
		port = 10000
		sessID = randomDigits(12)
		sticky = fmt.Sprintf("-session-%s-time-%d", sessID, hold)
	default:
		pkg = "lite"
		host = "lite.flashproxy.io"
		port = 9696
		sessID = randomDigits(12)
		sticky = fmt.Sprintf("-session-%s-time-%d", sessID, hold)
	}

	fullUser := creds.User + ccFlag + sticky
	proxyURI := fmt.Sprintf("http://%s:%s@%s:%d",
		url.QueryEscape(fullUser), url.QueryEscape(creds.Pass), host, port)
	masked := fmt.Sprintf("Flash[%s/%s] %s:%d (#%s)", strings.ToUpper(pkg), country, host, port, sessID[:6])

	now := time.Now()
	return FlashLease{
		ProxyURI:  proxyURI,
		MaskedURI: masked,
		Host:      host,
		Port:      port,
		Package:   pkg,
		Country:   country,
		SessionID: sessID,
		CreatedAt: now,
		ExpiresAt: now.Add(time.Duration(hold) * time.Minute),
	}, nil
}

// FlashPool quản lý lease IP xoay FlashProxy độc lập cho từng tài khoản.
type FlashPool struct {
	mu     sync.Mutex
	leases map[string]FlashLease
}

func NewFlashPool() *FlashPool {
	return &FlashPool{leases: make(map[string]FlashLease)}
}

// GetOrAcquire lấy lease còn hạn của accountID, hoặc cấp ngay 1 IP mới nếu chưa có / sắp hết hạn / forceRotate.
func (p *FlashPool) GetOrAcquire(accountID string, cfg model.FlashProxyConfig, forceRotate bool) (FlashLease, error) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if !forceRotate {
		if cur, ok := p.leases[accountID]; ok && time.Now().Add(30*time.Second).Before(cur.ExpiresAt) {
			return cur, nil
		}
	}
	lease, err := BuildFlashLease(cfg)
	if err != nil {
		return FlashLease{}, err
	}
	p.leases[accountID] = lease
	return lease, nil
}

func (p *FlashPool) Get(accountID string) (FlashLease, bool) {
	p.mu.Lock()
	defer p.mu.Unlock()
	l, ok := p.leases[accountID]
	return l, ok
}

func (p *FlashPool) Clear(accountID string) {
	p.mu.Lock()
	delete(p.leases, accountID)
	p.mu.Unlock()
}

func (p *FlashPool) ClearAll() {
	p.mu.Lock()
	p.leases = make(map[string]FlashLease)
	p.mu.Unlock()
}

// CheckFlashLive tạo 1 phiên FlashProxy mới và truy vấn IP công khai thực tế + độ trễ ms.
func CheckFlashLive(ctx context.Context, cfg model.FlashProxyConfig) model.FlashProxyCheckResult {
	start := time.Now()
	lease, err := BuildFlashLease(cfg)
	if err != nil {
		return model.FlashProxyCheckResult{OK: false, Error: err.Error()}
	}
	proxyURL, err := url.Parse(lease.ProxyURI)
	if err != nil {
		return model.FlashProxyCheckResult{OK: false, Error: err.Error()}
	}
	client := &http.Client{
		Transport: &http.Transport{
			Proxy:                 http.ProxyURL(proxyURL),
			DisableKeepAlives:     true,
			TLSHandshakeTimeout:   8 * time.Second,
			ResponseHeaderTimeout: 10 * time.Second,
		},
		Timeout: 12 * time.Second,
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, "https://api.ipify.org?format=json", nil)
	if err != nil {
		return model.FlashProxyCheckResult{OK: false, Error: err.Error()}
	}
	resp, err := client.Do(req)
	if err != nil {
		return model.FlashProxyCheckResult{
			OK:        false,
			Package:   lease.Package,
			SessionID: lease.SessionID,
			ProxyMask: lease.MaskedURI,
			LatencyMs: time.Since(start).Milliseconds(),
			Error:     "kết nối FlashProxy thất bại: " + err.Error(),
		}
	}
	defer resp.Body.Close()
	body, _ := io.ReadAll(io.LimitReader(resp.Body, 4096))
	if resp.StatusCode != http.StatusOK {
		return model.FlashProxyCheckResult{
			OK:        false,
			Package:   lease.Package,
			SessionID: lease.SessionID,
			ProxyMask: lease.MaskedURI,
			LatencyMs: time.Since(start).Milliseconds(),
			Error:     fmt.Sprintf("HTTP %d từ FlashProxy (kiểm tra user:pass hoặc gói %s)", resp.StatusCode, lease.Package),
		}
	}
	var parsed struct {
		IP string `json:"ip"`
	}
	_ = json.Unmarshal(body, &parsed)
	ip := strings.TrimSpace(parsed.IP)
	if ip == "" {
		ip = strings.TrimSpace(string(body))
	}
	return model.FlashProxyCheckResult{
		OK:        ip != "",
		IP:        ip,
		Country:   lease.Country,
		Package:   lease.Package,
		SessionID: lease.SessionID,
		ProxyMask: lease.MaskedURI,
		LatencyMs: time.Since(start).Milliseconds(),
	}
}
