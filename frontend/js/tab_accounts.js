// Tab 1: Quản lý danh sách Tài khoản, KPI dàn acc & nút điều khiển live
window.TAB_ACCOUNTS = {
  render() {
    const el = document.getElementById("tab-accounts");
    if (!el) return;
    const { accounts = [], summary = {}, settings = {} } = APP_STATE.snapshot;

    const kpiHtml = `
      <div class="kpi-strip">
        <div class="kpi-card">
          <div class="kpi-label">Đang Chạy</div>
          <div class="kpi-value text-green">${summary.running_count || 0} / ${summary.total_accounts || 0}</div>
          <div class="kpi-sub">👁 ${summary.visible_count || 0} hiện · 👻 ${summary.headless_count || 0} ẩn</div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Tổng Tốc Độ SM/h</div>
          <div class="kpi-value text-gold">${FMT.num(summary.total_power_per_hour)}/h</div>
          <div class="kpi-sub">Đã lên: +${FMT.num(summary.total_gained_power)} SM</div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Tổng Tốc Độ Vàng/h</div>
          <div class="kpi-value text-sky">${FMT.num(summary.total_gold_per_hour)}/h</div>
          <div class="kpi-sub">Đã kiếm: +${FMT.num(summary.total_gained_gold)} vàng</div>
        </div>
        <div class="kpi-card">
          <div class="kpi-label">Đồ Hiếm &amp; Boss Radar</div>
          <div class="kpi-value">${summary.total_loot_skh || 0} SKH · ${summary.total_loot_star || 0} ★</div>
          <div class="kpi-sub">Boss né: ${summary.active_boss_zones || 0} khu · RAM ${summary.total_ram_mb || 0} MB</div>
        </div>
      </div>`;

    const toolbar = `
      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;margin-bottom:10px;flex-wrap:wrap">
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          <button class="btn btn-sm btn-primary" onclick="MODALS.openAccountModal()">+ Thêm Acc</button>
          <button class="btn btn-sm" onclick="MODALS.openImportModal()">📥 Nhập Nhiều</button>
          <button class="btn btn-sm" onclick="MODALS.openServersModal()">🌐 Server (${(APP_STATE.snapshot.servers || []).length})</button>
          <button class="btn btn-sm" onclick="TAB_ACCOUNTS.startSelected(false)">👁 Chạy Chọn</button>
          <button class="btn btn-sm" onclick="TAB_ACCOUNTS.startSelected(true)">👻 Ẩn Chọn</button>
          <button class="btn btn-sm" onclick="TAB_ACCOUNTS.stopSelected()">⏹ Dừng Chọn</button>
          <button class="btn btn-sm btn-danger" onclick="TAB_ACCOUNTS.deleteSelected()">🗑 Xóa Chọn</button>
        </div>
        <div style="display:flex;gap:6px;flex-wrap:wrap">
          <button class="btn btn-sm" onclick="MODALS.openBulkMapModal()" title="Gán 1 map chung hoặc rải mỗi acc 1 map theo tên rõ ràng">🗺 Gán / Rải Map</button>
          <button class="btn btn-sm" onclick="MODALS.openSpreadZonesModal()" title="Chia khu đều hoặc chuyển toàn bộ về tự tách khu">🔀 Chia Khu</button>
          <button class="btn btn-sm" onclick="API.hotAction('all','reset_daily_time').then(()=>FMT.toast('Đã reset đồng hồ giờ ngày toàn dàn!','success'))" title="Đặt lại đồng hồ online hôm nay về 0">⏱ Reset Giờ Ngày</button>
          <button class="btn btn-sm" onclick="API.hotAction('all','reset_stats').then(()=>FMT.toast('Đã reset đồng hồ đo toàn dàn!','success'))">↺ Reset Đo Hết</button>
          <button class="btn btn-sm" onclick="API.rotateFlashAll().then(r=>FMT.toast('Đã xoay IP FlashProxy cho '+r.rotated+' acc','success')).catch(e=>FMT.toast(e.message,'error'))">🔄 Xoay Flash Hết</button>
        </div>
      </div>`;

    const allChecked = accounts.length > 0 && accounts.every((r) => APP_STATE.selectedIds.has(r.account.id));
    const rowsHtml = accounts.map((row) => {
      const a = row.account;
      const rt = row.runtime || {};
      const st = rt.stats || {};
      const running = rt.status === "running" || rt.status === "starting";
      const checked = APP_STATE.selectedIds.has(a.id) ? "checked" : "";
      const effMap = a.farm_map_id >= 0 ? a.farm_map_id : settings.farm_map_id;
      const effMapName = NRO_CATALOG.mapNameById(effMap);
      const mapLbl = rt.map_id >= 0
        ? `<strong>${FMT.esc(rt.map_name || NRO_CATALOG.mapNameById(rt.map_id))}</strong> <span class="mono text-dim">(M${rt.map_id}·K${rt.zone_id})</span>`
        : `<span class="text-dim">Mục tiêu:</span> <strong>${FMT.esc(effMapName)}</strong> <span class="mono text-dim">(${effMap})</span>`;
      const statusCls = running ? (rt.paused ? "badge-warn" : "badge-live") : (rt.status === "error" ? "badge-die" : "");
      const modeIcon = running ? (rt.running_mode === "headless" ? "👻" : "👁") : "•";
      const proxyText = rt.active_proxy || (a.proxy_mode === "flash" ? "⚡ Flash" : (a.proxy ? "Static" : "Mạng nhà"));
      const gbInfo = a.goback_map_id >= 0
        ? `${FMT.esc(NRO_CATALOG.mapNameById(a.goback_map_id))} (${a.goback_map_id}·K${a.goback_zone_id >= 0 ? a.goback_zone_id : "Auto"})`
        : "Auto";
      const zoneTag = a.farm_zone_id >= 0 ? `🔒 K${a.farm_zone_id}` : (settings.farm_zone_id >= 0 ? `K${settings.farm_zone_id}` : "KAuto");
      const mapBtnPrefix = a.farm_map_id >= 0 ? "📍" : "🗺";
      const mapBtnTitle = a.farm_map_id >= 0
        ? `Map riêng: ${effMapName} (${effMap}) — bấm để đổi nhanh`
        : `Đang theo Map chung: ${effMapName} (${effMap}) — bấm để gán Map/Khu riêng`;
      const dailyLine = (rt.daily_limit_sec > 0 || rt.daily_online_sec > 0)
        ? `<div class="mono" style="font-size:10.5px;margin-top:2px;color:${rt.daily_limit_hit ? "var(--red)" : "var(--text-dim)"}">⏱ ${FMT.dur(rt.daily_online_sec || 0)}${rt.daily_limit_sec > 0 ? ` / ${FMT.dur(rt.daily_limit_sec)}` : ""}${rt.daily_off_at ? ` (tắt ~${rt.daily_off_at})` : ""}${rt.daily_limit_hit ? " · ĐỦ GIỜ" : ""}</div>`
        : "";

      return `
        <tr>
          <td><input type="checkbox" ${checked} onchange="TAB_ACCOUNTS.toggleSelect('${a.id}', this.checked)" /></td>
          <td>
            <div style="font-weight:600">${modeIcon} ${FMT.esc(row.display_label)}</div>
            <div class="text-muted" style="font-size:11px">${FMT.esc(row.server_name)} · ${FMT.esc(rt.char_name || a.note || "—")}</div>
          </td>
          <td>
            <div class="mono text-gold"><strong>${FMT.num(rt.power)}</strong> <span class="text-green">(+${FMT.num(st.gained_power)})</span></div>
            <div class="mono" style="font-size:11px;color:var(--text-dim)">${FMT.num(st.power_per_hour)}/h · <span class="text-green">${Number(st.mobs_per_min || 0).toFixed(0)} quái/p</span>${st.effective_cd_ms ? ` · ${st.effective_cd_ms}ms` : ""}</div>
          </td>
          <td>
            <div class="mono text-sky"><strong>${FMT.num(rt.gold)}</strong> ${rt.gold_bars ? `· ${rt.gold_bars} TV` : ""}</div>
            <div class="mono" style="font-size:11px;color:var(--text-dim)">${FMT.num(st.gold_per_hour)} v/h · ${rt.tdlt_active ? "🟢 TĐLT" : "⚪ Chay"}</div>
          </td>
          <td>
            <div style="font-size:11.5px;display:flex;align-items:center;gap:5px;flex-wrap:wrap">
              <span>${mapLbl}</span>
              <button class="btn-xs" title="${FMT.esc(mapBtnTitle)}" onclick="TAB_ACCOUNTS.quickZone('${a.id}')">${mapBtnPrefix} ${FMT.esc(effMapName)} (${effMap}) · ${zoneTag}</button>
            </div>
            <div class="text-muted mono" style="font-size:10.5px">Goback: ${gbInfo} · ${rt.ram_mb || 0}MB</div>
          </td>
          <td>
            <span class="badge ${statusCls}">${FMT.esc(rt.status_text || rt.status || "stopped")}</span>
            ${dailyLine}
            ${rt.last_error ? `<div class="text-red" style="font-size:10.5px">${FMT.esc(rt.last_error)}</div>` : ""}
          </td>
          <td>
            <div class="mono" style="font-size:11px">${FMT.esc(proxyText)}</div>
          </td>
          <td>
            <div class="action-mini-group">
              ${!running
                ? `<button class="btn-xs ok" title="Chạy hiện (Pure Rust 30 FPS)" onclick="TAB_ACCOUNTS.startOne('${a.id}',false)">👁</button>
                   <button class="btn-xs ok" title="Chạy ẩn (Rust IOCP)" onclick="TAB_ACCOUNTS.startOne('${a.id}',true)">👻</button>`
                : `${rt.running_mode === "headless"
                    ? `<button class="btn-xs ok" title="Mở cửa sổ xem 30 FPS — 0ms ngắt mạng, không out game" onclick="TAB_ACCOUNTS.openSoi('${a.id}')">👁 Hiện</button>`
                    : `<button class="btn-xs" title="Ẩn về chạy ngầm ~3MB RAM — 0ms ngắt mạng, không out game" onclick="TAB_ACCOUNTS.switchMode('${a.id}',true)">👻 Ẩn</button>`}
                   <button class="btn-xs" title="Lấy tọa độ Goback hiện tại" onclick="API.hotAction('${a.id}','capture_goback').then(()=>FMT.toast('Đã lấy vị trí Goback!','success')).catch(e=>FMT.toast(e.message,'error'))">📍</button>
                   <button class="btn-xs" title="Reset đồng hồ đo" onclick="API.hotAction('${a.id}','reset_stats').then(()=>FMT.toast('Đã reset thống kê','success'))">↺</button>
                   <button class="btn-xs" title="${rt.paused ? "Tiếp tục" : "Tạm dừng"}" onclick="API.hotAction('${a.id}','${rt.paused ? "resume" : "pause"}')">${rt.paused ? "▶" : "⏸"}</button>
                   <button class="btn-xs danger" title="Dừng" onclick="API.stopAccounts({ids:['${a.id}']})">⏹</button>`}
              <button class="btn-xs" title="Xem chi tiết Thông Tin Úp của acc này" onclick="window.openAccountStats('${a.id}')">📊</button>
              <button class="btn-xs" title="Reset đồng hồ giờ online ngày của acc này" onclick="API.hotAction('${a.id}','reset_daily_time').then(()=>FMT.toast('Đã reset giờ ngày!','success'))">⏱</button>
              <button class="btn-xs" title="Xoay IP FlashProxy mới (0s cooldown)" onclick="API.rotateFlashAccount('${a.id}').then(r=>FMT.toast('IP mới: '+r.proxy,'success')).catch(e=>FMT.toast(e.message,'error'))">🔄</button>
              <button class="btn-xs" title="Sửa tài khoản" onclick="TAB_ACCOUNTS.editOne('${a.id}')">✎</button>
            </div>
          </td>
        </tr>`;
    }).join("");

    el.innerHTML = `
      ${kpiHtml}
      ${toolbar}
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th style="width:28px"><input type="checkbox" ${allChecked ? "checked" : ""} onchange="TAB_ACCOUNTS.toggleAll(this.checked)" /></th>
              <th>Tài Khoản / SV</th>
              <th>Sức Mạnh &amp; SM/h</th>
              <th>Vàng &amp; TĐLT</th>
              <th>Bản Đồ / Goback</th>
              <th>Trạng Thái</th>
              <th>Proxy / Flash</th>
              <th>Thao Tác</th>
            </tr>
          </thead>
          <tbody>
            ${rowsHtml || `<tr><td colspan="8" style="text-align:center;padding:28px;color:var(--text-muted)">Chưa có tài khoản nào. Bấm <strong>+ Thêm Acc</strong> hoặc <strong>📥 Nhập Nhiều</strong> để bắt đầu.</td></tr>`}
          </tbody>
        </table>
      </div>`;
  },

  toggleSelect(id, on) {
    if (on) APP_STATE.selectedIds.add(id);
    else APP_STATE.selectedIds.delete(id);
  },
  toggleAll(on) {
    APP_STATE.selectedIds.clear();
    if (on) (APP_STATE.snapshot.accounts || []).forEach((r) => APP_STATE.selectedIds.add(r.account.id));
    this.render();
  },
  editOne(id) {
    const row = (APP_STATE.snapshot.accounts || []).find((r) => r.account.id === id);
    if (row) MODALS.openAccountModal(row.account);
  },
  quickZone(id) {
    const row = (APP_STATE.snapshot.accounts || []).find((r) => r.account.id === id);
    if (row) MODALS.openAccountZoneModal(row.account, row.display_label);
  },
  async startOne(id, headless) {
    try { await API.startAccounts({ ids: [id], headless }); }
    catch (e) { FMT.toast(e.message, "error"); }
  },
  async switchMode(id, toHeadless) {
    try { await API.switchMode(id, toHeadless); FMT.toast(toHeadless ? "Đã ẩn về chạy ngầm Rust (0ms ngắt mạng)" : "Đã mở cửa sổ game 30 FPS (0ms ngắt mạng)", "success"); }
    catch (e) { FMT.toast(e.message, "error"); }
  },
  async openSoi(id) {
    try { await API.openSoi(id); FMT.toast("Đang mở cửa sổ game 30 FPS (0ms ngắt mạng)...", "success"); }
    catch (e) { FMT.toast(e.message, "error"); }
  },
  async startSelected(headless) {
    const ids = Array.from(APP_STATE.selectedIds);
    if (!ids.length) return FMT.toast("Hãy tick chọn ít nhất 1 tài khoản", "warn");
    try { await API.startAccounts({ ids, headless }); }
    catch (e) { FMT.toast(e.message, "error"); }
  },
  async stopSelected() {
    const ids = Array.from(APP_STATE.selectedIds);
    if (!ids.length) return FMT.toast("Hãy tick chọn tài khoản cần dừng", "warn");
    await API.stopAccounts({ ids });
  },
  async deleteSelected() {
    const ids = Array.from(APP_STATE.selectedIds);
    if (!ids.length) return FMT.toast("Hãy tick chọn tài khoản cần xóa", "warn");
    if (!confirm(`Xóa ${ids.length} tài khoản đã chọn?`)) return;
    await API.deleteAccounts(ids);
    APP_STATE.selectedIds.clear();
  }
};
