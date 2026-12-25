package store

import (
	"fmt"
	"strings"

	"auto-up-sm-pro/internal/model"
)

// DefaultServers danh sách đủ 21 máy chủ NRO chính thức (TeaMobi v250 theo NRlink2).
func DefaultServers() []model.ServerConfig {
	return []model.ServerConfig{
		{ID: "sv1", Name: "Vũ trụ 1", Host: "dragon1.teamobi.com", Port: 14445},
		{ID: "sv2", Name: "Vũ trụ 2", Host: "dragon2.teamobi.com", Port: 14445},
		{ID: "sv3", Name: "Vũ trụ 3", Host: "dragon3.teamobi.com", Port: 14445},
		{ID: "sv4", Name: "Vũ trụ 4", Host: "dragon4.teamobi.com", Port: 14445},
		{ID: "sv5", Name: "Vũ trụ 5", Host: "dragon5.teamobi.com", Port: 14445},
		{ID: "sv6", Name: "Vũ trụ 6", Host: "dragon6.teamobi.com", Port: 14445},
		{ID: "sv7", Name: "Vũ trụ 7", Host: "dragon7.teamobi.com", Port: 14445},
		{ID: "sv8", Name: "Vũ trụ 8", Host: "dragon10.teamobi.com", Port: 14446},
		{ID: "sv9", Name: "Vũ trụ 9", Host: "dragon10.teamobi.com", Port: 14447},
		{ID: "sv10", Name: "Vũ trụ 10", Host: "dragon10.teamobi.com", Port: 14445},
		{ID: "sv11", Name: "Vũ trụ 11", Host: "dragon11.teamobi.com", Port: 14445},
		{ID: "sv12", Name: "Vũ trụ 12", Host: "dragon12.teamobi.com", Port: 14445},
		{ID: "sv13", Name: "Vũ trụ 13", Host: "dragon13.teamobi.com", Port: 14446},
		{ID: "sv14", Name: "Vũ trụ 14", Host: "dragon14.teamobi.com", Port: 18001},
		{ID: "sv15", Name: "Vũ trụ 15", Host: "dragon15.teamobi.com", Port: 14445},
		{ID: "super1", Name: "Super 1", Host: "dragon11.teamobi.com", Port: 14446},
		{ID: "super2", Name: "Super 2", Host: "dragonsuper.teamobi.com", Port: 17001},
		{ID: "super3", Name: "Super 3", Host: "dragonsuper3.teamobi.com", Port: 17001},
		{ID: "vip2", Name: "VIP 2", Host: "dragon11.teamobi.com", Port: 18001},
		{ID: "u1", Name: "Universe 1", Host: "dragon.indonaga.com", Port: 14445},
		{ID: "naga", Name: "Naga", Host: "dragon.indonaga.com", Port: 14446},
	}
}

func NormalizeServerID(raw string) string {
	s := strings.ToLower(strings.TrimSpace(raw))
	s = strings.ReplaceAll(s, " ", "")
	s = strings.ReplaceAll(s, "-", "")
	s = strings.ReplaceAll(s, "_", "")
	s = strings.ReplaceAll(s, "vutru", "sv")
	s = strings.ReplaceAll(s, "vũtrụ", "sv")
	s = strings.ReplaceAll(s, "server", "sv")
	switch s {
	case "":
		return "sv1"
	case "super1", "sp1", "s1":
		return "super1"
	case "super2", "sp2", "s2":
		return "super2"
	case "super3", "sp3", "s3":
		return "super3"
	case "vip2":
		return "vip2"
	case "u1", "uni1", "universe1":
		return "u1"
	case "naga", "indonaga":
		return "naga"
	}
	if strings.HasPrefix(s, "sv") {
		return s
	}
	allDigits := true
	for _, r := range s {
		if r < '0' || r > '9' {
			allDigits = false
			break
		}
	}
	if allDigits {
		return "sv" + s
	}
	return s
}

