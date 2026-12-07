# SPEC: MOD X · H TEAM — Auto Up SM & Vàng Pro v2.5.0

- **Trạng thái:** `da-chot`
- **Thư mục đích:** `./auto-up-sm-pro` (dự án độc lập)
- **Nền sạch (Clean-Room 100%):** Hybrid v2.5.0 — Go Web QLTK (`ModX_HTeam_AutoUpSMPro.exe`, Web `:20309`, Socket `:20308`) + `.NET 10` Win32 Client (`game\NroClient250.exe`) + Rust IOCP Swarm (`game\nro-swarm.exe`). 0 khung xương/DLL/dấu vết bên thứ ba.

## 1. Hợp đồng 3 tầng (Frontend ↔ Go QLTK ↔ C# & Rust)
- **Web QLTK (`:20309`) & Socket NDJSON (`:20308`):** không đụng các tool khác (`:20279` UpSM 3 mốc, `:20299` CSKB).
- **Khởi chạy an toàn:** C# qua `--stdin-launch` (JSON chứa credentials, `serverHost`, `serverPort`, `ipcPort`, `proxy`, `windowW` `120..1920`, `windowH` `90..1080`, `ecoMode`, `fps`, `maskCreds`, `extra.profileFile`); Rust qua `--daemon` STDIN/STDOUT NDJSON.
- **Session signature:** HMAC/SHA256 `accountId` giống `ComputeSessionSig` giữa Go, C# và Rust.
- **IPC Client → Hub:** `hello`, `telemetry` (gồm `power`, `potential`, `gold`, `gold_bars`, `hp/mp/stamina`, `map_id`, `zone_id`, `cx`, `cy`, `tdlt_active`, `fsm_state`, `status_text`, `learned_skills[]`, `stats{}`), `event` (`boss_spotted`, `target_reached`, `loot_rare`, `goback_captured`, `stuck`, `error`), `captcha`.
- **IPC Hub → Client:** `config_sync`, `hot_cmd` (`pause`, `resume`, `reset_stats`, `capture_goback`, `toggle_black_screen`, `eco_mode`, `resize`, `set_privacy`, `switch_zone`, `save_shot`), `boss_alert`, `captcha_answer`, `exit`.

## 2. Đối chiếu Ground-Truth Protocol & Cơ chế Train `mod pc`
- **Đánh xóa hoạt ảnh (`FastAttackNoAnim`):** xóa `me.skillPaint = null`, không chờ `skillInfoPaint()`, gọi thẳng `Service.sendPlayerAttack(vMob, empty, 1)` (cmd `54`), `Service.new_skill_not_focus(tpl, dir, tx, ty)` (cmd `-45` sub `20` cho `type=4` skill 24/25/26), `Service.skill_not_focus(0/1/2/3/4/6/7/8/9/10)` (cmd `-45`), `Trị thương` ID 7 -> `sendPlayerAttack(empty, self, 2)` (cmd `-60`).
- **Nhịp hồi chiêu chuẩn TeaMobi v250:**
  - Chế độ `safe_pc` (chuẩn `mod pc`): `cd = max(415ms, baseCd * 6 / 5)` cho đòn thường; `baseCd + 500ms` cho skill `7/18/20/22/23`.
  - Chế độ `turbo`: `cd = max(320ms, baseCd + 10ms)`.
- **TĐLT (`canAutoPlay` / buff `4387`) vs Up Chay:**
  - Có TĐLT: mặc định **đứng im xả đòn toàn map** (`tele_to_mob_tdlt = false`) tối đa tốc độ, chỉ blink nhặt đồ khi bật loot xa hoặc bật `tele_to_mob_tdlt = true`.
  - Up Chay (không TĐLT): giữ tầm an toàn `<= min(dx * 5 / 3, 215)` (cận chiến `52..58px`), đứng tâm cụm quái (`ComputeClusterStandX`), dịch bước có trần `<= 108px` + `snapFloor` tránh `RESET_POINT`.
