package store

import (
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"strconv"
	"strings"
	"sync"

	"auto-up-sm-pro/internal/model"
)

type Store struct {
	mu       sync.RWMutex
	dataDir  string
	vaultKey []byte
	Accounts []model.Account
	Servers  []model.ServerConfig
	Proxies  []model.ProxyItem
	Settings model.Settings
}

func New(dataDir string) (*Store, error) {
	if err := os.MkdirAll(dataDir, 0o755); err != nil {
		return nil, err
	}
	_ = os.MkdirAll(filepath.Join(dataDir, "runtime"), 0o755)
	key, err := loadOrCreateVaultKey(dataDir)
	if err != nil {
		return nil, err
	}
	st := &Store{
		dataDir:  dataDir,
		vaultKey: key,
		Servers:  DefaultServers(),
		Settings: model.DefaultSettings(),
	}
	if err := st.LoadAll(); err != nil {
		return nil, err
	}
	return st, nil
}

func (s *Store) DataDir() string    { return s.dataDir }
func (s *Store) RuntimeDir() string { return filepath.Join(s.dataDir, "runtime") }

func (s *Store) LoadAll() error {
	s.mu.Lock()
	defer s.mu.Unlock()

	if err := readJSON(filepath.Join(s.dataDir, "servers.json"), &s.Servers); err != nil || len(s.Servers) == 0 {
		s.Servers = DefaultServers()
		_ = writeJSONAtomic(filepath.Join(s.dataDir, "servers.json"), s.Servers)
	} else if s.syncOfficialServersLocked() {
		_ = writeJSONAtomic(filepath.Join(s.dataDir, "servers.json"), s.Servers)
	}
	if err := readJSON(filepath.Join(s.dataDir, "proxies.json"), &s.Proxies); err != nil {
		s.Proxies = []model.ProxyItem{}
	}
	var rawSettings model.Settings
	if err := readJSON(filepath.Join(s.dataDir, "settings.json"), &rawSettings); err != nil {
		s.Settings = model.DefaultSettings()
		_ = s.saveSettingsLocked()
	} else {
		rawSettings.CaptchaAPIKey, _ = decryptSecret(s.vaultKey, rawSettings.CaptchaAPIKey)
		rawSettings.TelegramToken, _ = decryptSecret(s.vaultKey, rawSettings.TelegramToken)
		rawSettings.FlashProxy.Key, _ = decryptSecret(s.vaultKey, rawSettings.FlashProxy.Key)
		norm := NormalizeSettings(rawSettings)
		s.Settings = norm
		if !reflect.DeepEqual(norm, rawSettings) {
			_ = s.saveSettingsLocked()
		}
	}

	var accs []model.Account
	if err := readJSON(filepath.Join(s.dataDir, "accounts.json"), &accs); err != nil {
		s.Accounts = []model.Account{}
	} else {
		for i := range accs {
			accs[i].Password, _ = decryptSecret(s.vaultKey, accs[i].Password)
			accs[i] = NormalizeAccount(accs[i])
		}
		s.Accounts = accs
	}
	return nil
}

func (s *Store) GetSettings() model.Settings {
	s.mu.RLock()
	defer s.mu.RUnlock()
	cp := s.Settings
	cp.AttackSkillIDs = append([]int(nil), s.Settings.AttackSkillIDs...)
	cp.CharmItemIDs = append([]int(nil), s.Settings.CharmItemIDs...)
	cp.PickItemIDs = append([]int(nil), s.Settings.PickItemIDs...)
	cp.DropItemIDs = append([]int(nil), s.Settings.DropItemIDs...)
	cp.UseItemIDs = append([]int(nil), s.Settings.UseItemIDs...)
	return cp
}

func (s *Store) SaveSettings(cfg model.Settings) (model.Settings, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.Settings = NormalizeSettings(cfg)
	if err := s.saveSettingsLocked(); err != nil {
		return model.Settings{}, err
	}
	return s.Settings, nil
}

func (s *Store) saveSettingsLocked() error {
	disk := s.Settings
	disk.CaptchaAPIKey = encryptSecret(s.vaultKey, disk.CaptchaAPIKey)
	disk.TelegramToken = encryptSecret(s.vaultKey, disk.TelegramToken)
	disk.FlashProxy.Key = encryptSecret(s.vaultKey, disk.FlashProxy.Key)
	return writeJSONAtomic(filepath.Join(s.dataDir, "settings.json"), disk)
}

