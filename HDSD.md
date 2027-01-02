# Hướng Dẫn Sử Dụng Nhanh — Tool Up Vàng & Up Sức Mạnh Pro v2.6.4 (Pure Rust 30 FPS · 0ms Ẩn⇄Hiện · Có `update.exe`)

## 1. Giải Nén, Khởi Chạy & Cập Nhật 1 Chạm (Hỗ Trợ Win Server 2012 R2 / Win 10 / Win 11 — 0 .NET)
1. Chuột phải vào file `ModX_HTeam_AutoUpSMPro_v264_Win2012_PureRust.zip` → chọn **Extract All (Giải nén)** ra thư mục riêng (vd `C:\ModX_UpVangUpSM\`) — không chạy trực tiếp trong WinRAR.
2. Mở `ModX_HTeam_AutoUpSMPro.exe` (không cần cài .NET Runtime — chạy thẳng VPS Windows Server 2012 / 2012 R2 tới Win 11).
3. Web QLTK sẽ tự mở tại `http://127.0.0.1:20309` (trên VPS Win 2012 nên mở bằng Chrome/Edge/Firefox; thu gọn xuống khay hệ thống khi đóng tab trình duyệt, dàn acc vẫn treo bình thường).
4. **Cập nhật phiên bản mới (`update.exe`):** bấm nút **⬆ Cập nhật** ngay trên thanh công cụ Web QLTK (hoặc bấm đúp `update.exe` trong thư mục tool) để tự tải bản mới nhất, cập nhật cả QLTK + client Rust và **giữ nguyên 100% thư mục `data/`** (không mất danh sách tài khoản, proxy, cài đặt).
5. **Nâng cấp v2.6.4:** Tối ưu thuật toán bám quái sống gần nhất chống bỏ mồi khi có người vào khu KS (Up Chay & khi có đối thủ đánh thẳng quái sống gần nhất không chạy vượt mặt; rút thời gian né quái trượt từ `10s → 3.5s` và tự gỡ khóa `0ms` ngay khi quái hồi sinh `cmd=-13`); giữ trọn bản vá Up Chay không TĐLT (`1 mobId`, tách di chuyển `96px/160ms` & đổi chiêu, sàn AIMD `415–560ms`, cầu dao chống khóa 30p/60p) và Fresh DNS UDP:53.

## 2. Thêm Tài Khoản, Rải Map Nhanh & Chuyển Nóng Hiện ⇄ Ẩn Tab
- Tab **Tài Khoản** → bấm **+ Thêm Acc** hoặc **📥 Nhập Nhiều** (`user|pass|sv1` hoặc `user|pass|sv1|khu|mapId`, hỗ trợ đủ 21 server TeaMobi + nút **🌐 Server** thêm server riêng).
- Bấm nút **🗺 Tên Map · K..** ngay trên từng dòng acc để đổi nhanh Map/Khu riêng (gõ tên tiếng Việt không dấu để lọc nhanh, vd `hang khi den`, `nguc tu`).
- Bấm **🗺 Gán / Rải Map** trên thanh công cụ để gán chung 1 bãi hoặc **rải đều mỗi acc 1 map** theo danh sách bãi chọn; bấm **🔀 Chia Khu** để chia đều khu 1 chạm.
- Bấm **👁 Chạy Hiện** hoặc **👻 Chạy Ẩn** đều dùng chung **1 lõi Rust IOCP (`game\nro-swarm.exe`) duy nhất**. Bấm **👁 Hiện** / **👻 Ẩn** hoặc đóng dấu `X` cửa sổ game sẽ **chuyển chế độ 0ms không ngắt mạng, không relog, không mất khu** — full icon Hành Trang & quái rõ nét 30 FPS (phím nóng `F2` HUD / `F3` Chơi tay / `F4` Eco-Màn đen / `F5` Khu / `F6` Lưu Goback / `F7` Reset đo; lệnh chat `/k5`, `/go10`, `/stopgo`, `/goback`, `/resetstats`, `/pace`, `/tdlt`, `/td`, `/help`).
- Mặc định bật **TĐLT Đứng im 1 chỗ đánh toàn map** (ẩn hoạt ảnh tối ưu tốc độ quái/phút lâu dài), và vẫn có tùy chọn tick dịch chuyển theo quái trong tab **Train & Combo Pro**.

## 3. Cấu Hình Up Vàng, KS Vàng Theo % HP, AIMD & Goback
- Tab **Train & Combo Pro**:
  - **Chọn Map Up** (tên tiếng Việt rõ ràng + đồ thị 127 map full, tự Capsule & bỏ tàu vũ trụ **0 tốn ngọc**); để **Khu = -1** để tự vào khu vắng & tự tách khu liên acc.
  - **🏆 KS Vàng theo `% HP` quái**: mặc định `0%` (tắt — đánh toàn tốc bình thường). Nếu up bãi đông hay bị ks vàng, chỉnh `50%` (hoặc `30%–70%`) → khi **có đối thủ thật trong khu đang đánh quái**, tool tự động bỏ qua quái còn dưới `% HP` đó và chốt ưu tiên con đầy máu nhất để ăn trọn vàng; khi đối thủ rời khu lập tức tắt KS về toàn tốc.
  - **Loại quái tàn sát**: chọn **Cả 2 (Quái Đất + Quái Bay)**, **Chỉ Quái Dưới Đất**, hoặc **Chỉ Quái Bay**.
  - **Chế độ đánh**: **TĐLT** (blink 0 hoạt ảnh tàn sát cả khu + tự mua TĐLT tại Santa) hoặc **Up Chay** (lướt cụm quái mượt không cần TĐLT).
  - **Nhịp đánh**: khuyên dùng **Auto (AIMD tự dò sát trần server ≥415ms)** cho cả 3 hành tinh; hoặc chọn **Chuẩn Mod PC** (`≥415ms`) / **Turbo** (`≥415ms`).
  - **Combo 27 Skill 3 Hành Tinh**: tick chiêu muốn dùng (acc **Namek** có học `#7 Trị thương` đã có sẵn cơ chế ẩn tự buff hồi HP/KI bất tử không cần tick!).
  - **Goback tọa độ**: bật **Goback** và bấm nút **📍** tại tab Tài Khoản khi acc đứng đúng bãi đẹp để khóa `(Map, Khu, X, Y)`.
- Bấm **💾 Lưu & Đồng Bộ Ngay** — toàn bộ acc đang treo nhận cấu hình tức thì không cần tắt game.

## 4. Hợp Thể Porata, Né Boss Chuẩn, Vứt/Dùng Item Theo ID, Hẹn Giờ 8h/Ngày
- Mục **Sinh Tồn**: bật **🔮 Auto Hợp Thể Bông Tai (454/921/1884)** và **🛡 Né Boss / PK** (đã lọc chuẩn NPC không gây sát thương như `Ăn trộm`, `Xinbato`, `Ở dơ`, `Trọng tài`… không né nhầm làm mất bãi).
- Mục **Hành Trang**: bật **Tự bán rác trắng (`<N sao, ko SKH`)**, **🗑 Tự vứt item theo ID** (vứt ngay bãi, tự khóa bảo vệ đồ hiếm/SKH/TV/TĐLT/Porata), **🧪 Tự dùng item theo ID** (vd `381,382,383,384,385`, tự nhận icon buff `ItemTime`), và **Tự mua Thỏi Vàng (457)**.
- Mục **Tự Tắt Theo Ngày**: chọn nhanh **8h (NRO)** (hoặc nhập số giờ tùy ý), mặc định reset sau bảo trì `04:00` và tự đọc thông báo bảo trì hệ thống trong game.
- Tab **Proxy & FlashProxy**: nhập Proxy tĩnh hoặc Key FlashProxy xoay 0s, bấm **🧪 Test Live IP** rồi lưu.
- Tab **Cài Đặt & Captcha**: dán API Key Captcha (mặc định `antibug.online`), bấm **🧪 Test API Key** rồi lưu.

## 5. Video Thực Chiến & Hỗ Trợ
- Xem Video Thực Chiến v2.5.3 trực tiếp tại: **https://antibug.online**
- Mã nguồn & Release: **https://github.com/Vhju0404/modx-autoupsmpro**
- Hỗ trợ kỹ thuật / Proxy: Zalo Admin **0961.916.167** (https://zalo.me/84961916167)
