# MOD X · H TEAM — Tool Up Vàng & Up Sức Mạnh Pro v2.5.2

Công cụ **Up Vàng & Up Sức Mạnh** đa tài khoản chuẩn TeaMobi NRO v2.5.0, kiến trúc 3 tầng sạch nguồn 100% (0 Unity · 0 Keylog · Miễn phí mã nguồn mở):
- **Web QLTK (Go, cổng `:20309`)**: Quản lý dàn acc tập trung, đủ **21 Cụm Server TeaMobi** (`SV1–15`, `Super 1–3`, `VIP 2`, `U1`, `Naga`) + thêm Server tùy chỉnh, mật khẩu & API Key mã hóa `AES-256-GCM` cục bộ, truyền tham số kín qua `--stdin-launch`, Socket Hub `:20308`.
- **Client Game Hiện (`.NET 10 Win32`, `game/NroClient250.exe`)**: Siêu nhẹ (~13 MB RAM/tab, 0 Unity), hỗ trợ `MapOnly / Lite / Full / Blackout`, co giãn cửa sổ `120×90 → 1600×1000`, đánh mượt xóa hoạt ảnh chuẩn Mod PC.
- **Động Cơ Chạy Ẩn (`Rust Win32 IOCP`, `game/nro-swarm.exe`)**: Treo hàng chục tới hàng trăm acc ẩn chỉ ~1 MB RAM/acc (0% GPU), đồng bộ 1-1 với client hiện và **chuyển nóng 1-click** giữa `👁 Hiện tab` ⇄ `👻 Ẩn tab`.

## Tính Năng Nổi Bật (v2.5.2)
1. **AIMD Auto-Tuner Nhịp Đánh Sát Trần Server (`~93–95%` Acc · `~122–124 đòn/phút`)**: Tự đo ACK sát thương thật từ server TeaMobi (`-9` / `-12` / `45`) để siết tốc độ đánh sát ngưỡng server chấp nhận cho **cả 3 hành tinh (Trái Đất / Namek / Xayda)**, giữ mốc đã học qua đổi khu; kèm sẵn chế độ `Chuẩn Mod PC` (`≥415ms`) và `Turbo` (`≥390ms`).
2. **Cơ Chế Ẩn Namek Bất Tử (`#7 Trị Thương` 2 Pha) & Auto Hợp Thể Bông Tai Porata (`454 / 921 / 1884`)**: Acc Namek tự hồi HP/KI bất tử; hỗ trợ tự hợp thể Bông Tai Porata (ưu tiên C3 → C2 → C1) khi mới login/relog hoặc khi game tự tách giữa chừng, đồng bộ cờ thật `isNhapThe` + `cmd=125` chống bấm đúp tách ngược.
3. **TĐLT Blink 0 Hoạt Ảnh, Xoay Đa Skill 27 Chiêu & Tách Khu Thông Minh**: Xóa hoạt ảnh `skillPaint`, lọc Quái Bay/Đất/Cả 2, vá triệt để **Tự tách khu liên acc** cả 3 tầng Go + Rust + C#, bổ sung **chọn nhanh Map/Khu từng acc ngay Tab 1** & nút **🔀 Chia Khu Đều** 1 chạm.
4. **Up Vàng, Vứt Item & Dùng Item Theo ID Chuẩn v250**: Hút Vàng / Ngọc / SKH / Đồ sao, cất Rương nhà, bán rác trắng (`<N sao, ko SKH`), **Tự vứt item theo ID** ngay tại bãi (`cmd=-43` 2 bước, khóa cứng bảo vệ SKH / đồ sao / Thỏi Vàng / TĐLT / Porata / Capsule / Đậu), **Tự dùng item theo ID** tự nhận icon buff `ItemTime` (retry 15s nếu hụt gói) + chu kỳ dự phòng, tự mua **Thỏi Vàng (`457`)**, mua Bùa BHM & cộng Tiềm Năng (`100/10/1`).
5. **Tự Tắt Acc Sau `N` Giờ Trong Ngày (Chuẩn 8h NRO · Reset Sau Bảo Trì `03:30–04:00`)**: Lưu bền thời gian online thực tế từng acc (`daily_runtime.json`, relog hay tắt mở QLTK không mất giờ), tự bắt thông báo bảo trì hệ thống trong game để reset sau khi server mở lại, mặc định fallback reset `04:00`.
6. **Thống Kê Live, Auto Captcha & FlashProxy Xoay 0s**: Đo `SM/h`, `Vàng/h`, `ETA`, Radar né Boss/PK liên acc, Telegram, Captcha `antibug.online`, Proxy Fail-Closed 0s cooldown.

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