- **Goback (chuẩn `mod pc`):** `goback_enabled`, `goback_map_id`, `goback_zone_id`, `goback_use_coords`, `goback_x`, `goback_y`, `goback_on_low_mp`, `goback_mp_abs`, `goback_mp_pct`. Hết KI/chết -> về nhà (`21 + gender`) ăn Đùi Gà / hái đậu -> quay lại đúng Map + Khu + `(X, Y)`.
- **Thống kê Up Pro:** lưu mốc `(startTime, startPower, startPotential, startGold, startGoldBars)` -> tính `elapsedSec`, `+SM`, `SM/phút`, `SM/giờ`, `+TN`, `TN/giờ`, `+Vàng`, `Vàng/giờ (v/h)`, `ETA` chạm `target_power` / `target_gold`, `hits/phút`, `deaths`, `relogs`.
- **Mua đồ & Bùa:** `buyItem(type, id, qty)` cmd `6` chỉ ghi `short qty` khi `qty > 1`; Santa Map 5 NPC `39` (TĐLT `521`, Thỏi Vàng `457` khi `xu >= gold_bar_threshold`); Bà Hạt Mít Map `42+gender` NPC `21` (Bùa `1h/8h/1m`, kiểm `OPT 63/64/65` còn `> 5` phút).
- **Cộng tiềm năng:** `upPotential(type 0..4, num 100/10/1)` cmd `-66`.
- **FlashProxy xoay (`flashproxy.io`):** `lite` -> `lite.flashproxy.io:9696`, `premium` -> `lite.flashproxy.io:10000`, `adam` -> `adam.flashproxy.io:8080`; username `{user}[-country-{CC}]-session-{rand}-time-{hold|long}`; tự lọc cờ cũ tránh 407; xoay IP tức thì 0 cooldown; fail-closed tuyệt đối.

## 3. State Machine & ControlLease
| Tầng ưu tiên | Trạng thái | Hành vi & Lối thoát |
|---|---|---|
| `Critical` | `INIT_SYNC`, `CAPTCHA`, `PAUSED`, `TARGET_DONE` | Dừng combat khi gặp Captcha / đạt mốc SM-Vàng-Giờ (báo Telegram) |
| `Survival` | `DEAD`, `HOME_RECOVER`, `BOSS_EVAC` | Chết -> `returnTownFromDead`; hết KI (Goback) -> về nhà ăn Đùi Gà; Boss/PK -> khóa khu 10p + broadcast cùng SV + nhảy khu an toàn |
| `Shop/Bag` | `BUY_CHARM`, `BUY_TDLT`, `BUY_GOLD_BAR`, `STORE_HOUSE` | Timeout 45s mọi chuyến đi; thiếu ngọc/vàng -> cooldown 15p không loop vô hạn |
| `Nav` | `GOBACK_NAV`, `FARM_NAV` | Xmap về `goback_map_id` hoặc `farm_map_id`, vào khu vắng/khu khóa, về `(X,Y)` |
| `Task` | `TRAIN_GRIND` | Ăn đậu/nho -> cộng tiềm năng -> hút loot không chặn đánh -> Combo buff -> Xả đòn xóa hoạt ảnh |

## 4. Tiêu chí Hội tụ 3 tầng
- **T1 (Pure/DST):** `NroClient250.exe --selftest` (ALL PASS gồm Goback, Stats/ETA, Skill 27, BossRadar, Shop/Potential, EcoRender), `go test -race ./...` (ALL PASS gồm FlashProxy parser/rotator, Captcha pending, BossRadar, Stats/ETA), `cargo test` (ALL PASS).
- **T2 (Contract/Bin/Hygiene):** `checksize.exe` 0 FAIL / 0 WARN, `node --check` sạch mọi JS, 0 dấu vết ngoại lai (`sach-nguon-va-clean-room`), SHA256 `disk == release\*.zip` khớp 3/3 binary.
- **T3 (Live):** Smoke test QLTK Web `:20309`, Socket `:20308`, FlashProxy session generator, mở cửa sổ `NroClient250.exe` `MapOnly`/`Full`/`160×110` xác nhận render; test live server thật khi có acc test.
