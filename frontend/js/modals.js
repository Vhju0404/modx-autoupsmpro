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
    const cfg = APP_STATE.snapshot.settings || {};
    const commonMap = cfg.farm_map_id ?? 29;
    const acc = existing || {
      id: "", username: "", password: "", server: svs[0]?.id || "sv1", note: "",
      proxy_mode: "", proxy: "", proxy_type: "http", run_mode: "", enabled: true,
      farm_map_id: -1, farm_zone_id: -1, goback_map_id: -1, goback_zone_id: -1,
      goback_use_coords: false, goback_x: -1, goback_y: -1, target_power: 0, target_gold: 0
    };
    const svOpts = svs.map((s) => `<option value="${FMT.esc(s.id)}" ${s.id === acc.server ? "selected" : ""}>${FMT.esc(s.name)} (${FMT.esc(s.id)})</option>`).join("");
    const accMapOpts = NRO_CATALOG.renderMapOptions(acc.farm_map_id, { includeCommon: true, commonMapId: commonMap });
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
              <option value="visible" ${acc.run_mode === "visible" ? "selected" : ""}>👁 Mở tab game (Pure Rust)</option>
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
          <div class="form-field"><label>Map Up riêng (theo tên rõ ràng)</label>
            <select id="mAccMapSel" onchange="document.getElementById('mAccMap').value=this.value">${accMapOpts}</select>
          </div>
          <div class="form-field"><label>ID Map riêng (-1 = theo chung)</label>
            <input id="mAccMap" type="number" min="-1" max="250" value="${acc.farm_map_id}" oninput="document.getElementById('mAccMapSel').value=this.value" />
          </div>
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
    const commonMap = (APP_STATE.snapshot.settings || {}).farm_map_id ?? 29;
    const svOpts = svs.map((s) => `<option value="${FMT.esc(s.id)}">${FMT.esc(s.name)} (${FMT.esc(s.id)})</option>`).join("");
    const mapOpts = NRO_CATALOG.renderMapOptions(-1, { includeCommon: true, commonMapId: commonMap });
    this.open(`
      <div class="modal-header">
        <strong>Nhập Nhiều Tài Khoản</strong>
        <button class="btn btn-sm" onclick="MODALS.close()">✕</button>
      </div>
      <div class="modal-body">
        <div class="form-grid" style="margin-bottom:10px">
          <div class="form-field"><label>Server mặc định (nếu dòng không ghi SV)</label><select id="mImpSv">${svOpts}</select></div>
          <div class="form-field"><label>Map Up mặc định (nếu dòng không ghi cột 5)</label><select id="mImpMap">${mapOpts}</select></div>
        </div>
        <div class="form-field">
          <label>Danh sách (mỗi dòng 1 acc: <code>user|pass</code> hoặc <code>user|pass|sv|proxy|mapId</code>)</label>
          <textarea id="mImpTxt" rows="9" placeholder="acc1@gmail.com|matkhau1|super3||155&#10;acc2@gmail.com|matkhau2|super3||29&#10;acc3@gmail.com|matkhau3|sv15"></textarea>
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

  openAccountZoneModal(acc, displayLabel = "") {
    const cfg = APP_STATE.snapshot.settings || {};
    const commonMap = cfg.farm_map_id ?? 29;
    const label = displayLabel || acc.username;
    const mapOpts = NRO_CATALOG.renderMapOptions(acc.farm_map_id, { includeCommon: true, commonMapId: commonMap });
    const quickZones = [-1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14].map((z) =>
      `<button type="button" class="btn-xs ${acc.farm_zone_id === z ? "ok" : ""}" onclick="document.getElementById('mQzZone').value=${z}">${z < 0 ? "Auto" : "K" + z}</button>`
    ).join("");
    const curHint = acc.farm_map_id >= 0
      ? NRO_CATALOG.mapLabel(acc.farm_map_id)
      : `Theo Map chung — ${NRO_CATALOG.mapLabel(commonMap)}`;

    this.open(`
      <div class="modal-header">
        <strong>🗺 Chọn Nhanh Map &amp; Khu — ${FMT.esc(label)}</strong>
        <button class="btn btn-sm" onclick="MODALS.close()">✕</button>
      </div>
      <div class="modal-body">
        <div class="form-field" style="margin-bottom:8px">
          <label>🔍 Tìm nhanh Map theo tên hoặc ID</label>
          <input id="mQzSearch" type="text" placeholder="Gõ tên map (vd: ngục tù, nam kame, rừng dương xỉ, 155...)" />
        </div>
        <div class="form-grid" style="margin-bottom:10px">
          <div class="form-field"><label>Chọn Map Up riêng</label>
            <select id="mQzMapSel">${mapOpts}</select>
          </div>
          <div class="form-field"><label>Hoặc nhập ID Map (-1 = theo chung)</label>
            <input id="mQzMap" type="number" min="-1" max="250" value="${acc.farm_map_id}" />
            <div id="mQzMapHint" class="text-dim" style="font-size:11px;margin-top:3px">→ ${FMT.esc(curHint)}</div>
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
    const updateHint = (val) => {
      const h = document.getElementById("mQzMapHint");
      if (!h) return;
      h.textContent = "→ " + (val >= 0 ? NRO_CATALOG.mapLabel(val) : `Theo Map chung — ${NRO_CATALOG.mapLabel(commonMap)}`);
    };
    document.getElementById("mQzSearch").oninput = (e) => {
      const sel = document.getElementById("mQzMapSel");
      const cur = parseInt(document.getElementById("mQzMap").value, 10);
      if (sel) sel.innerHTML = NRO_CATALOG.renderMapOptions(Number.isFinite(cur) ? cur : -1, { includeCommon: true, commonMapId: commonMap, query: e.target.value });
    };
    document.getElementById("mQzMapSel").onchange = (e) => {
      const v = parseInt(e.target.value, 10);
      if (!Number.isFinite(v)) return;
      document.getElementById("mQzMap").value = v;
      updateHint(v);
    };
    document.getElementById("mQzMap").oninput = (e) => {
      const v = parseInt(e.target.value, 10);
      if (!Number.isFinite(v)) return;
      const sel = document.getElementById("mQzMapSel");
      if (sel) sel.value = String(v);
      updateHint(v);
    };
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
        const mTxt = nextMap >= 0 ? NRO_CATALOG.mapLabel(nextMap) : "Map chung";
        FMT.toast(`Đã đổi ${label} → ${mTxt} · ${nextZone >= 0 ? "K" + nextZone : "Khu Auto"}!`, "success");
      } catch (e) { FMT.toast(e.message, "error"); }
    };
  },

  openBulkMapModal() {
    const accounts = APP_STATE.snapshot.accounts || [];
    const cfg = APP_STATE.snapshot.settings || {};
    const commonMap = cfg.farm_map_id ?? 29;
    const selIds = Array.from(APP_STATE.selectedIds);
    const targetRows = selIds.length > 0 ? accounts.filter((r) => APP_STATE.selectedIds.has(r.account.id)) : accounts;
    const pickedMaps = [];

    const renderMapChips = (query = "") => {
      const q = NRO_CATALOG.foldVi(query);
      return NRO_CATALOG.maps.map((g) => {
        const grpFold = NRO_CATALOG.foldVi(g.group);
        const direct = g.items.filter(([id, nm]) =>
          !q || String(id).includes(q) || NRO_CATALOG.foldVi(nm).includes(q)
        );
        const items = direct.length ? direct : (q && grpFold.includes(q) ? g.items : []);
        if (!items.length) return "";
        return `<div class="skill-planet-group" style="margin-bottom:6px">
          <div class="skill-planet-title">${FMT.esc(g.group)}</div>
          <div class="skill-chip-grid">${items.map(([id, nm]) => {
            const idx = pickedMaps.indexOf(id);
            return `<button type="button" class="skill-chip ${idx >= 0 ? "active" : ""}" data-mid="${id}">${idx >= 0 ? `#${idx + 1} ` : ""}${FMT.esc(nm)} (${id})</button>`;
          }).join("")}</div>
        </div>`;
      }).join("") || `<div class="text-dim" style="padding:8px">Không có map nào khớp "${FMT.esc(query)}"</div>`;
    };

    const renderPreview = () => {
      const box = document.getElementById("mBmPreview");
      if (!box) return;
      if (!pickedMaps.length) {
        box.innerHTML = `<span class="text-dim">Chưa chọn map nào — bấm vào tên map bên trên để rải xoay vòng (mỗi acc 1 map).</span>`;
        return;
      }
      const lines = targetRows.slice(0, 8).map((r, idx) => {
        const mid = pickedMaps[idx % pickedMaps.length];
        return `<span class="badge badge-live" style="margin:2px">${FMT.esc(r.display_label)} → ${FMT.esc(NRO_CATALOG.mapLabel(mid))}</span>`;
      });
      if (targetRows.length > 8) lines.push(`<span class="text-dim">...+${targetRows.length - 8} acc khác</span>`);
      box.innerHTML = lines.join(" ");
    };

    const singleOpts = NRO_CATALOG.renderMapOptions(commonMap);
    this.open(`
      <div class="modal-header">
        <strong>🗺 Gán / Rải Map Cho Nhiều Tài Khoản</strong>
        <button class="btn btn-sm" onclick="MODALS.close()">✕</button>
      </div>
      <div class="modal-body">
        <p class="text-dim" style="margin-top:0;font-size:12px">
          Phạm vi: <strong>${selIds.length > 0 ? `${selIds.length} acc đang tick chọn` : `Toàn bộ ${accounts.length} acc`}</strong>.
          Chọn chế độ gán 1 map chung cho cả nhóm hoặc tick nhiều map để rải mỗi acc 1 map.
        </p>
        <div style="display:flex;gap:6px;margin-bottom:10px">
          <button type="button" class="btn btn-sm btn-primary" id="mBmTabSingle">📍 Gán 1 Map Chung</button>
          <button type="button" class="btn btn-sm" id="mBmTabSpread">🔀 Rải Mỗi Acc 1 Map</button>
        </div>
        <div id="mBmSinglePane">
          <div class="form-field" style="margin-bottom:6px">
            <label>🔍 Tìm nhanh tên Map</label>
            <input id="mBmSingleSearch" type="text" placeholder="vd: ngục tù, nam kame, thung lũng..." />
          </div>
          <div class="form-field">
            <label>Chọn Map áp dụng cho nhóm acc</label>
            <select id="mBmSingleSel">${singleOpts}</select>
          </div>
        </div>
        <div id="mBmSpreadPane" class="hidden">
          <div style="display:flex;gap:6px;margin-bottom:6px">
            <input id="mBmSpreadSearch" type="text" placeholder="🔍 Lọc tên map để tick nhanh..." style="flex:1" />
            <button type="button" class="btn btn-sm" id="mBmClearPicked">Xóa chọn (0)</button>
          </div>
          <div id="mBmChipBox" style="max-height:200px;overflow-y:auto;border:1px solid var(--border);border-radius:6px;padding:6px">${renderMapChips()}</div>
          <div id="mBmPreview" style="margin-top:8px;font-size:11.5px;display:flex;flex-wrap:wrap;gap:3px"></div>
        </div>
        <div class="toggle-row" style="margin-top:10px">
          <label class="chk-pill"><input type="checkbox" id="mBmResetGb" checked /> Xóa Goback cũ để acc chạy ngay sang map mới</label>
        </div>
      </div>
      <div class="modal-footer" style="justify-content:space-between">
        <button class="btn" id="mBmResetCommonBtn">↺ Trả Về Map Chung</button>
        <div style="display:flex;gap:6px">
          <button class="btn" onclick="MODALS.close()">Đóng</button>
          <button class="btn btn-primary" id="mBmApplyBtn">🗺 Áp Dụng Ngay</button>
        </div>
      </div>
    `);

    let mode = "single";
    const switchMode = (next) => {
      mode = next;
      document.getElementById("mBmSinglePane").classList.toggle("hidden", mode !== "single");
      document.getElementById("mBmSpreadPane").classList.toggle("hidden", mode !== "spread");
      document.getElementById("mBmTabSingle").classList.toggle("btn-primary", mode === "single");
      document.getElementById("mBmTabSpread").classList.toggle("btn-primary", mode === "spread");
      if (mode === "spread") renderPreview();
    };
    document.getElementById("mBmTabSingle").onclick = () => switchMode("single");
    document.getElementById("mBmTabSpread").onclick = () => switchMode("spread");

    document.getElementById("mBmSingleSearch").oninput = (e) => {
      const sel = document.getElementById("mBmSingleSel");
      const cur = parseInt(sel.value, 10);
      sel.innerHTML = NRO_CATALOG.renderMapOptions(Number.isFinite(cur) ? cur : commonMap, { query: e.target.value });
    };

    const rebindChips = () => {
      const box = document.getElementById("mBmChipBox");
      box.innerHTML = renderMapChips(document.getElementById("mBmSpreadSearch").value);
      box.querySelectorAll("button[data-mid]").forEach((btn) => {
        btn.onclick = () => {
          const mid = parseInt(btn.getAttribute("data-mid"), 10);
          const idx = pickedMaps.indexOf(mid);
          if (idx >= 0) pickedMaps.splice(idx, 1);
          else pickedMaps.push(mid);
          document.getElementById("mBmClearPicked").textContent = `Xóa chọn (${pickedMaps.length})`;
          rebindChips();
          renderPreview();
        };
      });
    };
    document.getElementById("mBmSpreadSearch").oninput = rebindChips;
    document.getElementById("mBmClearPicked").onclick = () => {
      pickedMaps.length = 0;
      document.getElementById("mBmClearPicked").textContent = "Xóa chọn (0)";
      rebindChips();
      renderPreview();
    };
    rebindChips();

    document.getElementById("mBmResetCommonBtn").onclick = async () => {
      try {
        const reset_goback = document.getElementById("mBmResetGb").checked;
        const r = await API.hotAction("all", "spread_maps", { ids: selIds, map_ids: [], reset_common: true, reset_goback });
        MODALS.close();
        FMT.toast(`Đã trả ${r.updated} acc về theo Map chung!`, "success");
      } catch (e) { FMT.toast(e.message, "error"); }
    };
    document.getElementById("mBmApplyBtn").onclick = async () => {
      try {
        const reset_goback = document.getElementById("mBmResetGb").checked;
        const map_ids = mode === "single"
          ? [parseInt(document.getElementById("mBmSingleSel").value, 10)]
          : pickedMaps.slice();
        if (!map_ids.length || map_ids.some((x) => !Number.isFinite(x) || x < 0))
          return FMT.toast("Hãy chọn ít nhất 1 map hợp lệ", "warn");
        const r = await API.hotAction("all", "spread_maps", { ids: selIds, map_ids, reset_common: false, reset_goback });
        MODALS.close();
        const msg = map_ids.length === 1
          ? `Đã gán ${NRO_CATALOG.mapLabel(map_ids[0])} cho ${r.updated} acc!`
          : `Đã rải ${map_ids.length} map cho ${r.updated} acc!`;
        FMT.toast(msg, "success");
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
