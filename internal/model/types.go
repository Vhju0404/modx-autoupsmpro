package model

import "time"

const (
	ItemIDGoldBar = 457  // Thỏi vàng (500M vàng)
	ItemIDTDLT    = 521  // Tự động luyện tập (icon 4387)
	ItemIDTDLT2   = 1523 // Tự động luyện tập (biến thể sự kiện)
	ItemIDTDLT3   = 1524 // Tự động luyện tập (biến thể sự kiện)
	ItemIDNhoTim  = 211  // Nho tím (+100% thể lực)
	ItemIDNhoXanh = 212  // Nho xanh (+20% thể lực)
	ItemIDPorata1 = 454  // Bông tai Porata Cấp 1
	ItemIDPorata2 = 921  // Bông tai Porata Cấp 2
	ItemIDPorata3 = 1884 // Bông tai Porata Cấp 3

	DefaultSocketPort = 20308
	DefaultWebPort    = 20309
)

// SkillInfo thông tin 1 chiêu thức thật nhân vật đã học (đồng bộ live từ C# / Rust).
type SkillInfo struct {
	ID       int    `json:"id"`
	Name     string `json:"name"`
	Slot     int    `json:"slot"`
	Point    int    `json:"point,omitempty"`
	Type     int    `json:"type"`
	Cooldown int    `json:"cooldown"`
}

// ServerConfig thông tin cụm máy chủ NRO chính hoặc server tùy chỉnh (IP:Port).
type ServerConfig struct {
	ID   string `json:"id"`
	Name string `json:"name"`
	Host string `json:"host"`
	Port int    `json:"port"`
}

// FlashProxyConfig cấu hình Proxy dân cư xoay tức thì của FlashProxy (flashproxy.io).
type FlashProxyConfig struct {
	Enabled        bool   `json:"enabled"`
	Key            string `json:"key"`                       // user:pass hoặc host:port:user:pass hoặc http://user:pass@host:port
	Package        string `json:"package"`                   // "lite" (:9696) | "premium" (:10000) | "adam" (:8080)
	Country        string `json:"country"`                   // "VN" | "any" | mã quốc gia 2 chữ
	HoldMinutes    int    `json:"hold_minutes"`              // thời gian giữ 1 IP sticky (phút, mặc định 30)
	RotateOnRelog  bool   `json:"rotate_on_relog"`           // tự cấp IP mới mỗi lần relog / lỗi mạng
	FailClosed     bool   `json:"fail_closed"`               // cấm rơi về IP thật nếu FlashProxy lỗi/thiếu key
}

// Account tài khoản Up Sức Mạnh / Up Vàng Pro.
type Account struct {
	ID       string `json:"id"`
	Username string `json:"username"`
	Password string `json:"password"`
	Server   string `json:"server"`
	Note     string `json:"note,omitempty"`

	ProxyMode  string `json:"proxy_mode,omitempty"` // "" (theo cài đặt chung) | "direct" | "static" | "flash"
	Proxy      string `json:"proxy,omitempty"`      // proxy tĩnh riêng (host:port[:user:pass])
	ProxyType  string `json:"proxy_type,omitempty"` // "http" | "socks5"
	RunMode    string `json:"run_mode,omitempty"`   // "" | "visible" | "headless"
	Enabled    bool   `json:"enabled"`

	// Ghi đè riêng cho từng acc (-1 = dùng mặc định của Settings)
	FarmMapID       int   `json:"farm_map_id"`
	FarmZoneID      int   `json:"farm_zone_id"`
	GobackEnabled   *bool `json:"goback_enabled,omitempty"`
	GobackMapID     int   `json:"goback_map_id"`
	GobackZoneID    int   `json:"goback_zone_id"`
	GobackUseCoords bool  `json:"goback_use_coords"`
	GobackX         int   `json:"goback_x"`
	GobackY         int   `json:"goback_y"`
	TargetPower     int64 `json:"target_power,omitempty"`
	TargetGold      int64 `json:"target_gold,omitempty"`
}

