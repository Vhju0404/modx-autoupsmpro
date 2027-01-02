package main

import (
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"time"
)

const (
	AppVersion             = "v2.6.4"
	updaterPortalBootstrap = "https://antibug.online/api/bootstrap"
	updaterGithubReleases  = "https://api.github.com/repos/Vhju0404/modx-autoupsmpro/releases?per_page=15"
	updaterBrowserUA       = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
)

type UpdateCheckInfo struct {
	OK             bool   `json:"ok"`
	CurrentVersion string `json:"current_version"`
	LatestTag      string `json:"latest_tag"`
	HasUpdate      bool   `json:"has_update"`
	HasUpdaterExe  bool   `json:"has_updater_exe"`
	DownloadURL    string `json:"download_url"`
	SizeMB         string `json:"size_mb"`
	Notes          string `json:"notes"`
	Error          string `json:"error,omitempty"`
}

type semverKey struct {
	maj, min, pat int
	stable        int // 1 = stable, 0 = pre-release/beta
}

func parseSemverKey(raw string) (semverKey, bool) {
	s := strings.TrimSpace(raw)
	s = strings.TrimLeft(s, "vV")
	if s == "" {
		return semverKey{}, false
	}
	stable := 1
	if strings.Contains(s, "-") {
		stable = 0
	}
	core := strings.FieldsFunc(s, func(r rune) bool { return r == '-' || r == '+' || r == ' ' })[0]
	parts := strings.Split(core, ".")
	if len(parts) == 0 {
		return semverKey{}, false
	}
	maj, err := strconv.Atoi(parts[0])
	if err != nil {
		return semverKey{}, false
	}
	min, pat := 0, 0
	if len(parts) > 1 {
		min, _ = strconv.Atoi(parts[1])
	}
	if len(parts) > 2 {
		pat, _ = strconv.Atoi(parts[2])
	}
	return semverKey{maj: maj, min: min, pat: pat, stable: stable}, true
}

func isSemverNewer(a, b semverKey) bool {
	if a.maj != b.maj {
		return a.maj > b.maj
	}
	if a.min != b.min {
		return a.min > b.min
	}
	if a.pat != b.pat {
		return a.pat > b.pat
	}
	return a.stable > b.stable
}

func isPureRustMinVer(v semverKey) bool {
	return v.maj > 2 || (v.maj == 2 && v.min >= 6)
}

func resolveAbsHTTPS(raw string) string {
	t := strings.TrimSpace(raw)
	if strings.HasPrefix(t, "https://") {
		return t
	}
	if strings.HasPrefix(t, "/") {
		return "https://antibug.online" + t
	}
	return ""
}

func parsePortalBootstrapUpdate(raw []byte) (tag, dlURL, sizeMB, notes string, ok bool) {
	var root struct {
		Tools []struct {
			ID            string `json:"id"`
			LatestVersion string `json:"latestVersion"`
			LatestAsset   *struct {
				DownloadURL string  `json:"downloadUrl"`
				SizeMB      float64 `json:"sizeMB"`
			} `json:"latestAsset"`
			BetaRelease *struct {
				Tag          string  `json:"tag"`
				DownloadURL  string  `json:"downloadUrl"`
				DownloadPath string  `json:"downloadPath"`
				SizeMB       float64 `json:"sizeMB"`
				Note         string  `json:"note"`
				Locked       bool    `json:"locked"`
			} `json:"betaRelease"`
			Releases []struct {
				Tag   string `json:"tag"`
				Asset *struct {
					DownloadURL string  `json:"downloadUrl"`
					SizeMB      float64 `json:"sizeMB"`
				} `json:"asset"`
			} `json:"releases"`
		} `json:"tools"`
	}
	if err := json.Unmarshal(raw, &root); err != nil {
		return "", "", "", "", false
	}
	var bestVer semverKey
	var hasBest bool
	consider := func(t, u string, sz float64, nt string) {
		v, valid := parseSemverKey(t)
		if !valid || !isPureRustMinVer(v) || u == "" {
			return
		}
		if !hasBest || isSemverNewer(v, bestVer) {
			hasBest = true
			bestVer = v
			tag = strings.TrimSpace(t)
			dlURL = u
			if sz > 0 {
				sizeMB = fmt.Sprintf("%.2f MB", sz)
			}
			notes = strings.TrimSpace(nt)
		}
	}
	for _, t := range root.Tools {
		if t.ID != "auto-up-sm-pro" {
			continue
		}
		if t.LatestVersion != "" {
			u := ""
			sz := 0.0
			if t.LatestAsset != nil {
				u = resolveAbsHTTPS(t.LatestAsset.DownloadURL)
				sz = t.LatestAsset.SizeMB
			}
			if u == "" {
				u = "https://antibug.online/dl/auto-up-sm-pro"
			}
			consider(t.LatestVersion, u, sz, "")
		}
		if t.BetaRelease != nil && !t.BetaRelease.Locked && t.BetaRelease.Tag != "" {
			u := resolveAbsHTTPS(t.BetaRelease.DownloadURL)
			if u == "" {
				u = resolveAbsHTTPS(t.BetaRelease.DownloadPath)
			}
			consider(t.BetaRelease.Tag, u, t.BetaRelease.SizeMB, t.BetaRelease.Note)
		}
		for _, r := range t.Releases {
			if r.Asset != nil {
				consider(r.Tag, resolveAbsHTTPS(r.Asset.DownloadURL), r.Asset.SizeMB, "")
			}
		}
	}
	return tag, dlURL, sizeMB, notes, hasBest
}

