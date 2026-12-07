# MOD X · H TEAM — Auto Up Sức Mạnh & Vàng Pro v2.5.0

Công cụ treo Up Sức Mạnh & Up Vàng đa tài khoản chuẩn TeaMobi NRO v2.5.0, kiến trúc 3 tầng sạch nguồn 100%:
- **Web QLTK (Go, cổng `:20309`)**: Quản lý tập trung, lưu mật khẩu & API Key mã hóa AES-256-GCM, Socket Hub `:20308`.
- **Client Game Hiện (`.NET 10 Win32`, `game/NroClient250.exe`)**: Siêu nhẹ (~13 MB/tab), hỗ trợ `MapOnly / Lite / Full / Blackout`, chỉnh cỡ cửa sổ từ `120×90` đến `1600×1000`, đánh mượt xóa hoạt ảnh chuẩn Mod PC.
- **Động Cơ Chạy Ẩn (`Rust Win32 IOCP`, `game/nro-swarm.exe`)**: Chạy hàng chục đến hàng trăm acc ẩn chỉ ~1 MB RAM/acc, đồng bộ 100% logic với client hiện và chuyển nóng 👁 Hiện / 👻 Ẩn bất kỳ lúc nào.

## Tính Năng Nổi Bật
1. **Train Mượt Chuẩn Mod PC**: Xóa hoạt ảnh skill (`skillPaint`), 2 chế độ nhịp gửi gói (`Chuẩn Mod PC` ≥415ms / `cd×1.2` và `Turbo` ≥320ms / `cd+10ms`), hỗ trợ cả **TĐLT** (đứng xả toàn map max tốc, tự mua TĐLT tại Santa) lẫn **Up Chay** (lướt cụm quái mượt chống `RESET_POINT`).
2. **Chọn Mọi Map & Combo 27 Skill 3 Hành Tinh**: Hỗ trợ full map NRO (Trái Đất, Namek, Xayda, Nappa, Tương Lai, Cold, Ngũ Hành Sơn, Yardart), 27 chiêu tấn công + 8 chiêu hỗ trợ (TTNL, Khiên, Khỉ, Đẻ trứng, Trị thương, TDHS, Huýt sáo), lọc Siêu Quái / HP quái / Tên quái.
3. **Goback Chuẩn Mod PC**: Tự hồi sinh về nhà ăn Đùi Gà khi chết hoặc cạn KI, rồi quay lại chính xác Map + Khu + Tọa độ `(X, Y)`. Có nút **📍 Lấy Goback** ngay trên bảng tài khoản.
4. **Thống Kê & Máy Tính Dự Báo Up**: Đo live `+SM`, `SM/phút`, `SM/giờ`, `+TN`, `+Vàng` (gồm cả Thỏi Vàng), `v/giờ`, `Đòn/phút`, `ETA` đạt mục tiêu + Máy tính dự báo thời gian Up.
5. **Tiện Ích Toàn Diện**: Ăn đậu, ăn Nho xanh/tím, thu hoạch cây đậu, xin đậu bang, mua Bùa Bà Hạt Mít (`1h/8h/1m`), tự cộng Tiềm Năng (`100/10/1`), hút Vàng/Ngọc/SKH/Đồ sao, tự cất Rương nhà, bán rác trắng, tự mua Thỏi Vàng (`457`), Radar né Boss/PK liên acc, cảnh báo Telegram.
6. **Captcha + Proxy Tĩnh + FlashProxy Xoay (`flashproxy.io`)**: Tích hợp nguyên bản FlashProxy (Lite `:9696`, Premium `:10000`, Adam `:8080`), tự gọt cờ cũ chống 407, xoay IP tức thì 0s cooldown từng acc hoặc toàn dàn, chế độ Fail-Closed chống lộ IP thật.

## Build & Kiểm Chứng
```bat
build.bat
```
Tự kiểm tra lõi:
- `game\NroClient250.exe --selftest`
- `go test -race ./...`
- `cd swarm-rs && cargo test`