// ProxyItem 1 proxy tĩnh HTTP/SOCKS5.
type ProxyItem struct {
	ID          string `json:"id"`
	Raw         string `json:"raw"`
	Type        string `json:"type"` // "http" | "socks5"
	Host        string `json:"host"`
	Port        int    `json:"port"`
	Username    string `json:"username,omitempty"`
	Password    string `json:"password,omitempty"`
	Status      string `json:"status"` // "unknown" | "live" | "die"
	PingMs      int64  `json:"ping_ms"`
	LastCheckAt int64  `json:"last_check_at"`
}

// MobTypeStat thống kê từng loại quái (chạm / lasthit / đòn TB) đồng bộ 1-1 từ Rust.
type MobTypeStat struct {
	TemplateID int     `json:"template_id"`
	Name       string  `json:"name"`
	Touches    int64   `json:"touches"`
	Lasthits   int64   `json:"lasthits"`
	HitsPerMob float64 `json:"hits_per_mob"`
}

// TrainStats thống kê hiệu suất Up SM & Up Vàng chuẩn Mod PC (mở rộng đầy đủ Thông Tin Úp).
type TrainStats struct {
	StartTimeMs       int64         `json:"start_time_ms"`
	ElapsedSec        int64         `json:"elapsed_sec"`
	StartPower        int64         `json:"start_power"`
	GainedPower       int64         `json:"gained_power"`
	PowerPerMin       float64       `json:"power_per_min"`
	PowerPerHour      float64       `json:"power_per_hour"`
	StartPotential    int64         `json:"start_potential"`
	GainedPotential   int64         `json:"gained_potential"`
	PotentialPerHour  float64       `json:"potential_per_hour"`
	StartGold         int64         `json:"start_gold"`
	GainedGold        int64         `json:"gained_gold"`
	GoldPerHour       float64       `json:"gold_per_hour"`
	StartGoldBars     int           `json:"start_gold_bars"`
	GainedGoldBars    int           `json:"gained_gold_bars"`
	TotalHits         int64         `json:"total_hits"`
	HitsPerMin        float64       `json:"hits_per_min"`
	MobsKilled        int64         `json:"mobs_killed"`
	MobsPerMin        float64       `json:"mobs_per_min"`
	MobsPerHour       float64       `json:"mobs_per_hour"`
	HitAccuracyPct    float64       `json:"hit_accuracy_pct"`
	EffectiveCdMs     int64         `json:"effective_cd_ms"`
	PaceMode          string        `json:"pace_mode,omitempty"`
	Deaths            int           `json:"deaths"`
	Relogs            int           `json:"relogs"`
	LootSKH           int           `json:"loot_skh"`
	LootStar          int           `json:"loot_star"`
	LootGems          int           `json:"loot_gems"`
	ItemsPicked       int64         `json:"items_picked"`
	EtaPowerSec       int64         `json:"eta_power_sec"`
	EtaGoldSec        int64         `json:"eta_gold_sec"`
	ShotsSent         int64         `json:"shots_sent"`
	ShotsPerMin       float64       `json:"shots_per_min"`
	MobTouches        int64         `json:"mob_touches"`
	TouchesPerMin     float64       `json:"touches_per_min"`
	MobLasthits       int64         `json:"mob_lasthits"`
	LasthitsPerMin    float64       `json:"lasthits_per_min"`
	PetTouches        int64         `json:"pet_touches"`
	PetTouchesPerMin  float64       `json:"pet_touches_per_min"`
	PetLasthits       int64         `json:"pet_lasthits"`
	PetLasthitsPerMin float64       `json:"pet_lasthits_per_min"`
	HitsPerMob        float64       `json:"hits_per_mob"`
	ShotsPerMob       float64       `json:"shots_per_mob"`
	OneShotKills      int64         `json:"one_shot_kills"`
	OneShotPct        float64       `json:"one_shot_pct"`
	HitNotDeadPct     float64       `json:"hit_not_dead_pct"`
	MissPct           float64       `json:"miss_pct"`
	CorpseShotPct     float64       `json:"corpse_shot_pct"`
	UnackPct          float64       `json:"unack_pct"`
	Recent5mMobsPM    float64       `json:"recent_5m_mobs_per_min"`
	Recent5mShotsPM   float64       `json:"recent_5m_shots_per_min"`
	Recent5mAckPct    float64       `json:"recent_5m_ack_pct"`
	MobBreakdown      []MobTypeStat `json:"mob_breakdown,omitempty"`
}

