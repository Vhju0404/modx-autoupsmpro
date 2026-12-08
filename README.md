# MOD X · H TEAM — Tool Up Vàng & Up Sức Mạnh Pro v2.5.3

Bộ máy **Up Vàng · KS Vàng · Up Sức Mạnh** đa tài khoản chuẩn TeaMobi NRO v2.5.0, kiến trúc 3 tầng sạch nguồn 100% (**0 Unity · 0 Keylog · Mã nguồn mở · Chạy thẳng Win 7 / Win Server 2012+ / Win 10 / 11**):
- **Web QLTK (Go, cổng `:20309`)**: Quản lý dàn acc tập trung, đủ **21 Cụm Server TeaMobi** (`SV1–15`, `Super 1–3`, `VIP 2`, `U1`, `Naga`) + thêm Server tùy chỉnh, mật khẩu & API Key mã hóa `AES-256-GCM` cục bộ, truyền tham số kín qua `--stdin-launch`, Socket Hub `:20308`.
- **Client Game Hiện (`.NET 10 Win32`, `game/NroClient250.exe`)**: Siêu nhẹ (~13 MB RAM/tab, 0 Unity), hỗ trợ `MapOnly / Lite / Full / Blackout`, co giãn cửa sổ `120×90 → 1600×1000`, đánh mượt xóa hoạt ảnh chuẩn Mod PC.
- **Động Cơ Chạy Ẩn (`Rust 1.77.2 Win32 IOCP`, `game/nro-swarm.exe`)**: Thuần `msvcrt.dll` không phụ thuộc Win10/11 API, treo hàng chục tới hàng trăm acc ẩn chỉ ~1 MB RAM/acc (0% GPU) trên cả **VPS Windows Server 2012 / 2012 R2**, đồng bộ 1-1 với client hiện và **chuyển nóng 1-click** giữa `👁 Hiện tab` ⇄ `👻 Ẩn tab`.

> 🎬 **Xem Video Thực Chiến v2.5.3 (KS Vàng & Up Siêu Tốc)**: [Xem trực tiếp trên antibug.online](https://antibug.online) hoặc [Tải MP4 từ GitHub Release v2.5.3](https://github.com/Vhju0404/modx-autoupsmpro/releases/download/v2.5.3/ModX_AutoUpSMPro_v253_Demo.mp4)

## Điểm Đột Phá Mới Trên v2.5.3
1. **🏆 KS Vàng Thông Minh Theo `% HP` Quái (Chỉ Bật Khi Có Đối Thủ Đang Pem)**:
   - Tự phát hiện người chơi khác trong khu đánh quái qua gói thật `cmd=54/-4/-45` (bỏ qua chính mình, đệ tử nhà & Boss; đối thủ rời khu tắt KS ngay lập tức).
   - Khi có đối thủ tranh bãi: tự động **bỏ qua quái còn `< X% HP`** (mặc định `0%` = Tắt; bật `50%` trên bãi đông), ưu tiên chốt mục tiêu **máu đầy nhất** trước để ăn trọn vàng (cả đánh đơn lẫn AoE), kèm chốt chống đứng im nếu cả khu đều đã tụt máu.
   - Thực chiến Hang Khỉ Đen K12 có đối thủ tranh bãi: **`362–406ms` · `87.5–100% Acc` · `74–77 quái/phút` · `~14.8M vàng/giờ`**.
2. **🚀 Điều Hướng 127 Map Full + Bỏ Tàu Vũ Trụ 0 Ngọc + Tối Ưu Capsule**:
   - Phủ kín đồ thị 127 map (Trái Đất, Namek, Xayda, Tương Lai, Cold, Ngục Tù, Hành Tinh Thực Vật...), tự chọn đường Capsule ngắn nhất về thẳng bãi up.
   - Bỏ qua hoàn toàn màn bay tàu vũ trụ **0 tốn ngọc** (an toàn tuyệt đối, không skip nhầm trên bản đồ không gian).
   - Cố định cơ chế chống treo `LoadingMap` & phục hồi khu mượt khi chuyển map liên tục.
3. **🗺 Tên Map Rõ Ràng Tiếng Việt + Nút `Gán / Rải Map` Mỗi Acc 1 Bãi + `Che Tên` Kín**:
   - Tìm kiếm Map bằng tiếng Việt có/không dấu ngay trong danh sách thả xuống (`Hang Khỉ Đen (M83)`, `Ngục Tù (M155)`...), không còn nhớ mã số.
   - Nút **🗺 Gán / Rải Map** 2 chế độ: **Gán chung 1 Map** hoặc **Rải đều mỗi acc 1 Map** theo danh sách bãi tùy chọn (có xem trước trước khi áp dụng), hỗ trợ nhập nhanh `user|pass|sv|khu|mapId` và bảo toàn chế độ **🔒 Che tên** ở mọi modal.
4. **🛡 BossRadar Lọc Chuẩn NPC Không Gây Sát Thương**:
   - Né tức thì Boss thật & người bật cờ PK, nhưng **không bao giờ né nhầm** các thực thể vô hại (`Ăn trộm`, `Xinbato`, `Ở dơ`, `Trọng tài`, `Ông già Noel`, `Thỏ ngọc`, `Lân con`, `Người tuyết`, `Bí ma`...) gây hụt sản lượng vàng/giờ.
5. **⚡ Toàn Bộ Sức Mạnh Lõi Pro Kế Thừa Đầy Đủ**:
   - **AIMD Auto-Tuner** siết nhịp đánh sát trần server cho cả 3 hành tinh (`Trái Đất / Namek / Xayda`), **Namek Bất Tử (`#7 Trị Thương` 2 pha)**, **Auto Hợp Thể Bông Tai Porata (`454/921/1884`)**, **TĐLT Blink 0 Hoạt Ảnh**, xoay **27 Skill**, **Tự vứt / dùng item theo ID**, **Tự bán rác trắng & mua Thỏi Vàng (`457`)**, **Hẹn giờ 8h/ngày chuẩn bảo trì**, **Captcha `antibug.online`** & **FlashProxy xoay 0s**.

## Build & Tự Kiểm Chứng Mã Nguồn
```bat
build.bat
```
Chạy bộ kiểm tra 3 tầng (Go · Rust · C#):
- `game\NroClient250.exe --selftest`
- `go test -race -count=1 ./...`
- `cd swarm-rs && cargo +1.77.2 test`

## Kênh Chính Thức MOD X · H TEAM
- Tải bản đóng gói sẵn & xem Video thực chiến: https://antibug.online
- Mã nguồn công khai & Release: https://github.com/Vhju0404/modx-autoupsmpro
- Zalo Admin hỗ trợ / Proxy: `0961.916.167` (https://zalo.me/84961916167)
