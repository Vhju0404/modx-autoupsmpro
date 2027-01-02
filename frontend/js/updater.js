// Kiểm tra & khởi chạy update.exe từ Web QLTK (giữ nguyên 100% thư mục data/)
(() => {
  function renderUpdateBar(info) {
    const bar = document.getElementById("updateNotifyBar");
    if (!bar) return;
    if (!info || !info.has_update) {
      bar.style.display = "none";
      bar.classList.add("hidden");
      return;
    }
    const sz = info.size_mb ? ` · ${FMT.esc(info.size_mb)}` : "";
    bar.innerHTML = `
      <span>🚀 Đã có bản mới <b>${FMT.esc(info.latest_tag)}</b> (đang dùng ${FMT.esc(info.current_version)}${sz}) — Cập nhật giữ nguyên 100% <code>data/</code> tài khoản!</span>
      <div style="display:flex;gap:6px;align-items:center">
        <button class="btn btn-sm btn-primary" id="btnBarRunUpdate">⬆ Cập nhật ngay</button>
        <button class="btn btn-sm" id="btnBarHideUpdate">Để sau</button>
      </div>
    `;
    bar.classList.remove("hidden");
    bar.style.display = "flex";
    const runBtn = document.getElementById("btnBarRunUpdate");
    if (runBtn) runBtn.onclick = () => openUpdateModal(info);
    const hideBtn = document.getElementById("btnBarHideUpdate");
    if (hideBtn) hideBtn.onclick = () => { bar.style.display = "none"; bar.classList.add("hidden"); };
  }

  function openUpdateModal(info) {
    const hasUpd = Boolean(info && info.has_update);
    const canAuto = Boolean(info && info.has_updater_exe);
    const curVer = (info && info.current_version) || "v2.6.3";
    const latest = (info && info.latest_tag) || curVer;
    const sz = info && info.size_mb ? ` · ${FMT.esc(info.size_mb)}` : "";
    const noteHtml = info && info.notes
      ? `<div style="margin-top:8px;font-size:12.5px;line-height:1.5;color:var(--text-dim)">${FMT.esc(info.notes)}</div>`
      : "";
    MODALS.open(`
      <div class="modal-header">
        <strong>⬆ Cập Nhật Tự Động (update.exe)</strong>
        <button class="btn btn-sm" onclick="MODALS.close()">✕</button>
      </div>
      <div class="modal-body">
        <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center">
          <span class="badge">Bản hiện tại: ${FMT.esc(curVer)}</span>
          <span class="badge ${hasUpd ? "badge-gold-pill" : ""}">Mới nhất: ${FMT.esc(latest)}${sz}</span>
        </div>
        ${noteHtml}
        <div style="margin-top:10px;font-size:12.5px;color:#86efac">
          ✓ <code>update.exe</code> sẽ tự đóng tab, tải gói mới, cập nhật cả QLTK + Rust client và bảo toàn cứng 100% thư mục <code>data/</code>.
        </div>
        ${!canAuto ? '<div style="margin-top:8px;font-size:12.5px;color:#fca5a5">⚠ Chưa thấy <code>update.exe</code> cạnh tool — hãy tải gói đầy đủ tại <b>antibug.online</b>.</div>' : ""}
      </div>
      <div class="modal-footer">
        ${canAuto ? `<button class="btn btn-primary" id="btnConfirmApplyUpdate">${hasUpd ? `⬆ Cập nhật lên ${FMT.esc(latest)}` : "↻ Cài lại bản mới nhất"}</button>` : ""}
        <button class="btn" onclick="MODALS.close()">Đóng</button>
      </div>
    `);
    const btnApply = document.getElementById("btnConfirmApplyUpdate");
    if (btnApply) {
      btnApply.onclick = async () => {
        btnApply.disabled = true;
        try {
          FMT.toast("Đang đóng tab & khởi chạy update.exe...", "info");
          await API.applyUpdate(info.download_url || "", info.latest_tag || "");
          MODALS.close();
        } catch (err) {
          btnApply.disabled = false;
          FMT.toast("Lỗi khởi chạy update.exe: " + err.message, "error");
        }
      };
    }
  }

  async function runCheck(manual) {
    const btn = document.getElementById("btnCheckUpdate");
    if (manual && btn) btn.disabled = true;
    try {
      const info = await API.checkUpdate(Boolean(manual));
      if (!info || info.error) {
        if (manual) FMT.toast("Không kiểm tra được bản mới: " + ((info && info.error) || "lỗi mạng"), "error");
        return;
      }
      renderUpdateBar(info);
      if (manual) {
        if (info.has_update) openUpdateModal(info);
        else FMT.toast(`✅ Đang dùng bản mới nhất (${info.current_version})!`, "success");
      }
    } catch (err) {
      if (manual) FMT.toast("Lỗi kiểm tra cập nhật: " + err.message, "error");
    } finally {
      if (manual && btn) btn.disabled = false;
    }
  }

  document.addEventListener("DOMContentLoaded", () => {
    const btn = document.getElementById("btnCheckUpdate");
    if (btn) btn.onclick = () => runCheck(true);
    setTimeout(() => runCheck(false), 2000);
  });
})();