// Settings cấu hình toàn hệ thống Auto Up SM & Vàng Pro.
type Settings struct {
	SocketPort         int    `json:"socket_port"`
	WebPort            int    `json:"web_port"`
	GameExePath        string `json:"game_exe_path,omitempty"`
	WindowWidth        int    `json:"window_width,omitempty"`
	WindowHeight       int    `json:"window_height,omitempty"`
	AutoArrangeWindows bool   `json:"auto_arrange_windows"`
	MaxTabs            int    `json:"max_tabs,omitempty"`

	// 1. Bản đồ & Khu vực Train
	FarmMapID       int    `json:"farm_map_id"`        // Map up mặc định (vd 1, 2, 3, 27, 28, 29, 92, 105...)
	FarmZoneID      int    `json:"farm_zone_id"`       // -1 = tự chọn khu vắng; >= 0 = khóa khu cụ thể
	LockZone        bool   `json:"lock_zone"`          // Giữ cố định khu hiện tại
	AvoidCrowded    bool   `json:"avoid_crowded"`      // Đổi khu khi >= MaxPlayersZone người
	MaxPlayersZone  int    `json:"max_players_zone"`   // Mặc định 3
	AutoSplitZones  bool   `json:"auto_split_zones"`   // Tự tách khu giữa các acc cùng SV & Map
	SkipSuperMob    bool   `json:"skip_super_mob"`     // Bỏ qua Siêu Quái
	MobKindFilter   string `json:"mob_kind_filter"`    // "all" (cả 2) | "ground" (chỉ quái đất) | "fly" (chỉ quái bay)
	MinMobHP        int64  `json:"min_mob_hp"`         // Lọc HP quái tối thiểu (0 = tắt)
	MaxMobHP        int64  `json:"max_mob_hp"`         // Lọc HP quái tối đa (0 = tắt)
	TargetMobName       string `json:"target_mob_name"`        // Lọc đánh theo tên quái (rỗng = mọi quái)
	KsSkipHpPct         int    `json:"ks_skip_hp_pct"`         // KS vàng: bỏ qua quái dưới % HP khi có đối thủ đang đánh trong khu (0 = tắt)
	SwitchZoneWhenEmpty bool   `json:"switch_zone_when_empty"` // Tự đổi sang khu 0 người / ít người nhất khi hết quái sống
	KilisAmuletMinutes  int    `json:"kilis_amulet_minutes"`   // Map 181 Ôsin: tự mua Bùa hỗ trợ Kilis (0 = tắt | 10 | 60 | 530 phút)

	// 2. Chế độ Train mượt & Combo 27 Skill
	TrainMode          string  `json:"train_mode"`            // "tdlt" (dùng TĐLT) | "chay" (up chay không TĐLT)
	TeleToMobTDLT      bool    `json:"tele_to_mob_tdlt"`      // Mặc định false: đứng 1 chỗ đánh toàn map (nhanh nhất, 0 bước đi); true = blink sát quái
	FastAttackNoAnim   bool    `json:"fast_attack_no_anim"`   // Xóa hoạt ảnh skillPaint, bắn thẳng gói
	AttackPaceMode     string  `json:"attack_pace_mode"`      // "auto" (AIMD tự dò sát trần) | "safe_pc" (max 415ms, cd*1.2) | "turbo" (max 390ms, cd*1.1)
	AttackSkillMode    string  `json:"attack_skill_mode"`     // "punch_only" | "melee_only" | "all" | "slots"
	AttackSkillSlots   string  `json:"attack_skill_slots"`    // Fallback ô phím "1,2"
	AttackSkillIDs     []int   `json:"attack_skill_ids"`      // Danh sách Template ID 27 skill 3 hành tinh
	GameSpeed          float64 `json:"game_speed"`            // 1.0 .. 2.0
	CharSpeed          int     `json:"char_speed"`            // 4 .. 15

	// 3. Goback chuẩn Mod PC
	GobackEnabled   bool  `json:"goback_enabled"`
	GobackMapID     int   `json:"goback_map_id"`     // -1 = theo FarmMapID
	GobackZoneID    int   `json:"goback_zone_id"`    // -1 = giữ khu gần nhất
	GobackUseCoords bool  `json:"goback_use_coords"` // Quay lại đúng tọa độ X, Y
	GobackX         int   `json:"goback_x"`
	GobackY         int   `json:"goback_y"`
	GobackOnLowMP   bool  `json:"goback_on_low_mp"`  // Hết KI về nhà ăn đùi gà rồi Goback
	GobackMPAbs     int64 `json:"goback_mp_abs"`     // Về nhà khi MP < ngưỡng tuyệt đối (mặc định 10)
	GobackMPPct     int   `json:"goback_mp_pct"`     // Về nhà khi %MP < ngưỡng % (mặc định 5)

	// 4. TĐLT, Bùa, Sinh tồn & Cộng Tiềm Năng
	UseTdltIfHave      bool   `json:"use_tdlt_if_have"`
	AutoBuyTdlt        bool   `json:"auto_buy_tdlt"`
	TdltItemId         int    `json:"tdlt_item_id"`
	AutoBuyCharm       bool   `json:"auto_buy_charm"`
	CharmDuration      string `json:"charm_duration"` // "1h" | "8h" | "1m"
	CharmItemIDs       []int  `json:"charm_item_ids"`
	EatBeanHpPct       int    `json:"eat_bean_hp_pct"`
	EatBeanMpPct       int    `json:"eat_bean_mp_pct"`
	AutoEatGrape       bool   `json:"auto_eat_grape"`
	EatGrapeStaminaPct int    `json:"eat_grape_stamina_pct"`
	GrapePreference    string `json:"grape_preference"` // "auto" | "green" | "purple"
	AutoHarvestPea     bool   `json:"auto_harvest_pea"`
	AutoAskClanBean    bool   `json:"auto_ask_clan_bean"`
	AutoUpPotential    bool   `json:"auto_up_potential"`
	PotentialMode      string `json:"potential_mode"` // "balanced" | "sd_first" | "hp_ki_first" | "custom"
	TargetHP           int64  `json:"target_hp"`
	TargetKI           int64  `json:"target_ki"`
	TargetSD           int64  `json:"target_sd"`
	DodgeBossPk        bool   `json:"dodge_boss_pk"`
	AutoFusionPorata   bool   `json:"auto_fusion_porata"`

	// 5. Nhặt đồ, Up Vàng & Hành trang
	AutoPickGold       bool  `json:"auto_pick_gold"`
	AutoPickGems       bool  `json:"auto_pick_gems"`
	KeepAllSKH         bool  `json:"keep_all_skh"`
	MinKeepStars       int   `json:"min_keep_stars"`
	PickAll            bool  `json:"pick_all"`
	PickItemIDs        []int `json:"pick_item_ids"`
	AutoStoreHouse     bool  `json:"auto_store_house"`
	AutoSellTrash      bool  `json:"auto_sell_trash"`
	AutoDropItems      bool  `json:"auto_drop_items"`
	DropItemIDs        []int `json:"drop_item_ids"`
	AutoUseItems       bool  `json:"auto_use_items"`
	UseItemIDs         []int `json:"use_item_ids"`
	UseItemIntervalSec int   `json:"use_item_interval_sec"`
	AutoBuyGoldBar     bool  `json:"auto_buy_gold_bar"`  // Tự về Santa mua Thỏi Vàng (457) khi đầy vàng
	GoldBarThreshold   int64 `json:"gold_bar_threshold"` // Mặc định 1_900_000_000 xu

	// 6. Mục tiêu dừng & Thông báo
	TargetPower           int64  `json:"target_power"`            // 0 = treo vô hạn
	TargetGold            int64  `json:"target_gold"`             // 0 = treo vô hạn
	MaxOnlineMinutes      int    `json:"max_online_minutes"`      // 0 = không giới hạn (vd 480 = 8 giờ/ngày)
	DailyResetTime        string `json:"daily_reset_time"`        // Giờ reset ngày sau bảo trì (mặc định "04:00")
	AutoDetectMaintenance bool   `json:"auto_detect_maintenance"` // Tự reset giờ ngày khi phát hiện thông báo bảo trì game
	StopOnTarget          bool   `json:"stop_on_target"`

	// 7. Proxy (Tĩnh + FlashProxy Xoay)
	DefaultProxyMode string           `json:"default_proxy_mode"` // "direct" | "static" | "flash"
	FlashProxy       FlashProxyConfig `json:"flash_proxy"`

	// 8. Tối ưu VPS, Hiển thị, Captcha & Telegram
	AntiAfkMode        string `json:"anti_afk_mode"` // "nudge" | "off"
	EcoMode            string `json:"eco_mode"`      // "maponly" | "lite" | "full" | "blackout"
	FpsLimit           int    `json:"fps_limit"`
	BlackScreen        bool   `json:"black_screen"`
	Headless           bool   `json:"headless"`
	StaggerMs          int    `json:"stagger_ms"`
	CheckLagSec        int    `json:"check_lag_sec"`
	AutoRelog          bool   `json:"auto_relog"`
	PrivacyMode        bool   `json:"privacy_mode"`
	WindowTitlePrefix  string `json:"window_title_prefix"`
	CaptchaAutoSolve   bool   `json:"captcha_auto_solve"`
	CaptchaAPIKey      string `json:"captcha_api_key"`
	CaptchaURL         string `json:"captcha_url"`
	TelegramEnabled    bool   `json:"telegram_enabled"`
	TelegramToken      string `json:"telegram_token"`
	TelegramChatID     string `json:"telegram_chat_id"`
}

