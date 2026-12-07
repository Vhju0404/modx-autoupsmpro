# MOD X · H TEAM — Auto Up SM & Vàng Pro v2.5.0

## Tổng quan
Hệ thống treo **Auto Up Sức Mạnh & Up Vàng Pro 24/7** cho Ngọc Rồng Online v250 (Clean-Room Hybrid):
- **Go Web QLTK (`ModX_HTeam_AutoUpSMPro.exe`)**: Web `:20309`, Socket Hub `:20308`, quản lý dàn acc, Proxy tĩnh + **FlashProxy xoay (`flashproxy.io`)**, Captcha auto-retry, Boss Radar liên acc cùng server, Thống kê & Tính toán tốc độ Up SM / TN / Vàng + ETA.
- **Client hiện tab `.NET 10` Win32 (`game\NroClient250.exe`)**: `MapOnly/Lite/Full/Blackout`, đổi size nóng `120×90..1600×1000`, đánh xóa hoạt ảnh chuẩn TeaMobi v250, TĐLT đứng xả max tốc hoặc Up chay, Combo 27 skill 3 hành tinh, Goback đầy đủ.
- **Engine chạy ẩn Rust IOCP (`game\nro-swarm.exe`)**: ~1 MB RAM/acc, đồng bộ 1-1 tính năng với client C#.

## Lệnh build & test
```powershell
.\build.bat
.\game\NroClient250.exe --selftest
go test -race ./...
pushd swarm-rs; cargo test --quiet; popd
& "$env:USERPROFILE\.gemini\tools\checksize\checksize.exe" .
.\pack_release.bat
```

## Quy ước
- Mọi file code tự viết < 500 dòng (tối đa < 800 dòng), 0 FAIL `checksize.exe`.
- Không commit `data/`, `release/`, binary `.exe`/`.zip`, thông tin tài khoản/key thật.
- Mọi thay đổi schema giữa Frontend ↔ Go ↔ C# ↔ Rust phải đồng bộ 1 nguồn sự thật theo `specs/auto-up-sm-pro/spec.md`.