func NormalizeSettings(cfg model.Settings) model.Settings {
	def := model.DefaultSettings()
	if cfg.SocketPort <= 1024 || cfg.SocketPort > 65535 {
		cfg.SocketPort = def.SocketPort
	}
	if cfg.WebPort <= 1024 || cfg.WebPort > 65535 {
		cfg.WebPort = def.WebPort
	}
	exeLow := strings.ToLower(strings.TrimSpace(cfg.GameExePath))
	if exeLow == "" || strings.HasSuffix(exeLow, "nroclient250.exe") || !strings.HasSuffix(exeLow, "nro-client.exe") {
		cfg.GameExePath = def.GameExePath
	}
	if cfg.WindowWidth <= 0 {
		cfg.WindowWidth = def.WindowWidth
	} else if cfg.WindowWidth < 120 {
		cfg.WindowWidth = 120
	} else if cfg.WindowWidth > 1600 {
		cfg.WindowWidth = 1600
	}
	if cfg.WindowHeight <= 0 {
		cfg.WindowHeight = def.WindowHeight
	} else if cfg.WindowHeight < 90 {
		cfg.WindowHeight = 90
	} else if cfg.WindowHeight > 1000 {
		cfg.WindowHeight = 1000
	}
	if cfg.MaxTabs <= 0 || cfg.MaxTabs > 200 {
		cfg.MaxTabs = def.MaxTabs
	}
	if cfg.FarmMapID < 0 || cfg.FarmMapID > 250 {
		cfg.FarmMapID = def.FarmMapID
	}
	if cfg.FarmZoneID < -1 || cfg.FarmZoneID > 99 {
		cfg.FarmZoneID = -1
	}
	if cfg.MaxPlayersZone <= 0 || cfg.MaxPlayersZone > 30 {
		cfg.MaxPlayersZone = def.MaxPlayersZone
	}
	if cfg.MinMobHP < 0 {
		cfg.MinMobHP = 0
	}
	if cfg.MaxMobHP < 0 {
		cfg.MaxMobHP = 0
	}
	switch strings.ToLower(strings.TrimSpace(cfg.MobKindFilter)) {
	case "all", "ground", "fly":
		cfg.MobKindFilter = strings.ToLower(strings.TrimSpace(cfg.MobKindFilter))
	default:
		cfg.MobKindFilter = def.MobKindFilter
	}
	cfg.TargetMobName = strings.TrimSpace(cfg.TargetMobName)
	if cfg.KsSkipHpPct < 0 || cfg.KsSkipHpPct > 99 {
		cfg.KsSkipHpPct = 0
	}
	switch cfg.KilisAmuletMinutes {
	case 0, 10, 60, 530:
	default:
		cfg.KilisAmuletMinutes = 0
	}

	switch strings.ToLower(strings.TrimSpace(cfg.TrainMode)) {
	case "tdlt", "chay":
		cfg.TrainMode = strings.ToLower(strings.TrimSpace(cfg.TrainMode))
	default:
		cfg.TrainMode = def.TrainMode
	}
	switch strings.ToLower(strings.TrimSpace(cfg.AttackPaceMode)) {
	case "auto", "safe_pc", "turbo":
		cfg.AttackPaceMode = strings.ToLower(strings.TrimSpace(cfg.AttackPaceMode))
	default:
		cfg.AttackPaceMode = def.AttackPaceMode
	}
	switch strings.ToLower(strings.TrimSpace(cfg.AttackSkillMode)) {
	case "punch_only", "melee_only", "all", "slots":
		cfg.AttackSkillMode = strings.ToLower(strings.TrimSpace(cfg.AttackSkillMode))
	default:
		cfg.AttackSkillMode = def.AttackSkillMode
	}
	cfg.AttackSkillSlots = strings.TrimSpace(cfg.AttackSkillSlots)
	if cfg.AttackSkillSlots == "" {
		cfg.AttackSkillSlots = def.AttackSkillSlots
	}
	cfg.AttackSkillIDs = normalizeIntList(cfg.AttackSkillIDs, 0, 30)
	if cfg.GameSpeed < 1.0 {
		cfg.GameSpeed = def.GameSpeed
	} else if cfg.GameSpeed > 2.0 {
		cfg.GameSpeed = 2.0
	}
	if cfg.CharSpeed < 4 || cfg.CharSpeed > 15 {
		cfg.CharSpeed = def.CharSpeed
	}

	if cfg.GobackMapID < -1 || cfg.GobackMapID > 250 {
		cfg.GobackMapID = -1
	}
	if cfg.GobackZoneID < -1 || cfg.GobackZoneID > 99 {
		cfg.GobackZoneID = -1
	}
	if cfg.GobackMPAbs < 0 {
		cfg.GobackMPAbs = 0
	}
	if cfg.GobackMPPct < 0 || cfg.GobackMPPct > 95 {
		cfg.GobackMPPct = def.GobackMPPct
	}

	if cfg.TdltItemId <= 0 {
		cfg.TdltItemId = model.ItemIDTDLT
	}
	switch strings.ToLower(strings.TrimSpace(cfg.CharmDuration)) {
	case "1h", "8h", "1m":
		cfg.CharmDuration = strings.ToLower(strings.TrimSpace(cfg.CharmDuration))
	default:
		cfg.CharmDuration = def.CharmDuration
	}
	cfg.CharmItemIDs = normalizeCharmIDs(cfg.CharmItemIDs)
	if cfg.EatBeanHpPct < 0 || cfg.EatBeanHpPct > 95 {
		cfg.EatBeanHpPct = def.EatBeanHpPct
	}
	if cfg.EatBeanMpPct < 0 || cfg.EatBeanMpPct > 95 {
		cfg.EatBeanMpPct = def.EatBeanMpPct
	}
	if cfg.EatGrapeStaminaPct <= 0 || cfg.EatGrapeStaminaPct > 95 {
		cfg.EatGrapeStaminaPct = def.EatGrapeStaminaPct
	}
	switch strings.ToLower(strings.TrimSpace(cfg.GrapePreference)) {
	case "auto", "green", "purple":
		cfg.GrapePreference = strings.ToLower(strings.TrimSpace(cfg.GrapePreference))
	default:
		cfg.GrapePreference = def.GrapePreference
	}
	switch strings.ToLower(strings.TrimSpace(cfg.PotentialMode)) {
	case "balanced", "sd_first", "hp_ki_first", "custom":
		cfg.PotentialMode = strings.ToLower(strings.TrimSpace(cfg.PotentialMode))
	default:
		cfg.PotentialMode = def.PotentialMode
	}
	if cfg.MinKeepStars < 1 || cfg.MinKeepStars > 8 {
		cfg.MinKeepStars = def.MinKeepStars
	}
	cfg.PickItemIDs = normalizeIntList(cfg.PickItemIDs, 1, 9999)
	cfg.DropItemIDs = normalizeDropItemIDs(cfg.DropItemIDs)
	cfg.UseItemIDs = normalizeUseItemIDs(cfg.UseItemIDs)
	if cfg.UseItemIntervalSec < 5 || cfg.UseItemIntervalSec > 7200 {
		cfg.UseItemIntervalSec = def.UseItemIntervalSec
	}
	if cfg.GoldBarThreshold < 500_000_000 {
		cfg.GoldBarThreshold = def.GoldBarThreshold
	}
	if cfg.MaxOnlineMinutes < 0 || cfg.MaxOnlineMinutes > 1440 {
		cfg.MaxOnlineMinutes = 0
	}
	cfg.DailyResetTime = normalizeHHMM(cfg.DailyResetTime, def.DailyResetTime)

	switch strings.ToLower(strings.TrimSpace(cfg.DefaultProxyMode)) {
	case "direct", "static", "flash":
		cfg.DefaultProxyMode = strings.ToLower(strings.TrimSpace(cfg.DefaultProxyMode))
	default:
		cfg.DefaultProxyMode = def.DefaultProxyMode
	}
	cfg.FlashProxy.Key = strings.TrimSpace(cfg.FlashProxy.Key)
	switch strings.ToLower(strings.TrimSpace(cfg.FlashProxy.Package)) {
	case "lite", "premium", "adam":
		cfg.FlashProxy.Package = strings.ToLower(strings.TrimSpace(cfg.FlashProxy.Package))
	default:
		cfg.FlashProxy.Package = "lite"
	}
	cfg.FlashProxy.Country = strings.ToUpper(strings.TrimSpace(cfg.FlashProxy.Country))
	if cfg.FlashProxy.Country == "" {
		cfg.FlashProxy.Country = "VN"
	}
	if cfg.FlashProxy.HoldMinutes <= 0 {
		cfg.FlashProxy.HoldMinutes = 30
	} else if cfg.FlashProxy.HoldMinutes > 180 {
		cfg.FlashProxy.HoldMinutes = 180
	}

	switch strings.ToLower(strings.TrimSpace(cfg.AntiAfkMode)) {
	case "nudge", "off":
		cfg.AntiAfkMode = strings.ToLower(strings.TrimSpace(cfg.AntiAfkMode))
	default:
		cfg.AntiAfkMode = def.AntiAfkMode
	}
	switch strings.ToLower(strings.TrimSpace(cfg.EcoMode)) {
	case "maponly", "lite", "full", "blackout":
		cfg.EcoMode = strings.ToLower(strings.TrimSpace(cfg.EcoMode))
	default:
		cfg.EcoMode = def.EcoMode
	}
	if cfg.BlackScreen {
		cfg.EcoMode = "blackout"
	}
	if cfg.FpsLimit < 8 || cfg.FpsLimit > 60 {
		cfg.FpsLimit = def.FpsLimit
	}
	if cfg.StaggerMs < 200 || cfg.StaggerMs > 30000 {
		cfg.StaggerMs = def.StaggerMs
	}
	if cfg.CheckLagSec < 15 || cfg.CheckLagSec > 300 {
		cfg.CheckLagSec = def.CheckLagSec
	}
	cfg.WindowTitlePrefix = strings.TrimSpace(cfg.WindowTitlePrefix)
	if cfg.WindowTitlePrefix == "" {
		cfg.WindowTitlePrefix = def.WindowTitlePrefix
	}
	cfg.CaptchaAPIKey = strings.TrimSpace(cfg.CaptchaAPIKey)
	cfg.CaptchaURL = strings.TrimSpace(cfg.CaptchaURL)
	if cfg.CaptchaURL == "" {
		cfg.CaptchaURL = def.CaptchaURL
	}
	cfg.TelegramToken = strings.TrimSpace(cfg.TelegramToken)
	cfg.TelegramChatID = strings.TrimSpace(cfg.TelegramChatID)
	return cfg
}