// DefaultSettings trả về bộ cấu hình chuẩn thực chiến cho Auto Up SM & Vàng Pro.
func DefaultSettings() Settings {
	return Settings{
		SocketPort:         DefaultSocketPort,
		WebPort:            DefaultWebPort,
		GameExePath:        "game\\nro-client.exe",
		WindowWidth:        380,
		WindowHeight:       240,
		AutoArrangeWindows: true,
		MaxTabs:            25,

		FarmMapID:      29, // Nam Kamê (phổ biến cho Up SM/Vàng, đổi tự do mọi map)
		FarmZoneID:     -1,
		LockZone:       false,
		AvoidCrowded:   true,
		MaxPlayersZone: 3,
		AutoSplitZones: true,
		SkipSuperMob:   true,
		MobKindFilter:  "all",
		MinMobHP:       0,
		MaxMobHP:       0,
		TargetMobName:       "",
		KsSkipHpPct:         0,
		SwitchZoneWhenEmpty: false,
		KilisAmuletMinutes:  0,

		TrainMode:        "tdlt",
		TeleToMobTDLT:    false,
		FastAttackNoAnim: true,
		AttackPaceMode:   "auto",
		AttackSkillMode:  "melee_only",
		AttackSkillSlots: "1",
		AttackSkillIDs:   []int{0, 2, 4, 17},
		GameSpeed:        1.0,
		CharSpeed:        9,

		GobackEnabled:   true,
		GobackMapID:     -1,
		GobackZoneID:    -1,
		GobackUseCoords: false,
		GobackX:         -1,
		GobackY:         -1,
		GobackOnLowMP:   false,
		GobackMPAbs:     10,
		GobackMPPct:     5,

		UseTdltIfHave:      true,
		AutoBuyTdlt:        true,
		TdltItemId:         ItemIDTDLT,
		AutoBuyCharm:       false,
		CharmDuration:      "1h",
		CharmItemIDs:       []int{213, 214, 219},
		EatBeanHpPct:       25,
		EatBeanMpPct:       20,
		AutoEatGrape:       true,
		EatGrapeStaminaPct: 20,
		GrapePreference:    "auto",
		AutoHarvestPea:     true,
		AutoAskClanBean:    false,
		AutoUpPotential:    false,
		PotentialMode:      "balanced",
		DodgeBossPk:        true,
		AutoFusionPorata:   false,

		AutoPickGold:       true,
		AutoPickGems:       true,
		KeepAllSKH:         true,
		MinKeepStars:       3,
		PickAll:            false,
		PickItemIDs:        []int{77, 190, 457, 861},
		AutoStoreHouse:     true,
		AutoSellTrash:      false,
		AutoDropItems:      false,
		DropItemIDs:        []int{},
		AutoUseItems:       false,
		UseItemIDs:         []int{},
		UseItemIntervalSec: 600,
		AutoBuyGoldBar:     false,
		GoldBarThreshold:   1_900_000_000,

		TargetPower:           0,
		TargetGold:            0,
		MaxOnlineMinutes:      0,
		DailyResetTime:        "04:00",
		AutoDetectMaintenance: true,
		StopOnTarget:          true,

		DefaultProxyMode: "direct",
		FlashProxy: FlashProxyConfig{
			Enabled:       false,
			Package:       "lite",
			Country:       "VN",
			HoldMinutes:   30,
			RotateOnRelog: true,
			FailClosed:    true,
		},

		AntiAfkMode:       "nudge",
		EcoMode:           "maponly",
		FpsLimit:          20,
		BlackScreen:       false,
		Headless:          false,
		StaggerMs:         1500,
		CheckLagSec:       45,
		AutoRelog:         true,
		PrivacyMode:       false,
		WindowTitlePrefix: "MODX PRO",
		CaptchaAutoSolve:  true,
		CaptchaURL:        "https://antibug.online/api/solve-text",
	}
}

