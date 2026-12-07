# MOD X · H TEAM — Tool Up Vàng & Up Sức Mạnh Pro v2.5.0

Công cụ **Up Vàng & Up Sức Mạnh** đa tài khoản chuẩn TeaMobi NRO v2.5.0, kiến trúc 3 tầng sạch nguồn 100% (0 Unity · 0 Keylog · Miễn phí mã nguồn mở):
- **Web QLTK (Go, cổng `:20309`)**: Quản lý dàn acc tập trung, mật khẩu & API Key mã hóa `AES-256-GCM` cục bộ, truyền tham số kín qua `--stdin-launch`, Socket Hub `:20308`.
- **Client Game Hiện (`.NET 10 Win32`, `game/NroClient250.exe`)**: Siêu nhẹ (~13 MB RAM/tab, 0 Unity), hỗ trợ `MapOnly / Lite / Full / Blackout`, co giãn cửa sổ `120×90 → 1600×1000`, đánh mượt xóa hoạt ảnh chuẩn Mod PC.
- **Động Cơ Chạy Ẩn (`Rust Win32 IOCP`, `game/nro-swarm.exe`)**: Treo hàng chục tới hàng trăm acc ẩn chỉ ~1 MB RAM/acc (0% GPU), đồng bộ 1-1 với client hiện và **chuyển nóng 1-click** giữa `👁 Hiện tab` ⇄ `👻 Ẩn tab`.

## Tính Năng Nổi Bật (Đã Kiểm Chứng Thực Chiến `sv7`)
1. **AIMD Auto-Tuner Nhịp Đánh Sát Trần Server (`~93–95%` Acc · `~122–124 đòn/phút`)**: Tự đo ACK sát thương thật từ server TeaMobi (`-9` / `-12` / `45`) để siết tốc độ đánh sát ngưỡng server chấp nhận cho **cả 3 hành tinh (Trái Đất / Namek / Xayda)**, giữ mốc đã học qua đổi khu; kèm sẵn chế độ `Chuẩn Mod PC` (`≥415ms`) và `Turbo` (`≥390ms`).
2. **Cơ Chế Ẩn Namek Bất Tử (Tự Buff `#7 Trị Thương` 2 Pha)**: Mọi acc Namek có học Trị thương tự động buff lên bản thân khi HP/KI ≤ 80% và khẩn cấp P0.5 khi HP ≤ 45% (kể cả không tick trong bảng Combo), tự xác nhận sớm & tránh retry ảo khi `#12 Đẻ trứng` đốt KI — giữ acc bất tử 24/7.
3. **TĐLT Blink 0 Hoạt Ảnh & Xoay Đa Skill 27 Chiêu 3 Hành Tinh**: Xóa hoạt ảnh `skillPaint`, nhảy 1 gói tới cụm quái gần nhất + xả đòn cùng tick, chọn **Chỉ Quái Bay / Chỉ Quái Dưới Đất / Tàn Sát Cả 2**, xoay đa skill mượt trên cả Rust & C#, lọc Siêu Quái / HP / Tên quái, hỗ trợ cả **TĐLT** (tự mua TĐLT Santa) lẫn **Up Chay**.
4. **Goback Chuẩn Mod PC & Up Vàng Tự Động**: Chết hoặc cạn KI tự về nhà ăn Đùi Gà miễn phí rồi quay lại chính xác `(Map, Khu, X, Y)` (có nút **📍 Lấy Goback** 1 chạm); hút Vàng / Ngọc / SKH / Đồ có sao, tự cất Rương nhà, bán rác trắng, tự mua **Thỏi Vàng (`457`)**, mua Bùa Bà Hạt Mít (`1h/8h/1m`), tự cộng Tiềm Năng (`100/10/1`).
5. **Thống Kê Live & Máy Tính Dự Báo Up**: Đo thời gian thực `+SM`, `SM/phút`, `SM/giờ`, `+TN`, `+Vàng` (gồm Thỏi Vàng), `Vàng/giờ`, `Đòn/phút`, `% chính xác`, `ETA` + Radar né Boss/PK liên acc + báo Telegram.
6. **Auto Captcha + Proxy Tĩnh & FlashProxy Xoay 0s**: Tích hợp giải Captcha (mặc định `antibug.online`), xoay IP tức thì 0s cooldown từng acc / toàn dàn, chế độ `Fail-Closed` chống lộ IP thật.

## Build & Tự Kiểm Chứng Mã Nguồn
```bat
build.bat
```
Tự chạy bộ kiểm tra lõi:
- `game\NroClient250.exe --selftest`
- `go test -race ./...`
- `cd swarm-rs && cargo test`

## Kênh Chính Thức MOD X · H TEAM
- Tải bản đóng gói sẵn: https://antibug.online
- Mã nguồn công khai: https://github.com/Vhju0404/modx-autoupsmpro
- Zalo Admin hỗ trợ / Proxy: `0961.916.167` (https://zalo.me/84961916167)