func NormalizeAccount(a model.Account) model.Account {
	a.ID = strings.TrimSpace(a.ID)
	a.Username = strings.TrimSpace(a.Username)
	a.Server = NormalizeServerID(a.Server)
	a.Note = strings.TrimSpace(a.Note)
	a.Proxy = strings.TrimSpace(a.Proxy)
	a.ProxyMode = strings.ToLower(strings.TrimSpace(a.ProxyMode))
	if a.ProxyMode != "" && a.ProxyMode != "direct" && a.ProxyMode != "static" && a.ProxyMode != "flash" {
		a.ProxyMode = ""
	}
	if !strings.EqualFold(a.ProxyType, "socks5") {
		a.ProxyType = "http"
	} else {
		a.ProxyType = "socks5"
	}
	a.RunMode = strings.ToLower(strings.TrimSpace(a.RunMode))
	if a.RunMode != "visible" && a.RunMode != "headless" {
		a.RunMode = ""
	}
	if a.FarmMapID < -1 || a.FarmMapID > 250 {
		a.FarmMapID = -1
	}
	if a.FarmZoneID < -1 || a.FarmZoneID > 99 {
		a.FarmZoneID = -1
	}
	if a.GobackMapID < -1 || a.GobackMapID > 250 {
		a.GobackMapID = -1
	}
	if a.GobackZoneID < -1 || a.GobackZoneID > 99 {
		a.GobackZoneID = -1
	}
	if a.ID == "" {
		a.ID = fmt.Sprintf("acc_%s_%s", a.Server, strings.ToLower(a.Username))
	}
	return a
}