// AccountRuntime trạng thái live của 1 tài khoản đang chạy.
type AccountRuntime struct {
	AccountID     string      `json:"account_id"`
	Status        string      `json:"status"` // "stopped" | "starting" | "running" | "error"
	RunningMode   string      `json:"running_mode"`
	PID           int         `json:"pid"`
	HWND          uintptr     `json:"-"`
	Connected     bool        `json:"connected"`
	CharID        int         `json:"char_id"`
	CharName      string      `json:"char_name"`
	Gender        int         `json:"gender"`
	MapID         int         `json:"map_id"`
	MapName       string      `json:"map_name"`
	ZoneID        int         `json:"zone_id"`
	CX            int         `json:"cx"`
	CY            int         `json:"cy"`
	HP            int64       `json:"hp"`
	HPFull        int64       `json:"hp_full"`
	MP            int64       `json:"mp"`
	MPFull        int64       `json:"mp_full"`
	Stamina       int         `json:"stamina"`
	MaxStamina    int         `json:"max_stamina"`
	Power         int64       `json:"power"`
	Potential     int64       `json:"potential"`
	Gold          int64       `json:"gold"`
	GoldBars      int         `json:"gold_bars"`
	Gems          int         `json:"gems"`
	Luong         int         `json:"luong"`
	LuongKhoa     int         `json:"luong_khoa"`
	BagFree       int         `json:"bag_free"`
	BagMax        int         `json:"bag_max"`
	TdltActive    bool        `json:"tdlt_active"`
	FSMState      string      `json:"fsm_state"`
	StatusText    string      `json:"status_text"`
	Paused        bool        `json:"paused"`
	BlackScreen   bool        `json:"black_screen"`
	EcoMode       string      `json:"eco_mode"`
	ActiveProxy   string      `json:"active_proxy"`
	FlashSession  string      `json:"flash_session,omitempty"`
	FlashExpires  int64       `json:"flash_expires,omitempty"`
	LastHeartbeat int64       `json:"last_heartbeat"`
	RestartCount  int         `json:"restart_count"`
	RamMB         int         `json:"ram_mb"`
	LastError     string      `json:"last_error"`
	Stats          TrainStats  `json:"stats"`
	LearnedSkills  []SkillInfo `json:"learned_skills,omitempty"`
	RecentEvents   []string    `json:"recent_events,omitempty"`
	DailyOnlineSec int64       `json:"daily_online_sec"`
	DailyLimitSec  int64       `json:"daily_limit_sec"`
	DailyOffAt     string      `json:"daily_off_at,omitempty"`
	DailyLimitHit  bool        `json:"daily_limit_hit,omitempty"`
}

