package proxy

import (
	"net/url"
	"strings"
	"testing"

	"auto-up-sm-pro/internal/model"
)

func TestFlashProxyParseAutoAndStripOldFlags(t *testing.T) {
	cases := []struct {
		in      string
		user    string
		pass    string
		pkg     string
		country string
	}{
		{"u123:p456", "u123", "p456", "", ""},
		{"lite.flashproxy.io:9696:u123-country-vn-session-99999-time-10:p456", "u123", "p456", "lite", "VN"},
		{"http://u123-country-us-session-abc123-time-long:p456@adam.flashproxy.io:8080", "u123", "p456", "adam", "US"},
		{"u123:p456:lite.flashproxy.io:10000", "u123", "p456", "premium", ""},
	}
	for _, tc := range cases {
		got, err := ParseFlashAuto(tc.in)
		if err != nil {
			t.Fatalf("ParseFlashAuto(%q) err=%v", tc.in, err)
		}
		if got.User != tc.user || got.Pass != tc.pass || got.DetectedPackage != tc.pkg || got.DetectedCountry != tc.country {
			t.Fatalf("ParseFlashAuto(%q) = %+v, want user=%s pass=%s pkg=%s cc=%s", tc.in, got, tc.user, tc.pass, tc.pkg, tc.country)
		}
	}
}

func TestFlashProxyBuildLeasePackagesAndRotation(t *testing.T) {
	cfg := model.FlashProxyConfig{
		Enabled:     true,
		Key:         "myuser-country-sg-session-old123-time-5:mypass",
		Package:     "lite",
		Country:     "VN",
		HoldMinutes: 25,
	}
	l1, err := BuildFlashLease(cfg)
	if err != nil {
		t.Fatal(err)
	}
	l2, err := BuildFlashLease(cfg)
	if err != nil {
		t.Fatal(err)
	}
	if l1.SessionID == l2.SessionID {
		t.Fatalf("expected fresh random session per lease, got duplicate %s", l1.SessionID)
	}
	if l1.Host != "lite.flashproxy.io" || l1.Port != 9696 {
		t.Fatalf("unexpected lite endpoint %s:%d", l1.Host, l1.Port)
	}
	u, err := url.Parse(l1.ProxyURI)
	if err != nil {
		t.Fatal(err)
	}
	uname := u.User.Username()
	if !strings.HasPrefix(uname, "myuser-country-VN-session-") || !strings.HasSuffix(uname, "-time-25") {
		t.Fatalf("unexpected flash sticky username: %s", uname)
	}
	if strings.Contains(uname, "old123") {
		t.Fatalf("stale session flag leaked into username: %s", uname)
	}

	cfg.Package = "adam"
	la, err := BuildFlashLease(cfg)
	if err != nil {
		t.Fatal(err)
	}
	if la.Host != "adam.flashproxy.io" || la.Port != 8080 || !strings.Contains(la.ProxyURI, "-time-long") {
		t.Fatalf("unexpected adam lease: %+v", la)
	}

	cfg.Package = "premium"
	lp, err := BuildFlashLease(cfg)
	if err != nil {
		t.Fatal(err)
	}
	if lp.Host != "lite.flashproxy.io" || lp.Port != 10000 {
		t.Fatalf("unexpected premium lease: %+v", lp)
	}
}

func TestFlashPoolPerAccountStickyAndForceRotate(t *testing.T) {
	pool := NewFlashPool()
	cfg := model.FlashProxyConfig{Enabled: true, Key: "accuser:accpass", Package: "lite", Country: "VN", HoldMinutes: 30}
	a1, err := pool.GetOrAcquire("a1", cfg, false)
	if err != nil {
		t.Fatal(err)
	}
	a1Same, err := pool.GetOrAcquire("a1", cfg, false)
	if err != nil {
		t.Fatal(err)
	}
	if a1.SessionID != a1Same.SessionID {
		t.Fatalf("expected sticky session reuse without forceRotate")
	}
	a1New, err := pool.GetOrAcquire("a1", cfg, true)
	if err != nil {
		t.Fatal(err)
	}
	if a1.SessionID == a1New.SessionID {
		t.Fatalf("expected forceRotate to produce new session immediately")
	}
	a2, err := pool.GetOrAcquire("a2", cfg, false)
	if err != nil {
		t.Fatal(err)
	}
	if a2.SessionID == a1New.SessionID {
		t.Fatalf("expected independent session for account a2")
	}
}

func TestParseStaticProxyFormats(t *testing.T) {
	p1, err := ParseLine("1.2.3.4:8080:u:p", "http")
	if err != nil || p1.Host != "1.2.3.4" || p1.Port != 8080 || p1.Username != "u" || p1.Password != "p" {
		t.Fatalf("bad parse 1: %+v %v", p1, err)
	}
	p2, err := ParseLine("socks5://u2:p2@5.6.7.8:1080", "http")
	if err != nil || p2.Type != "socks5" || p2.Host != "5.6.7.8" || p2.Port != 1080 || p2.Username != "u2" {
		t.Fatalf("bad parse 2: %+v %v", p2, err)
	}
}
