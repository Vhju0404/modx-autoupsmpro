// Các cửa sổ Modal gọn gàng: Thêm/Sửa Acc, Nhập Acc hàng loạt, Cỡ cửa sổ & EcoMode, Quản lý Server
window.MODALS = {
  open(html) {
    const bd = document.getElementById("modalBackdrop");
    const box = document.getElementById("modalBox");
    box.innerHTML = html;
    bd.classList.remove("hidden");
  },
  close() {
    document.getElementById("modalBackdrop").classList.add("hidden");
  },

  openAccountModal(existing = null) {
    const svs = APP_STATE.snapshot.servers || [];
    const acc = existing || {
      id: "", username: "", password: "", server: svs[0]?.id || "sv1", note: "",
      proxy_mode: "", proxy: "", proxy_type: "http", run_mode: "", enabled: true,
      farm_map_id: -1, farm_zone_id: -1, goback_map_id: -1, goback_zone_id: -1,
      goback_use_coords: false, goback_x: -1, goback_y: -1, target_power: 0, target_gold: 0
    };
    const svOpts = svs.map((s) => `<option value="${FMT.esc(s.id)}" ${s.id === acc.server ? "selected" : ""}>${FMT.esc(s.name)} (${FMT.esc(s.id)})</option>`).join("");
    this.open(`
      <div class="modal-header">
        <strong>${existing ? "Sửa Tài Khoản" : "Thêm Tài Khoản Mới"}</strong>
        <button class="btn btn-sm" onclick="MODALS.close()">✕</button>
      </div>
      <div class="modal-body">
        <div class="form-grid">
          <div class="form-field"><label>Tài khoản</label><input id="mAccUser" value="${FMT.esc(acc.username)}" placeholder="email / sdt / user" /></div>
          <div class="form-field"><label>Mật khẩu ${existing ? "(để trống nếu giữ cũ)" : ""}</label><input id="mAccPass" type="password" placeholder="••••••" /></div>
          <div class="form-field"><label>Máy chủ</label><select id="mAccSv">${svOpts}</select></div>
          <div class="form-field"><label>Chế độ chạy</label>
            <select id="mAccRunMode">
              <option value="" ${acc.run_mode === "" ? "selected" : ""}>Theo mặc định chung</option>
              <option value="visible" ${acc.run_mode === "visible" ? "selected" : ""}>👁 Mở tab game (.NET)</option>
              <option value="headless" ${acc.run_mode === "headless" ? "selected" : ""}>👻 Chạy ẩn Rust IOCP</option>
            </select>
          </div>
          <div class="form-field"><label>Chế độ Proxy</label>
            <select id="mAccProxyMode">
              <option value="" ${acc.proxy_mode === "" ? "selected" : ""}>Theo mặc định chung</option>
              <option value="direct" ${acc.proxy_mode === "direct" ? "selected" : ""}>Mạng nhà (Direct)</option>
              <option value="static" ${acc.proxy_mode === "static" ? "selected" : ""}>Proxy tĩnh</option>
              <option value="flash" ${acc.proxy_mode === "flash" ? "selected" : ""}>⚡ FlashProxy Xoay</option>
            </select>
          </div>
          <div class="form-field"><label>Proxy tĩnh riêng (tùy chọn)</label><input id="mAccProxy" value="${FMT.esc(acc.proxy || "")}" placeholder="ip:port:user:pass" /></div>
          <div class="form-field"><label>Map Up riêng (-1 = theo chung)</label><input id="mAccMap" type="number" value="${acc.farm_map_id}" /></div>
          <div class="form-field"><label>Khu riêng (-1 = tự chọn)</label><input id="mAccZone" type="number" value="${acc.farm_zone_id}" /></div>
          <div class="form-field"><label>Mục tiêu SM riêng (0 = chung)</label><input id="mAccTPow" type="number" value="${acc.target_power || 0}" /></div>
          <div class="form-field"><label>Mục tiêu Vàng riêng (0 = chung)</label><input id="mAccTGold" type="number" value="${acc.target_gold || 0}" /></div>
          <div class="form-field"><label>Ghi chú</label><input id="mAccNote" value="${FMT.esc(acc.note || "")}" /></div>
        </div>
      </div>
      <div class="modal-footer">
        <button class="btn" onclick="MODALS.close()">Hủy</button>
        <button class="btn btn-primary" id="mAccSaveBtn">Lưu Tài Khoản</button>
      </div>
    `);
    document.getElementById("mAccSaveBtn").onclick = async () => {
      try {
        await API.saveAccount({
          ...acc,
          username: document.getElementById("mAccUser").value.trim(),
          password: document.getElementById("mAccPass").value,
          server: document.getElementById("mAccSv").value,
          run_mode: document.getElementById("mAccRunMode").value,
          proxy_mode: document.getElementById("mAccProxyMode").value,
          proxy: document.getElementById("mAccProxy").value.trim(),
          farm_map_id: parseInt(document.getElementById("mAccMap").value, 10),
          farm_zone_id: parseInt(document.getElementById("mAccZone").value, 10),
          target_power: parseInt(document.getElementById("mAccTPow").value, 10) || 0,
          target_gold: parseInt(document.getElementById("mAccTGold").value, 10) || 0,
          note: document.getElementById("mAccNote").value.trim(),
          enabled: true
        });
        MODALS.close();
        FMT.toast("Đã lưu tài khoản!", "success");
      } catch (e) { FMT.toast(e.message, "error"); }
    };
  },

  openImportModal() {
    const svs = APP_STATE.snapshot.servers || [];
    const svOpts = svs.map((s) => `<option value="${FMT.esc(s.id)}">${FMT.esc(s.name)} (${FMT.esc(s.id)})</option>`).join("");
    this.open(`
      <div class="modal-header">
        <strong>Nhập Nhiều Tài Khoản</strong>
        <button class="btn btn-sm" onclick="MODALS.close()">✕</button>
      </div>
      <div class="modal-body">
        <div class="form-grid" style="margin-bottom:10px">
          <div class="form-field"><label>Server mặc định (nếu dòng không ghi SV)</label><select id="mImpSv">${svOpts}</select></div>
          <div class="form-field"><label>Map Up mặc định (-1 = theo cài đặt chung)</label><input id="mImpMap" type="number" value="-1" /></div>
        </div>
        <div class="form-field">
          <label>Danh sách (mỗi dòng 1 acc: <code>user|pass</code> hoặc <code>user|pass|sv1|proxy</code>)</label>
          <textarea id="mImpTxt" rows="9" placeholder="acc1@gmail.com|matkhau1|sv15&#10;acc2@gmail.com|matkhau2|super1&#10;acc3@gmail.com|matkhau3|vip2"></textarea>
        </div>
      </div>
      <div class="modal-footer">
        <button class="btn" onclick="MODALS.close()">Đóng</button>
        <button class="btn btn-primary" id="mImpGoBtn">Nhập Ngay</button>
      </div>
    `);
    document.getElementById("mImpGoBtn").onclick = async () => {
      try {
        const res = await API.importAccounts(
          document.getElementById("mImpTxt").value,
          document.getElementById("mImpSv").value,
          parseInt(document.getElementById("mImpMap").value, 10)
        );
        MODALS.close();
        FMT.toast(`Đã nhập +${res.added} mới, cập nhật ${res.updated} acc!`, "success");
      } catch (e) { FMT.toast(e.message, "error"); }
    };
  },

  openQuickSizeModal() {
    const cfg = APP_STATE.snapshot.settings || {};
    const presets = [
      [160, 110, "Siêu nhỏ (VPS 25+ tab)"],
      [220, 150, "Gọn nhẹ (16 tab)"],
      [300, 195, "Vừa mắt (9-12 tab)"],
      [380, 240, "Chuẩn MOD X"],
      [500, 320, "Rộng rãi (4-6 tab)"],
      [720, 450, "Soi chi tiết"]
    ];
    const presetBtns = presets.map(([w, h, lbl]) => `
      <button class="preset-btn ${cfg.window_width === w && cfg.window_height === h ? "active" : ""}"
        onclick="document.getElementById('mWinW').value=${w};document.getElementById('mWinH').value=${h}">
        <div class="mono"><strong>${w}×${h}</strong></div>
        <div style="font-size:10.5px;color:var(--text-dim)">${lbl}</div>
      </button>`).join("");

    this.open(`
      <div class="modal-header">
        <strong>🖥 Chỉnh Kích Thước Tab &amp; EcoMode</strong>
        <button class="btn btn-sm" onclick="MODALS.close()">✕</button>
      </div>
      <div class="modal-body">
        <div class="preset-grid">${presetBtns}</div>
        <div class="form-grid">
          <div class="form-field"><label>Rộng (120..1600 px)</label><input id="mWinW" type="number" min="120" max="1600" value="${cfg.window_width || 380}" /></div>
          <div class="form-field"><label>Cao (90..1000 px)</label><input id="mWinH" type="number" min="90" max="1000" value="${cfg.window_height || 240}" /></div>
          <div class="form-field"><label>Chế độ đồ họa (EcoMode)</label>
            <select id="mEcoMode">
              <option value="maponly" ${cfg.eco_mode === "maponly" ? "selected" : ""}>MapOnly (Siêu nhẹ · thấy quái/người)</option>
              <option value="lite" ${cfg.eco_mode === "lite" ? "selected" : ""}>Lite (Tắt hiệu ứng thừa)</option>
              <option value="full" ${cfg.eco_mode === "full" ? "selected" : ""}>Full (Đồ họa đầy đủ)</option>
              <option value="blackout" ${cfg.eco_mode === "blackout" ? "selected" : ""}>Blackout (Màn đen siêu tiết kiệm CPU)</option>
            </select>
          </div>
          <div class="form-field"><label>Giới hạn FPS (8..60)</label><input id="mFpsLim" type="number" min="8" max="60" value="${cfg.fps_limit || 20}" /></div>
        </div>
        <div class="toggle-row">
          <label class="chk-pill"><input type="checkbox" id="mAutoArr" ${cfg.auto_arrange_windows ? "checked" : ""} /> Tự động xếp lưới khi mở/đổi cỡ tab</label>
        </div>
      </div>
      <div class="modal-footer">
        <button class="btn" onclick="MODALS.close()">Đóng</button>
        <button class="btn btn-primary" id="mSizeApplyBtn">Áp Dụng Ngay</button>
      </div>
    `);
    document.getElementById("mSizeApplyBtn").onclick = async () => {
      const ok = await APP_STATE.saveSettingsPatch({
        window_width: parseInt(document.getElementById("mWinW").value, 10) || 380,
        window_height: parseInt(document.getElementById("mWinH").value, 10) || 240,
        eco_mode: document.getElementById("mEcoMode").value,
        black_screen: document.getElementById("mEcoMode").value === "blackout",
        fps_limit: parseInt(document.getElementById("mFpsLim").value, 10) || 20,
        auto_arrange_windows: document.getElementById("mAutoArr").checked
      });
      if (ok) MODALS.close();
    };
  },

  openServersModal() {
    const svs = (APP_STATE.snapshot.servers || []).map((s) => ({ ...s }));
    const renderRows = () => svs.map((s, idx) => `
      <tr>
        <td class="mono">${FMT.esc(s.id)}</td>
        <td>${FMT.esc(s.name)}</td>
        <td class="mono">${FMT.esc(s.host)}:${s.port}</td>
        <td><button class="btn-xs danger" onclick="MODALS._delSv(${idx})">✕</button></td>
      </tr>`).join("");

    this._svDraft = svs;
    this._delSv = (idx) => {
      this._svDraft.splice(idx, 1);
      const tb = document.getElementById("mSvBody");
      if (tb) tb.innerHTML = renderRows();
    };

    this.open(`
      <div class="modal-header">
        <strong>🌐 Danh Sách Máy Chủ (21 Cụm TeaMobi + Tùy Chỉnh)</strong>
        <button class="btn btn-sm" onclick="MODALS.close()">✕</button>
      </div>
      <div class="modal-body">
        <div class="form-grid" style="margin-bottom:10px">
          <div class="form-field"><label>Mã SV</label><input id="mSvId" placeholder="custom1" /></div>
          <div class="form-field"><label>Tên hiển thị</label><input id="mSvName" placeholder="Server Riêng" /></div>
          <div class="form-field"><label>Host / IP</label><input id="mSvHost" placeholder="127.0.0.1" /></div>
          <div class="form-field"><label>Port</label><input id="mSvPort" type="number" value="14445" /></div>
        </div>
        <div style="display:flex;gap:6px;margin-bottom:10px">
          <button class="btn btn-sm btn-primary" id="mSvAddBtn">+ Thêm Server</button>
          <button class="btn btn-sm" id="mSvResetBtn">↺ Khôi Phục Đủ 21 SV Mặc Định</button>
        </div>
        <div style="max-height:260px;overflow-y:auto;border:1px solid var(--border);border-radius:6px">
          <table class="data-table">
            <thead><tr><th>ID</th><th>Tên</th><th>Host:Port</th><th></th></tr></thead>
            <tbody id="mSvBody">${renderRows()}</tbody>
          </table>
        </div>
      </div>
      <div class="modal-footer">
        <button class="btn" onclick="MODALS.close()">Đóng</button>
        <button class="btn btn-primary" id="mSvSaveBtn">💾 Lưu Danh Sách Server</button>
      </div>
    `);

    document.getElementById("mSvAddBtn").onclick = () => {
      const id = document.getElementById("mSvId").value.trim().toLowerCase();
      const name = document.getElementById("mSvName").value.trim() || id;
      const host = document.getElementById("mSvHost").value.trim();
      const port = parseInt(document.getElementById("mSvPort").value, 10) || 14445;
      if (!id || !host) return FMT.toast("Nhập đủ Mã SV và Host/IP", "warn");
      const exist = this._svDraft.findIndex((x) => x.id.toLowerCase() === id);
      if (exist >= 0) this._svDraft[exist] = { id, name, host, port };
      else this._svDraft.push({ id, name, host, port });
      document.getElementById("mSvId").value = "";
      document.getElementById("mSvName").value = "";
      document.getElementById("mSvHost").value = "";
      const tb = document.getElementById("mSvBody");
      if (tb) tb.innerHTML = renderRows();
    };
    document.getElementById("mSvResetBtn").onclick = async () => {
      try {
        await API.saveServers([]);
        MODALS.close();
        FMT.toast("Đã khôi phục đủ 21 máy chủ TeaMobi!", "success");
      } catch (e) { FMT.toast(e.message, "error"); }
    };
    document.getElementById("mSvSaveBtn").onclick = async () => {
      try {
        await API.saveServers(this._svDraft);
        MODALS.close();
        FMT.toast(`Đã lưu ${this._svDraft.length} máy chủ!`, "success");
      } catch (e) { FMT.toast(e.message, "error"); }
    };
  },

  openAccountZoneModal(acc) {
    const cfg = APP_STATE.snapshot.settings || {};
    const curMap = acc.farm_map_id >= 0 ? acc.farm_map_id : cfg.farm_map_id;
    const mapOpts = `<option value="-1" ${acc.farm_map_id < 0 ? "selected" : ""}>Theo Map chung (M${cfg.farm_map_id ?? 29})</option>` +
      NRO_CATALOG.maps.map((g) =>
        `<optgroup label="${FMT.esc(g.group)}">${g.items.map(([id, nm]) =>
          `<option value="${id}" ${acc.farm_map_id === id ? "selected" : ""}>[${id}] ${FMT.esc(nm)}</option>`).join("")}</optgroup>`
      ).join("");
    const quickZones = [-1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14].map((z) =>
      `<button type="button" class="btn-xs ${acc.farm_zone_id === z ? "ok" : ""}" onclick="document.getElementById('mQzZone').value=${z}">${z < 0 ? "Auto" : "K" + z}</button>`
    ).join("");

    this.open(`
      <div class="modal-header">
        <strong>🗺 Chọn Nhanh Map &amp; Khu — ${FMT.esc(acc.username)}</strong>
        <button class="btn btn-sm" onclick="MODALS.close()">✕</button>
      </div>
      <div class="modal-body">
        <div class="form-grid" style="margin-bottom:10px">
          <div class="form-field"><label>Chọn Map Up riêng</label>
            <select id="mQzMapSel" onchange="document.getElementById('mQzMap').value=this.value">${mapOpts}</select>
          </div>
          <div class="form-field"><label>Hoặc nhập ID Map (-1 = theo chung M${curMap})</label>
            <input id="mQzMap" type="number" min="-1" max="250" value="${acc.farm_map_id}" />
          </div>
          <div class="form-field"><label>Khu Up (-1 = tự chọn/tách khu; 0..99 = cố định)</label>
            <input id="mQzZone" type="number" min="-1" max="99" value="${acc.farm_zone_id}" />
          </div>
        </div>
        <div style="display:flex;gap:5px;flex-wrap:wrap;margin-top:4px">${quickZones}</div>
      </div>
      <div class="modal-footer">
        <button class="btn" onclick="MODALS.close()">Hủy</button>
        <button class="btn btn-primary" id="mQzSaveBtn">💾 Áp Dụng Ngay</button>
      </div>
    `);
    document.getElementById("mQzSaveBtn").onclick = async () => {
      try {
        const m = parseInt(document.getElementById("mQzMap").value, 10);
        const z = parseInt(document.getElementById("mQzZone").value, 10);
        const nextMap = Number.isFinite(m) ? m : -1;
        const nextZone = Number.isFinite(z) ? z : -1;
        const mapChanged = nextMap !== acc.farm_map_id;
        await API.saveAccount({
          ...acc,
          password: "",
          farm_map_id: nextMap,
          farm_zone_id: nextZone,
          goback_map_id: mapChanged ? -1 : acc.goback_map_id,
          goback_use_coords: mapChanged ? false : acc.goback_use_coords,
          goback_zone_id: acc.goback_zone_id >= 0 ? nextZone : acc.goback_zone_id
        });
        MODALS.close();
        FMT.toast(`Đã đổi ${acc.username} → ${m >= 0 ? "M" + m : "Map chung"} · ${z >= 0 ? "K" + z : "Khu Auto"}!`, "success");
      } catch (e) { FMT.toast(e.message, "error"); }
    };
  },

  openSpreadZonesModal() {
    const selCount = APP_STATE.selectedIds.size;
    const totalCount = (APP_STATE.snapshot.accounts || []).length;
    this.open(`
      <div class="modal-header">
        <strong>🔀 Chia Khu Đều Cho Dàn Acc</strong>
        <button class="btn btn-sm" onclick="MODALS.close()">✕</button>
      </div>
      <div class="modal-body">
        <p class="text-dim" style="margin-top:0;font-size:12px">
          Phạm vi: <strong>${selCount > 0 ? `${selCount} acc đang tick chọn` : `Toàn bộ ${totalCount} acc`}</strong> (chia riêng theo từng cụm SV + Map để không acc nào đụng khu nhau).
        </p>
        <div class="form-grid">
          <div class="form-field"><label>Bắt đầu từ Khu (vd 0 hoặc 1)</label><input id="mSpStart" type="number" min="0" max="90" value="1" /></div>
          <div class="form-field"><label>Bước nhảy giữa các acc</label><input id="mSpStep" type="number" min="1" max="10" value="1" /></div>
        </div>
      </div>
      <div class="modal-footer" style="justify-content:space-between">
        <button class="btn" id="mSpAutoBtn">↺ Trả Hết Về Tự Tách (KAuto)</button>
        <div style="display:flex;gap:6px">
          <button class="btn" onclick="MODALS.close()">Đóng</button>
          <button class="btn btn-primary" id="mSpGoBtn">🔀 Chia Khu Ngay</button>
        </div>
      </div>
    `);
    const ids = Array.from(APP_STATE.selectedIds);
    document.getElementById("mSpGoBtn").onclick = async () => {
      try {
        const start_zone = parseInt(document.getElementById("mSpStart").value, 10) || 0;
        const step = parseInt(document.getElementById("mSpStep").value, 10) || 1;
        const r = await API.hotAction("all", "spread_zones", { ids, start_zone, step, reset_auto: false });
        MODALS.close();
        FMT.toast(`Đã chia khu đều cho ${r.updated} acc từ K${start_zone}!`, "success");
      } catch (e) { FMT.toast(e.message, "error"); }
    };
    document.getElementById("mSpAutoBtn").onclick = async () => {
      try {
        const r = await API.hotAction("all", "spread_zones", { ids, reset_auto: true });
        MODALS.close();
        FMT.toast(`Đã chuyển ${r.updated} acc về Tự động tách khu!`, "success");
      } catch (e) { FMT.toast(e.message, "error"); }
    };
  }
};