func (s *Store) GetServers() []model.ServerConfig {
	s.mu.RLock()
	defer s.mu.RUnlock()
	return append([]model.ServerConfig(nil), s.Servers...)
}

// syncOfficialServersLocked tự bổ sung đủ 21 server TeaMobi v250 và vá cổng cũ (sv13/sv14) mà vẫn giữ server tùy chỉnh.
func (s *Store) syncOfficialServersLocked() bool {
	defs := DefaultServers()
	defByID := make(map[string]model.ServerConfig, len(defs))
	for _, d := range defs {
		defByID[strings.ToLower(d.ID)] = d
	}
	dirty := false
	seen := make(map[string]bool, len(s.Servers)+len(defs))
	for i := range s.Servers {
		key := strings.ToLower(strings.TrimSpace(s.Servers[i].ID))
		seen[key] = true
		if d, ok := defByID[key]; ok {
			if strings.TrimSpace(s.Servers[i].Host) == "" {
				s.Servers[i].Host = d.Host
				s.Servers[i].Port = d.Port
				dirty = true
			} else if strings.EqualFold(s.Servers[i].Host, d.Host) && s.Servers[i].Port == 14445 && d.Port != 14445 {
				// Vá cổng mặc định cũ 14445 của sv13 (14446) và sv14 (18001) từ bản v2.5.0
				s.Servers[i].Port = d.Port
				dirty = true
			}
		}
	}
	for _, d := range defs {
		key := strings.ToLower(d.ID)
		if !seen[key] {
			s.Servers = append(s.Servers, d)
			seen[key] = true
			dirty = true
		}
	}
	return dirty
}

func (s *Store) GetServerByID(id string) (model.ServerConfig, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	nid := NormalizeServerID(id)
	for _, sv := range s.Servers {
		if strings.EqualFold(sv.ID, nid) || strings.EqualFold(sv.ID, id) {
			return sv, true
		}
	}
	if len(s.Servers) > 0 {
		return s.Servers[0], false
	}
	return model.ServerConfig{ID: "sv1", Name: "Vũ trụ 1", Host: "dragon1.teamobi.com", Port: 14445}, false
}

func (s *Store) SaveServers(list []model.ServerConfig) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if len(list) == 0 {
		list = DefaultServers()
	}
	s.Servers = append([]model.ServerConfig(nil), list...)
	return writeJSONAtomic(filepath.Join(s.dataDir, "servers.json"), s.Servers)
}

func (s *Store) GetProxies() []model.ProxyItem {
	s.mu.RLock()
	defer s.mu.RUnlock()
	return append([]model.ProxyItem(nil), s.Proxies...)
}

func (s *Store) SaveProxies(list []model.ProxyItem) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.Proxies = append([]model.ProxyItem(nil), list...)
	return writeJSONAtomic(filepath.Join(s.dataDir, "proxies.json"), s.Proxies)
}

func (s *Store) GetAccounts() []model.Account {
	s.mu.RLock()
	defer s.mu.RUnlock()
	return append([]model.Account(nil), s.Accounts...)
}

func (s *Store) GetAccountByID(id string) (model.Account, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	for _, a := range s.Accounts {
		if a.ID == id {
			return a, true
		}
	}
	return model.Account{}, false
}

func (s *Store) SaveAccounts(list []model.Account) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	norm := make([]model.Account, len(list))
	disk := make([]model.Account, len(list))
	for i, a := range list {
		a = NormalizeAccount(a)
		norm[i] = a
		d := a
		d.Password = encryptSecret(s.vaultKey, d.Password)
		disk[i] = d
	}
	s.Accounts = norm
	return writeJSONAtomic(filepath.Join(s.dataDir, "accounts.json"), disk)
}

func (s *Store) UpsertAccount(acc model.Account) (model.Account, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if strings.TrimSpace(acc.ID) == "" {
		acc.ID = newShortID("acc")
	}
	acc = NormalizeAccount(acc)
	found := false
	for i := range s.Accounts {
		if s.Accounts[i].ID == acc.ID {
			if acc.Password == "" {
				acc.Password = s.Accounts[i].Password
			}
			s.Accounts[i] = acc
			found = true
			break
		}
	}
	if !found {
		s.Accounts = append(s.Accounts, acc)
	}
	return acc, s.saveAccountsLocked()
}