func parseGithubReleasesUpdate(raw []byte) (tag, dlURL, sizeMB, notes string, ok bool) {
	var rels []struct {
		TagName string `json:"tag_name"`
		Draft   bool   `json:"draft"`
		Name    string `json:"name"`
		Assets  []struct {
			Name               string `json:"name"`
			Size               int64  `json:"size"`
			BrowserDownloadURL string `json:"browser_download_url"`
		} `json:"assets"`
	}
	if err := json.Unmarshal(raw, &rels); err != nil {
		return "", "", "", "", false
	}
	var bestVer semverKey
	var hasBest bool
	for _, r := range rels {
		if r.Draft {
			continue
		}
		v, valid := parseSemverKey(r.TagName)
		if !valid || !isPureRustMinVer(v) {
			continue
		}
		var chosenURL string
		var chosenSize int64
		for _, a := range r.Assets {
			low := strings.ToLower(a.Name)
			if !strings.HasSuffix(low, ".zip") || !strings.HasPrefix(a.BrowserDownloadURL, "https://") {
				continue
			}
			if strings.Contains(low, "purerust") || strings.Contains(low, "win2012") || strings.Contains(low, "autoupsmpro") {
				chosenURL = a.BrowserDownloadURL
				chosenSize = a.Size
				break
			}
			if chosenURL == "" {
				chosenURL = a.BrowserDownloadURL
				chosenSize = a.Size
			}
		}
		if chosenURL != "" && (!hasBest || isSemverNewer(v, bestVer)) {
			hasBest = true
			bestVer = v
			tag = strings.TrimSpace(r.TagName)
			dlURL = chosenURL
			if chosenSize > 0 {
				sizeMB = fmt.Sprintf("%.2f MB", float64(chosenSize)/(1024*1024))
			}
			notes = strings.TrimSpace(r.Name)
		}
	}
	return tag, dlURL, sizeMB, notes, hasBest
}

var (
	updCacheMu   sync.Mutex
	updCacheInfo *UpdateCheckInfo
	updCacheAt   time.Time
)

func httpGetBytes(url string) ([]byte, error) {
	cli := &http.Client{Timeout: 8 * time.Second}
	req, err := http.NewRequest(http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("User-Agent", updaterBrowserUA)
	req.Header.Set("Accept", "application/json")
	resp, err := cli.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("HTTP %d", resp.StatusCode)
	}
	return io.ReadAll(io.LimitReader(resp.Body, 2*1024*1024))
}

func (a *App) updaterExePath() string {
	dir := a.baseDir
	if dir == "" {
		if exe, err := os.Executable(); err == nil {
			dir = filepath.Dir(exe)
		}
	}
	return filepath.Join(dir, "update.exe")
}