// AccountRow dòng dữ liệu hiển thị cho Frontend.
type AccountRow struct {
	Account      Account        `json:"account"`
	Runtime      AccountRuntime `json:"runtime"`
	ServerName   string         `json:"server_name"`
	DisplayLabel string         `json:"display_label"`
}

// LogEntry bản ghi nhật ký hiển thị trên Web QLTK.
type LogEntry struct {
	Time    string `json:"time"`
	Level   string `json:"level"`
	Account string `json:"account"`
	Message string `json:"message"`
}

// FleetSummary tổng hợp tốc độ & KPI toàn dàn acc.
type FleetSummary struct {
	TotalAccounts       int     `json:"total_accounts"`
	RunningCount        int     `json:"running_count"`
	VisibleCount        int     `json:"visible_count"`
	HeadlessCount       int     `json:"headless_count"`
	TotalPowerPerHour   float64 `json:"total_power_per_hour"`
	TotalGoldPerHour    float64 `json:"total_gold_per_hour"`
	TotalGainedPower    int64   `json:"total_gained_power"`
	TotalGainedGold     int64   `json:"total_gained_gold"`
	TotalLootSKH        int     `json:"total_loot_skh"`
	TotalLootStar       int     `json:"total_loot_star"`
	TotalRamMB          int     `json:"total_ram_mb"`
	ActiveBossZones     int     `json:"active_boss_zones"`
	FlashProxyEnabled   bool    `json:"flash_proxy_enabled"`
}

// AppStateSnapshot gói trạng thái đồng bộ UI qua HTTP & SSE.
type AppStateSnapshot struct {
	Accounts []AccountRow   `json:"accounts"`
	Servers  []ServerConfig `json:"servers"`
	Proxies  []ProxyItem    `json:"proxies"`
	Settings Settings       `json:"settings"`
	Summary  FleetSummary   `json:"summary"`
	Logs     []LogEntry     `json:"logs"`
}

// FlashProxyCheckResult kết quả test kết nối live qua FlashProxy.
type FlashProxyCheckResult struct {
	OK        bool   `json:"ok"`
	IP        string `json:"ip,omitempty"`
	Country   string `json:"country,omitempty"`
	Package   string `json:"package,omitempty"`
	SessionID string `json:"session_id,omitempty"`
	ProxyMask string `json:"proxy_mask,omitempty"`
	LatencyMs int64  `json:"latency_ms"`
	Error     string `json:"error,omitempty"`
}

func NowUnixMs() int64 {
	return time.Now().UnixMilli()
}
