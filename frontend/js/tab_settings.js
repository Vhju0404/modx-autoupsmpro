// Tab 5 & Tab 6: Cài Đặt (Captcha + Telegram + VPS) và Nhật Ký realtime
window.TAB_SETTINGS = {
  _mounted: false,
  _logsMounted: false,
  _lastRunSig: "",

  render(force = false) {
    const el = document.getElementById("tab-settings");
    if (!el) return;
    const runningAccs = (APP_STATE.snapshot.accounts || []).filter((r) => r.runtime?.status === "running");
    const runSig = runningAccs.map((r) => r.account.id).join(",");
    const accOpts = runningAccs.map((r) => `<option value="${r.account.id}">${FMT.esc(r.display_label)}</option>`).join("");

    // SSE heartbeat: chỉ cập nhật danh sách acc đang chạy trong ô gửi captcha tay, KHÔNG ghi đè lại form
    if (!force && this._mounted) {
      if (runSig !== this._lastRunSig) {
        this._lastRunSig = runSig;
        const sel = document.getElementById("sCapAcc");
        if (sel && document.activeElement !== sel) {
          const prev = sel.value;
          sel.innerHTML = accOpts || `<option value="">(Không có acc đang chạy)</option>`;
          if (prev) sel.value = prev;
        }
      }
      return;
    }
    if (force && this._mounted && APP_STATE.dirtyTabs.settings) return;

    const cfg = APP_STATE.snapshot.settings || {};
    this._mounted = true;
    this._lastRunSig = runSig;

    el.innerHTML = `
      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;margin-bottom:10px">
        <div class="text-dim">API Key Captcha, Bot Token Telegram &amp; mật khẩu tài khoản đều được mã hóa AES-256-GCM trên ổ đĩa.</div>
        <button class="btn btn-primary" onclick="TAB_SETTINGS.save()">💾 Lưu Cài Đặt Hệ Thống</button>
      </div>

      <div class="grid-2">
        <div class="pro-card">
          <div class="pro-card-hdr">
            <span class="pro-card-title">🧩 Giải Captcha Tự Động &amp; Nhập Tay</span>
            <button class="btn btn-sm" onclick="TAB_SETTINGS.testCaptcha()">🧪 Test API Key</button>
          </div>
          <div class="form-grid">
            <div class="form-field"><label>API Key Captcha (lưu xong tự giải ảnh đang treo)</label><input id="sCapKey" type="password" value="${FMT.esc(cfg.captcha_api_key || "")}" oninput="APP_STATE.dirtyTabs.settings=true" /></div>
            <div class="form-field"><label>URL máy chủ Captcha</label><input id="sCapUrl" value="${FMT.esc(cfg.captcha_url || "https://antibug.online/api/solve-text")}" oninput="APP_STATE.dirtyTabs.settings=true" /></div>
          </div>
          <div class="toggle-row">
            <label class="chk-pill"><input type="checkbox" id="sCapAuto" ${cfg.captcha_auto_solve ? "checked" : ""} /> Bật tự động giải Captcha</label>
          </div>
          <div id="capTestBox"></div>

          <div style="margin-top:12px;padding-top:10px;border-top:1px solid var(--border)">
            <div style="font-size:12px;font-weight:600;margin-bottom:6px;color:var(--text-dim)">Gửi mã Captcha thủ công tới acc đang chạy</div>
            <div style="display:flex;gap:6px">
              <select id="sCapAcc" style="flex:1;background:var(--bg-input);border:1px solid var(--border);color:var(--text);border-radius:6px;padding:5px">${accOpts || `<option value="">(Không có acc đang chạy)</option>`}</select>
              <input id="sCapManual" placeholder="Nhập mã..." style="width:120px;background:var(--bg-input);border:1px solid var(--border);color:var(--text);border-radius:6px;padding:5px" />
              <button class="btn btn-sm btn-primary" onclick="TAB_SETTINGS.sendManualCap()">Gửi</button>
            </div>
          </div>
        </div>

        <div class="pro-card">
          <div class="pro-card-hdr">
            <span class="pro-card-title">✈️ Cảnh Báo Telegram (Đạt Mục Tiêu / Đồ Hiếm / Boss)</span>
            <button class="btn btn-sm" onclick="TAB_SETTINGS.testTele()">📨 Gửi Tin Thử</button>
          </div>
          <div class="form-grid">
            <div class="form-field"><label>Bot Token</label><input id="sTeleTok" type="password" value="${FMT.esc(cfg.telegram_token || "")}" oninput="APP_STATE.dirtyTabs.settings=true" /></div>
            <div class="form-field"><label>Chat ID</label><input id="sTeleChat" value="${FMT.esc(cfg.telegram_chat_id || "")}" oninput="APP_STATE.dirtyTabs.settings=true" /></div>
          </div>
          <div class="toggle-row">
            <label class="chk-pill"><input type="checkbox" id="sTeleOn" ${cfg.telegram_enabled ? "checked" : ""} /> Bật thông báo Telegram</label>
          </div>
        </div>
      </div>

      <div class="pro-card">
        <div class="pro-card-hdr"><span class="pro-card-title">🖥 Tối Ưu Đa Tab VPS, Anti-Lag &amp; Tự Relog 24/7</span></div>
        <div class="form-grid">
          <div class="form-field"><label>Số tab tối đa khi Chạy Hết</label><input id="sMaxTabs" type="number" min="1" max="200" value="${cfg.max_tabs || 25}" /></div>
          <div class="form-field"><label>Độ trễ mở giãn cách (ms)</label><input id="sStagger" type="number" min="200" max="30000" value="${cfg.stagger_ms || 1500}" /></div>
          <div class="form-field"><label>Phát hiện treo relog sau (giây)</label><input id="sLagSec" type="number" min="15" max="300" value="${cfg.check_lag_sec || 45}" /></div>
          <div class="form-field"><label>Tiền tố tiêu đề cửa sổ game</label><input id="sTitlePfx" value="${FMT.esc(cfg.window_title_prefix || "MODX PRO")}" /></div>
          <div class="form-field"><label>Chống AFK khi hết quái</label>
            <select id="sAntiAfk">
              <option value="nudge" ${cfg.anti_afk_mode !== "off" ? "selected" : ""}>Nhích nhẹ định kỳ (khuyên dùng)</option>
              <option value="off" ${cfg.anti_afk_mode === "off" ? "selected" : ""}>Tắt</option>
            </select>
          </div>
          <div class="form-field"><label>Chế độ chạy mặc định</label>
            <select id="sDefHeadless">
              <option value="0" ${!cfg.headless ? "selected" : ""}>👁 Hiện cửa sổ (Pure Rust 30 FPS)</option>
              <option value="1" ${cfg.headless ? "selected" : ""}>👻 Chạy ẩn (Rust IOCP ~1MB)</option>
            </select>
          </div>
        </div>
        <div class="toggle-row">
          <label class="chk-pill"><input type="checkbox" id="sAutoRelog" ${cfg.auto_relog ? "checked" : ""} /> Tự động Relog khi mất mạng / treo / crash</label>
          <label class="chk-pill"><input type="checkbox" id="sAutoArr" ${cfg.auto_arrange_windows ? "checked" : ""} /> Tự xếp lưới cửa sổ tab game</label>
          <label class="chk-pill"><input type="checkbox" id="sPrivacy" ${cfg.privacy_mode ? "checked" : ""} /> Ẩn tên tài khoản khi livestream / chụp ảnh</label>
        </div>
      </div>`;
  },

  async save() {
    const ok = await APP_STATE.saveSettingsPatch({
      captcha_api_key: document.getElementById("sCapKey").value.trim(),
      captcha_url: document.getElementById("sCapUrl").value.trim(),
      captcha_auto_solve: document.getElementById("sCapAuto").checked,
      telegram_token: document.getElementById("sTeleTok").value.trim(),
      telegram_chat_id: document.getElementById("sTeleChat").value.trim(),
      telegram_enabled: document.getElementById("sTeleOn").checked,
      max_tabs: parseInt(document.getElementById("sMaxTabs").value, 10) || 25,
      stagger_ms: parseInt(document.getElementById("sStagger").value, 10) || 1500,
      check_lag_sec: parseInt(document.getElementById("sLagSec").value, 10) || 45,
      window_title_prefix: document.getElementById("sTitlePfx").value.trim() || "MODX PRO",
      anti_afk_mode: document.getElementById("sAntiAfk").value,
      headless: document.getElementById("sDefHeadless").value === "1",
      auto_relog: document.getElementById("sAutoRelog").checked,
      auto_arrange_windows: document.getElementById("sAutoArr").checked,
      privacy_mode: document.getElementById("sPrivacy").checked
    });
    if (ok) { APP_STATE.dirtyTabs.settings = false; this._mounted = false; this.render(true); }
  },

  async testCaptcha() {
    const box = document.getElementById("capTestBox");
    box.innerHTML = `<div class="result-box">Đang kiểm tra API Key Captcha (không tốn lượt giải)...</div>`;
    try {
      const r = await API.testCaptcha(document.getElementById("sCapKey").value.trim(), document.getElementById("sCapUrl").value.trim());
      box.innerHTML = `<div class="result-box ${r.alive ? "ok" : "err"}">${r.alive ? "✅" : "❌"} ${FMT.esc(r.message)} ${r.detail ? "· " + FMT.esc(r.detail) : ""}</div>`;
    } catch (e) {
      box.innerHTML = `<div class="result-box err">❌ ${FMT.esc(e.message)}</div>`;
    }
  },

  async sendManualCap() {
    const id = document.getElementById("sCapAcc").value;
    const ans = document.getElementById("sCapManual").value.trim();
    if (!id || !ans) return FMT.toast("Chọn acc và nhập mã captcha", "warn");
    try {
      await API.manualCaptcha(id, ans);
      document.getElementById("sCapManual").value = "";
      FMT.toast("Đã gửi mã Captcha!", "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  },

  async testTele() {
    try {
      await API.testTelegram(document.getElementById("sTeleTok").value.trim(), document.getElementById("sTeleChat").value.trim());
      FMT.toast("Đã gửi tin thử tới Telegram!", "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  },

  renderLogs() {
    const el = document.getElementById("tab-logs");
    if (!el) return;
    const logs = (APP_STATE.snapshot.logs || []).slice().reverse();
    const flt = APP_STATE.logFilter;
    const q = (APP_STATE.logSearch || "").toLowerCase();
    const filtered = logs.filter((l) => {
      if (flt !== "ALL" && l.level !== flt) return false;
      if (q && !`${l.account} ${l.message}`.toLowerCase().includes(q)) return false;
      return true;
    });
    const rows = filtered.map((l) => `
      <div class="log-line log-${(l.level || "info").toLowerCase()}" style="display:flex;gap:8px;padding:4px 8px;border-bottom:1px solid rgba(255,255,255,0.04);font-family:Consolas,monospace;font-size:12px">
        <span class="text-muted">${FMT.esc(l.time)}</span>
        <span class="badge ${l.level === "ERROR" ? "badge-die" : (l.level === "WARN" ? "badge-warn" : "badge-live")}" style="min-width:48px;text-align:center">${FMT.esc(l.level)}</span>
        <span class="text-gold" style="min-width:95px">${FMT.esc(l.account)}</span>
        <span style="flex:1">${FMT.esc(l.message)}</span>
      </div>`).join("");

    if (!this._logsMounted || !document.getElementById("logRowsBody")) {
      this._logsMounted = true;
      el.innerHTML = `
        <div class="pro-card">
          <div class="pro-card-hdr">
            <span class="pro-card-title">📜 Nhật Ký Hoạt Động Realtime (<span id="logCountNum">${filtered.length}</span>)</span>
            <div style="display:flex;gap:6px">
              <select id="logFilterSel" onchange="APP_STATE.logFilter=this.value;TAB_SETTINGS.renderLogs()" style="background:var(--bg-input);border:1px solid var(--border);color:var(--text);border-radius:6px;padding:4px 8px">
                <option value="ALL" ${flt === "ALL" ? "selected" : ""}>Tất cả</option>
                <option value="INFO" ${flt === "INFO" ? "selected" : ""}>INFO</option>
                <option value="WARN" ${flt === "WARN" ? "selected" : ""}>WARN</option>
                <option value="ERROR" ${flt === "ERROR" ? "selected" : ""}>ERROR</option>
              </select>
              <input id="logSearchInp" placeholder="Lọc theo tên / nội dung..." value="${FMT.esc(APP_STATE.logSearch)}"
                oninput="APP_STATE.logSearch=this.value;TAB_SETTINGS.renderLogs()"
                style="background:var(--bg-input);border:1px solid var(--border);color:var(--text);border-radius:6px;padding:4px 8px" />
            </div>
          </div>
          <div id="logRowsBody" style="max-height:calc(100vh - 195px);overflow-y:auto"></div>
        </div>`;
    }
    const cntEl = document.getElementById("logCountNum");
    if (cntEl) cntEl.textContent = filtered.length;
    const bodyEl = document.getElementById("logRowsBody");
    if (bodyEl) bodyEl.innerHTML = rows || `<div style="padding:18px;color:var(--text-muted);text-align:center">Chưa có nhật ký.</div>`;
  }
};