func (a *App) CheckForUpdate(force bool) UpdateCheckInfo {
	hasExe := false
	if st, err := os.Stat(a.updaterExePath()); err == nil && !st.IsDir() {
		hasExe = true
	}
	updCacheMu.Lock()
	if !force && updCacheInfo != nil && time.Since(updCacheAt) < 10*time.Minute {
		cp := *updCacheInfo
		cp.HasUpdaterExe = hasExe
		updCacheMu.Unlock()
		return cp
	}
	updCacheMu.Unlock()

	info := UpdateCheckInfo{
		OK:             true,
		CurrentVersion: AppVersion,
		LatestTag:      AppVersion,
		HasUpdaterExe:  hasExe,
	}
	var tag, dlURL, sizeMB, notes string
	var found bool
	if body, err := httpGetBytes(updaterPortalBootstrap); err == nil {
		tag, dlURL, sizeMB, notes, found = parsePortalBootstrapUpdate(body)
	}
	if !found {
		body, err := httpGetBytes(updaterGithubReleases)
		if err != nil {
			info.OK = false
			info.Error = fmt.Sprintf("không kết nối được máy chủ cập nhật: %v", err)
			return info
		}
		tag, dlURL, sizeMB, notes, found = parseGithubReleasesUpdate(body)
	}
	if !found {
		info.OK = false
		info.Error = "chưa tìm thấy bản phát hành Pure Rust hợp lệ"
		return info
	}
	curV, okCur := parseSemverKey(AppVersion)
	newV, okNew := parseSemverKey(tag)
	info.LatestTag = tag
	info.DownloadURL = dlURL
	info.SizeMB = sizeMB
	info.Notes = notes
	if okCur && okNew && isSemverNewer(newV, curV) {
		info.HasUpdate = true
	}

	updCacheMu.Lock()
	cp := info
	updCacheInfo = &cp
	updCacheAt = time.Now()
	updCacheMu.Unlock()
	return info
}

func (a *App) handleUpdateCheck(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodGet {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ GET")
		return
	}
	force := r.URL.Query().Get("force") == "1" || r.URL.Query().Get("force") == "true"
	writeJSON(w, http.StatusOK, a.CheckForUpdate(force))
}

func (a *App) handleUpdateApply(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		writeJSONError(w, http.StatusMethodNotAllowed, "chỉ hỗ trợ POST")
		return
	}
	var req struct {
		DownloadURL string `json:"download_url"`
		Version     string `json:"version"`
	}
	_ = decodeJSON(r, &req)
	dlURL := strings.TrimSpace(req.DownloadURL)
	if dlURL != "" && !strings.HasPrefix(dlURL, "https://") {
		writeJSONError(w, http.StatusBadRequest, "URL cập nhật bắt buộc dùng https://")
		return
	}
	updExe := a.updaterExePath()
	if st, err := os.Stat(updExe); err != nil || st.IsDir() {
		writeJSONError(w, http.StatusBadRequest, "không tìm thấy update.exe cạnh ModX_HTeam_AutoUpSMPro.exe")
		return
	}
	baseDir := filepath.Dir(updExe)
	a.Manager.StopAll("đóng tab để cập nhật bản mới")

	args := []string{
		"--pid", strconv.Itoa(os.Getpid()),
		"--dir", baseDir,
		"--relaunch", "ModX_HTeam_AutoUpSMPro.exe",
	}
	if dlURL != "" {
		args = append(args, "--url", dlURL)
	}
	if ver := strings.TrimSpace(req.Version); ver != "" {
		args = append(args, "--version", ver)
	}
	cmd := exec.Command(updExe, args...)
	cmd.Dir = baseDir
	if err := cmd.Start(); err != nil {
		writeJSONError(w, http.StatusInternalServerError, fmt.Sprintf("không khởi chạy được update.exe: %v", err))
		return
	}
	writeJSON(w, http.StatusOK, map[string]interface{}{
		"ok":      true,
		"message": "Đã khởi chạy update.exe — đang tắt QLTK để cập nhật an toàn (giữ nguyên 100% data/)",
	})
	go func() {
		time.Sleep(350 * time.Millisecond)
		if a.requestExit != nil {
			a.requestExit()
		} else {
			a.Shutdown()
			os.Exit(0)
		}
	}()
}
