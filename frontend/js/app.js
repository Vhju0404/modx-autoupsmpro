// Bootstrap ứng dụng Web QLTK, bộ định tuyến Tab & kết nối SSE realtime
(() => {
  const TAB_TITLES = {
    accounts: "Quản Lý Tài Khoản",
    train: "Train Mượt & Combo 27 Skill Pro",
    proxies: "Proxy Tĩnh & FlashProxy Xoay",
    stats: "Thông Tin Úp",
    settings: "Cài Đặt Hệ Thống, Captcha & Telegram",
    logs: "Nhật Ký Hoạt Động"
  };

  window.openAccountStats = (accountId) => {
    if (window.TAB_STATS) TAB_STATS.selectedAccountId = accountId || "";
    switchTab("stats");
  };

  function switchTab(tab) {
    APP_STATE.activeTab = tab;
    document.querySelectorAll("#navList .nav-item").forEach((b) => {
      b.classList.toggle("active", b.dataset.tab === tab);
    });
    document.querySelectorAll(".tab-panel").forEach((p) => {
      const show = p.id === "tab-" + tab;
      p.classList.toggle("active", show);
      p.classList.toggle("hidden", !show);
    });
    document.getElementById("pageTitle").textContent = TAB_TITLES[tab] || tab;
    renderActiveTab(true);
  }

  function renderHeader() {
    const s = APP_STATE.snapshot.summary || {};
    document.getElementById("navAccCount").textContent = s.total_accounts || 0;
    document.getElementById("navLogCount").textContent = (APP_STATE.snapshot.logs || []).length;
    document.getElementById("topPowerRate").textContent = `${FMT.num(s.total_power_per_hour)} SM/h`;
    document.getElementById("topGoldRate").textContent = `${FMT.num(s.total_gold_per_hour)} V/h`;
    document.getElementById("sideFleetInfo").textContent = `${s.running_count || 0} chạy (👁${s.visible_count || 0}/👻${s.headless_count || 0}) · ${s.total_ram_mb || 0} MB`;
    const fb = document.getElementById("topFlashBadge");
    if (fb) fb.style.display = s.flash_proxy_enabled ? "inline-flex" : "none";
  }

  function renderActiveTab(force = false) {
    renderHeader();
    switch (APP_STATE.activeTab) {
      case "accounts": TAB_ACCOUNTS.render(); break;
      case "train": TAB_TRAIN.render(force); break;
      case "proxies": TAB_PROXIES.render(force); break;
      case "stats": TAB_STATS.render(); break;
      case "settings": TAB_SETTINGS.render(force); break;
      case "logs": TAB_SETTINGS.renderLogs(); break;
    }
  }

  function connectSSE() {
    const dot = document.getElementById("sseDot");
    const es = new EventSource("/api/events");
    es.onopen = () => { if (dot) { dot.classList.add("dot-online"); dot.classList.remove("dot-offline"); } };
    es.onerror = () => { if (dot) { dot.classList.remove("dot-online"); dot.classList.add("dot-offline"); } };
    es.addEventListener("state", (ev) => {
      try {
        APP_STATE.setSnapshot(JSON.parse(ev.data));
        renderActiveTab(false);
      } catch {}
    });
    es.addEventListener("log", (ev) => {
      try {
        const entry = JSON.parse(ev.data);
        APP_STATE.snapshot.logs = (APP_STATE.snapshot.logs || []).concat([entry]).slice(-260);
        if (APP_STATE.activeTab === "logs") TAB_SETTINGS.renderLogs();
        else document.getElementById("navLogCount").textContent = APP_STATE.snapshot.logs.length;
      } catch {}
    });
  }

  async function init() {
    document.querySelectorAll("#navList .nav-item").forEach((b) => {
      b.onclick = () => switchTab(b.dataset.tab);
    });
    // Tự động đánh dấu dirty khi người dùng gõ/tick bất kỳ ô nào trên các tab cài đặt (chống ghi đè khi chuyển tab)
    for (const key of ["train", "proxies", "settings"]) {
      const panel = document.getElementById("tab-" + key);
      if (!panel) continue;
      const mark = (e) => {
        if (e.target && e.target.matches("input,select,textarea")) APP_STATE.dirtyTabs[key] = true;
      };
      panel.addEventListener("input", mark);
      panel.addEventListener("change", mark);
    }
    document.getElementById("btnQuickSize").onclick = () => MODALS.openQuickSizeModal();
    document.getElementById("btnArrange").onclick = () =>
      API.hotAction("", "arrange").then((r) => FMT.toast(`Đã xếp lưới ${r.arranged || 0} cửa sổ game`, "info"));
    document.getElementById("btnPrivacy").onclick = () =>
      API.hotAction("", "privacy").then((r) => FMT.toast(r.privacy_mode ? "Đã bật che tên tài khoản" : "Đã tắt che tên", "info"));
    document.getElementById("btnStartVisible").onclick = () =>
      API.startAccounts({ all: true, headless: false }).then((r) => FMT.toast(`Đang mở ${r.started || 0} tab hiện (Pure Rust 30 FPS)`, "success")).catch((e) => FMT.toast(e.message, "error"));
    document.getElementById("btnStartHeadless").onclick = () =>
      API.startAccounts({ all: true, headless: true }).then((r) => FMT.toast(`Đang chạy ${r.started || 0} phiên ẩn (Rust IOCP)`, "success")).catch((e) => FMT.toast(e.message, "error"));
    document.getElementById("btnStopAll").onclick = () =>
      API.stopAccounts({ all: true }).then(() => FMT.toast("Đã dừng toàn bộ tài khoản", "info"));

    document.getElementById("modalBackdrop").onclick = (e) => {
      if (e.target.id === "modalBackdrop") MODALS.close();
    };
    window.addEventListener("keydown", (e) => { if (e.key === "Escape") MODALS.close(); });

    try {
      APP_STATE.setSnapshot(await API.getState());
    } catch (e) {
      FMT.toast("Không tải được trạng thái ban đầu: " + e.message, "error");
    }
    switchTab("accounts");
    connectSSE();
  }

  document.addEventListener("DOMContentLoaded", init);
})();