func (s *Store) DeleteAccounts(ids []string) (int, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	rm := make(map[string]bool, len(ids))
	for _, id := range ids {
		rm[id] = true
	}
	kept := make([]model.Account, 0, len(s.Accounts))
	deleted := 0
	for _, a := range s.Accounts {
		if rm[a.ID] {
			deleted++
			continue
		}
		kept = append(kept, a)
	}
	s.Accounts = kept
	return deleted, s.saveAccountsLocked()
}

func (s *Store) ImportAccountsText(raw string, defaultServer string, defaultMapID int) (int, int, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	lines := strings.Split(strings.ReplaceAll(raw, "\r\n", "\n"), "\n")
	added, updated := 0, 0
	for _, line := range lines {
		line = strings.TrimSpace(line)
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		sep := "|"
		if !strings.Contains(line, "|") {
			if strings.Contains(line, "\t") {
				sep = "\t"
			} else if strings.Contains(line, ":") {
				sep = ":"
			} else if strings.Contains(line, " ") {
				sep = " "
			}
		}
		parts := strings.Split(line, sep)
		if len(parts) < 2 {
			continue
		}
		user := strings.TrimSpace(parts[0])
		pass := strings.TrimSpace(parts[1])
		if user == "" || pass == "" {
			continue
		}
		sv := defaultServer
		if len(parts) >= 3 && strings.TrimSpace(parts[2]) != "" {
			sv = NormalizeServerID(parts[2])
		}
		proxyStr := ""
		if len(parts) >= 4 {
			proxyStr = strings.TrimSpace(parts[3])
		}
		lineMapID := defaultMapID
		hasLineMap := false
		if len(parts) >= 5 && strings.TrimSpace(parts[4]) != "" {
			if mid, err := strconv.Atoi(strings.TrimSpace(parts[4])); err == nil && mid >= -1 && mid <= 250 {
				lineMapID = mid
				hasLineMap = true
			}
		}
		sv = NormalizeServerID(sv)
		idx := -1
		for i := range s.Accounts {
			if strings.EqualFold(s.Accounts[i].Username, user) && strings.EqualFold(s.Accounts[i].Server, sv) {
				idx = i
				break
			}
		}
		if idx >= 0 {
			s.Accounts[idx].Password = pass
			if proxyStr != "" {
				s.Accounts[idx].Proxy = proxyStr
			}
			if hasLineMap {
				s.Accounts[idx].FarmMapID = lineMapID
			}
			updated++
		} else {
			acc := NormalizeAccount(model.Account{
				ID:           newShortID("acc"),
				Username:     user,
				Password:     pass,
				Server:       sv,
				Proxy:        proxyStr,
				Enabled:      true,
				FarmMapID:    lineMapID,
				FarmZoneID:   -1,
				GobackMapID:  -1,
				GobackZoneID: -1,
			})
			s.Accounts = append(s.Accounts, acc)
			added++
		}
	}
	return added, updated, s.saveAccountsLocked()
}

func (s *Store) saveAccountsLocked() error {
	disk := make([]model.Account, len(s.Accounts))
	for i, a := range s.Accounts {
		d := a
		d.Password = encryptSecret(s.vaultKey, d.Password)
		disk[i] = d
	}
	return writeJSONAtomic(filepath.Join(s.dataDir, "accounts.json"), disk)
}

func newShortID(prefix string) string {
	b := make([]byte, 5)
	_, _ = rand.Read(b)
	return fmt.Sprintf("%s_%s", prefix, hex.EncodeToString(b))
}

func readJSON(path string, dst interface{}) error {
	b, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	return json.Unmarshal(b, dst)
}

func writeJSONAtomic(path string, v interface{}) error {
	b, err := json.MarshalIndent(v, "", "  ")
	if err != nil {
		return err
	}
	tmp := path + ".tmp"
	if err := os.WriteFile(tmp, b, 0o600); err != nil {
		return err
	}
	return os.Rename(tmp, path)
}
