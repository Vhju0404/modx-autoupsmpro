// Tab 3: FlashProxy Dân Cư Xoay (flashproxy.io) & Kho Proxy Tĩnh HTTP/SOCKS5
window.TAB_PROXIES = {
  _mounted: false,

  _buildProxyRowsHtml(proxies) {
    const rows = proxies.map((p) => `
      <tr>
        <td class="mono">${FMT.esc(p.type.toUpperCase())}</td>
        <td class="mono">${FMT.esc(p.host)}:${p.port}</td>
        <td class="mono text-dim">${p.username ? FMT.esc(p.username) : "—"}</td>
        <td><span class="badge ${p.status === "live" ? "badge-live" : (p.status === "die" ? "badge-die" : "")}">${FMT.esc(p.status)}</span></td>
        <td class="mono">${p.ping_ms ? p.ping_ms + " ms" : "—"}</td>
        <td><button class="btn-xs danger" onclick="API.deleteProxies({ids:['${p.id}']})">Xóa</button></td>
      </tr>`).join("");
    return rows || `<tr><td colspan="6" style="text-align:center;color:var(--text-muted);padding:18px">Chưa có proxy tĩnh nào.</td></tr>`;
  },

  render(force = false) {
    const el = document.getElementById("tab-proxies");
    if (!el) return;
    const proxies = APP_STATE.snapshot.proxies || [];

    // SSE cập nhật: chỉ refresh bảng proxy tĩnh, KHÔNG xóa form FlashProxy / ô đang gõ
    if (!force && this._mounted) {
      const tb = document.getElementById("pStaticTbody");
      const cnt = document.getElementById("pStaticCount");
      if (tb) tb.innerHTML = this._buildProxyRowsHtml(proxies);
      if (cnt) cnt.textContent = proxies.length;
      return;
    }
    if (force && this._mounted && APP_STATE.dirtyTabs.proxies) return;

    const cfg = APP_STATE.snapshot.settings || {};
    const fp = cfg.flash_proxy || {};
    this._mounted = true;

    const rowsHtml = this._buildProxyRowsHtml(proxies);

    el.innerHTML = `
      <div class="flash-banner">
        <div class="pro-card-hdr" style="border-bottom-color:rgba(245,158,11,0.28)">
          <span class="pro-card-title">⚡ FlashProxy Dân Cư Xoay Tức Thì (flashproxy.io — 0s Cooldown)</span>
          <div style="display:flex;gap:6px">
            <button class="btn btn-sm" onclick="TAB_PROXIES.testFlash()">🧪 Test Live IP</button>
            <button class="btn btn-sm" onclick="API.rotateFlashAll().then(r=>FMT.toast('Đã xoay IP cho '+r.rotated+' acc!','success')).catch(e=>FMT.toast(e.message,'error'))">🔄 Xoay Toàn Dàn</button>
            <button class="btn btn-sm btn-primary" onclick="TAB_PROXIES.saveFlash()">💾 Lưu FlashProxy</button>
          </div>
        </div>
        <div class="form-grid">
          <div class="form-field"><label>Chế độ Proxy mặc định toàn dàn</label>
            <select id="pDefMode" onchange="APP_STATE.dirtyTabs.proxies=true">
              <option value="direct" ${cfg.default_proxy_mode === "direct" ? "selected" : ""}>Mạng nhà (Direct)</option>
              <option value="static" ${cfg.default_proxy_mode === "static" ? "selected" : ""}>Kho Proxy Tĩnh</option>
              <option value="flash" ${cfg.default_proxy_mode === "flash" ? "selected" : ""}>⚡ FlashProxy Xoay (mỗi acc 1 IP riêng)</option>
            </select>
          </div>
          <div class="form-field" style="grid-column:span 2"><label>Key FlashProxy (<code>user:pass</code> hoặc <code>host:port:user:pass</code> — tự gọt cờ cũ chống 407)</label>
            <input id="pFpKey" type="password" value="${FMT.esc(fp.key || "")}" placeholder="lite.flashproxy.io:9696:user:pass hoặc user:pass" oninput="APP_STATE.dirtyTabs.proxies=true" />
          </div>
          <div class="form-field"><label>Gói FlashProxy</label>
            <select id="pFpPkg" onchange="APP_STATE.dirtyTabs.proxies=true">
              <option value="lite" ${fp.package === "lite" ? "selected" : ""}>Lite (lite.flashproxy.io:9696)</option>
              <option value="premium" ${fp.package === "premium" ? "selected" : ""}>Premium (lite.flashproxy.io:10000)</option>
              <option value="adam" ${fp.package === "adam" ? "selected" : ""}>Adam (adam.flashproxy.io:8080)</option>
            </select>
          </div>
          <div class="form-field"><label>Quốc gia (VN / US / ANY)</label><input id="pFpCC" value="${FMT.esc(fp.country || "VN")}" /></div>
          <div class="form-field"><label>Giữ 1 IP Sticky (phút)</label><input id="pFpHold" type="number" min="1" max="180" value="${fp.hold_minutes || 30}" /></div>
        </div>
        <div class="toggle-row">
          <label class="chk-pill"><input type="checkbox" id="pFpOn" ${fp.enabled ? "checked" : ""} /> Kích hoạt FlashProxy</label>
          <label class="chk-pill"><input type="checkbox" id="pFpRotRelog" ${fp.rotate_on_relog ? "checked" : ""} /> Tự xoay IP mới khi Relog / rớt mạng</label>
          <label class="chk-pill"><input type="checkbox" id="pFpFailClosed" ${fp.fail_closed !== false ? "checked" : ""} /> 🛡 Fail-Closed (cấm rơi về IP thật nếu lỗi key)</label>
        </div>
        <div id="flashTestResult"></div>
      </div>

      <div class="pro-card">
        <div class="pro-card-hdr">
          <span class="pro-card-title">🌐 Kho Proxy Tĩnh HTTP / SOCKS5 (<span id="pStaticCount">${proxies.length}</span>)</span>
          <div style="display:flex;gap:6px">
            <button class="btn btn-sm" onclick="TAB_PROXIES.checkAll()">🩺 Kiểm Tra Sống/Chết</button>
            <button class="btn btn-sm" onclick="API.deleteProxies({only_die:true}).then(r=>FMT.toast('Đã xóa '+r.deleted+' proxy die','info'))">🧹 Xóa Die</button>
            <button class="btn btn-sm btn-danger" onclick="API.deleteProxies({all:true}).then(()=>FMT.toast('Đã xóa sạch kho proxy','info'))">🗑 Xóa Hết</button>
          </div>
        </div>
        <div class="form-grid" style="margin-bottom:10px">
          <div class="form-field" style="grid-column:span 2">
            <label>Nhập proxy tĩnh (mỗi dòng 1 proxy: <code>ip:port:user:pass</code>, <code>socks5://user:pass@ip:port</code>...)</label>
            <textarea id="pStaticTxt" rows="3" placeholder="103.x.x.x:8080:user:pass&#10;socks5://user:pass@45.x.x.x:1080"></textarea>
          </div>
          <div class="form-field">
            <label>Loại mặc định</label>
            <select id="pStaticType"><option value="http">HTTP</option><option value="socks5">SOCKS5</option></select>
            <button class="btn btn-primary" style="margin-top:6px" onclick="TAB_PROXIES.importStatic()">+ Thêm Vào Kho</button>
          </div>
        </div>
        <div class="table-wrap">
          <table class="data-table">
            <thead><tr><th>Loại</th><th>Địa chỉ</th><th>User</th><th>Trạng thái</th><th>Ping</th><th>Xóa</th></tr></thead>
            <tbody id="pStaticTbody">${rowsHtml}</tbody>
          </table>
        </div>
      </div>`;
  },

  readFlashForm() {
    return {
      enabled: document.getElementById("pFpOn").checked,
      key: document.getElementById("pFpKey").value.trim(),
      package: document.getElementById("pFpPkg").value,
      country: document.getElementById("pFpCC").value.trim().toUpperCase() || "VN",
      hold_minutes: parseInt(document.getElementById("pFpHold").value, 10) || 30,
      rotate_on_relog: document.getElementById("pFpRotRelog").checked,
      fail_closed: document.getElementById("pFpFailClosed").checked
    };
  },

  async saveFlash() {
    const ok = await APP_STATE.saveSettingsPatch({
      default_proxy_mode: document.getElementById("pDefMode").value,
      flash_proxy: this.readFlashForm()
    });
    if (ok) { APP_STATE.dirtyTabs.proxies = false; this._mounted = false; this.render(true); }
  },

  async testFlash() {
    const box = document.getElementById("flashTestResult");
    box.innerHTML = `<div class="result-box">Đang gọi FlashProxy kiểm tra IP công khai...</div>`;
    try {
      const r = await API.testFlashProxy(this.readFlashForm());
      if (r.ok) {
        box.innerHTML = `<div class="result-box ok">✅ LIVE · IP: <strong>${FMT.esc(r.ip)}</strong> · ${FMT.esc(r.proxy_mask)} · Ping ${r.latency_ms}ms</div>`;
      } else {
        box.innerHTML = `<div class="result-box err">❌ Lỗi: ${FMT.esc(r.error || "Không kết nối được")}</div>`;
      }
    } catch (e) {
      box.innerHTML = `<div class="result-box err">❌ ${FMT.esc(e.message)}</div>`;
    }
  },

  async importStatic() {
    const txt = document.getElementById("pStaticTxt").value;
    if (!txt.trim()) return FMT.toast("Chưa nhập dòng proxy nào", "warn");
    const res = await API.importProxies(txt, document.getElementById("pStaticType").value);
    document.getElementById("pStaticTxt").value = "";
    FMT.toast(`Đã thêm ${res.added} proxy tĩnh (tổng ${res.total})`, "success");
  },

  async checkAll() {
    FMT.toast("Đang đo ping toàn bộ kho proxy tĩnh...", "info");
    try {
      const res = await API.checkProxies();
      FMT.toast(`Kiểm tra xong: ${res.live} LIVE / ${res.die} DIE`, "success");
    } catch (e) { FMT.toast(e.message, "error"); }
  }
};