func normalizeCharmIDs(in []int) []int {
	if len(in) == 0 {
		return []int{}
	}
	allowed := map[int]bool{
		213: true, 214: true, 215: true, 216: true, 217: true,
		218: true, 219: true, 522: true, 671: true, 672: true,
	}
	seen := make(map[int]bool, len(in))
	out := make([]int, 0, len(in))
	for _, id := range in {
		if allowed[id] && !seen[id] {
			seen[id] = true
			out = append(out, id)
		}
	}
	return out
}

func normalizeIntList(in []int, minV, maxV int) []int {
	if len(in) == 0 {
		return []int{}
	}
	seen := make(map[int]bool, len(in))
	out := make([]int, 0, len(in))
	for _, v := range in {
		if v >= minV && v <= maxV && !seen[v] {
			seen[v] = true
			out = append(out, v)
		}
	}
	return out
}

func normalizeDropItemIDs(in []int) []int {
	protected := map[int]bool{
		model.ItemIDPorata1: true,
		model.ItemIDPorata2: true,
		model.ItemIDPorata3: true,
		model.ItemIDGoldBar: true,
		model.ItemIDTDLT:    true,
		model.ItemIDTDLT2:   true,
		model.ItemIDTDLT3:   true,
		model.ItemIDNhoTim:  true,
		model.ItemIDNhoXanh: true,
		193:                 true, // Capsule kỳ bí
		194:                 true, // Capsule đặc biệt
	}
	raw := normalizeIntList(in, 1, 9999)
	out := make([]int, 0, len(raw))
	for _, id := range raw {
		if !protected[id] {
			out = append(out, id)
		}
	}
	return out
}

func normalizeUseItemIDs(in []int) []int {
	raw := normalizeIntList(in, 1, 9999)
	out := make([]int, 0, len(raw))
	for _, id := range raw {
		if id == model.ItemIDPorata1 || id == model.ItemIDPorata2 || id == model.ItemIDPorata3 {
			continue
		}
		out = append(out, id)
	}
	return out
}

func normalizeHHMM(raw, fallback string) string {
	s := strings.TrimSpace(raw)
	parts := strings.Split(s, ":")
	if len(parts) != 2 {
		return fallback
	}
	var h, m int
	if _, err := fmt.Sscanf(s, "%d:%d", &h, &m); err != nil || h < 0 || h > 23 || m < 0 || m > 59 {
		return fallback
	}
	return fmt.Sprintf("%02d:%02d", h, m)
}
