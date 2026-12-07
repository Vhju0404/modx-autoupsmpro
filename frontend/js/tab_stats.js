// Tab 4: Thống Kê Up SM & Vàng Chuẩn Mod PC + Máy Tính Dự Báo Thời Gian Up
window.TAB_STATS = {
  _calcInited: false,

  render() {
    const el = document.getElementById("tab-stats");
    if (!el) return;
    const { accounts = [], summary = {} } = APP_STATE.snapshot;

    const avgPowPerH = summary.running_count > 0 ? Math.round((summary.total_power_per_hour || 0) / summary.running_count) : 0;
    const avgGoldPerH = summary.running_count > 0 ? Math.round((summary.total_gold_per_hour || 0) / summary.running_count) : 0;

    const rows = accounts.map((row) => {
      const rt = row.runtime || {};
      const s = rt.stats || {};
      const active = rt.status === "running";
      return `
        <tr>
          <td>
            <div style="font-weight:600">${FMT.esc(row.display_label)}</div>
            <div class="text-muted" style="font-size:11px">${FMT.esc(row.server_name)} · M${rt.map_id >= 0 ? rt.map_id : "—"} K${rt.zone_id >= 0 ? rt.zone_id : "—"}</div>
          </td>
          <td class="mono">${FMT.dur(s.elapsed_sec)}</td>
          <td class="mono text-gold"><strong>+${FMT.num(s.gained_power)}</strong><div class="text-dim" style="font-size:10.5px">${FMT.num(s.power_per_min)}/p</div></td>
          <td class="mono text-green"><strong>${FMT.num(s.power_per_hour)}/h</strong></td>
          <td class="mono">+${FMT.num(s.gained_potential)}<div class="text-dim" style="font-size:10.5px">${FMT.num(s.potential_per_hour)}/h</div></td>
          <td class="mono text-sky"><strong>+${FMT.num(s.gained_gold)}</strong><div class="text-dim" style="font-size:10.5px">${FMT.num(s.gold_per_hour)} v/h</div></td>
          <td class="mono"><strong class="text-green">${Number(s.mobs_per_min || 0).toFixed(1)} q/p</strong><div class="text-dim" style="font-size:10.5px">${Number(s.hits_per_min || 0).toFixed(1)} đ/p · ${Number(s.hit_accuracy_pct || 0).toFixed(0)}%${s.effective_cd_ms ? ` · ${s.effective_cd_ms}ms` : ""}</div></td>
          <td class="mono">${s.deaths || 0} / ${s.relogs || 0}</td>
          <td class="mono">${FMT.dur(s.eta_power_sec || s.eta_gold_sec)}</td>
          <td>${active ? `<button class="btn-xs" onclick="API.hotAction('${row.account.id}','reset_stats').then(()=>FMT.toast('Đã reset đo!','success'))">↺ Reset</button>` : "—"}</td>
        </tr>`;
    }).join("");

    // Nếu khung máy tính chưa dựng thì dựng 1 lần để không mất giá trị người dùng đang gõ
    if (!this._calcInited || !document.getElementById("statsTableBody")) {
      this._calcInited = true;
      el.innerHTML = `
        <div class="kpi-strip" id="statsKpiStrip"></div>

        <div class="pro-card">
          <div class="pro-card-hdr">
            <span class="pro-card-title">🧮 Máy Tính Dự Báo Up Sức Mạnh &amp; Up Vàng (Chuẩn Mod PC)</span>
            <button class="btn btn-sm" onclick="TAB_STATS.fillFromLive()">⚡ Lấy Tốc Độ Live Từ Dàn</button>
          </div>
          <div class="form-grid">
            <div class="form-field"><label>Loại mục tiêu</label>
              <select id="calcKind" onchange="TAB_STATS.recalc()">
                <option value="power">Up Sức Mạnh (SM)</option>
                <option value="gold">Up Vàng (Xu / Thỏi Vàng)</option>
              </select>
            </div>
            <div class="form-field"><label>Giá trị hiện tại</label><input id="calcCur" type="number" value="1500000000" oninput="TAB_STATS.recalc()" /></div>
            <div class="form-field"><label>Mục tiêu muốn đạt</label><input id="calcGoal" type="number" value="40000000000" oninput="TAB_STATS.recalc()" /></div>
            <div class="form-field"><label>Tốc độ mỗi giờ (SM/h hoặc V/h)</label><input id="calcRate" type="number" value="${avgPowPerH || 1500000000}" oninput="TAB_STATS.recalc()" /></div>
            <div class="form-field"><label>Số acc cùng cày (nhân sản lượng vàng)</label><input id="calcAccs" type="number" min="1" max="200" value="1" oninput="TAB_STATS.recalc()" /></div>
          </div>
          <div class="calc-result-grid" id="calcResults"></div>
        </div>

        <div class="pro-card">
          <div class="pro-card-hdr">
            <span class="pro-card-title">📊 Bảng Đo Hiệu Suất Live Từng Tài Khoản</span>
            <button class="btn btn-sm" onclick="API.hotAction('all','reset_stats').then(()=>FMT.toast('Đã reset đồng hồ toàn dàn!','success'))">↺ Reset Tất Cả</button>
          </div>
          <div class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Tài Khoản</th><th>Thời Gian</th><th>+SM (/phút)</th><th>SM / Giờ</th>
                  <th>+TN (/giờ)</th><th>+Vàng (/giờ)</th><th>Quái/p · Nhịp</th><th>Chết/Relog</th><th>ETA</th><th>Reset</th>
                </tr>
              </thead>
              <tbody id="statsTableBody"></tbody>
            </table>
          </div>
        </div>`;
      this.recalc();
    }

    const kpi = document.getElementById("statsKpiStrip");
    if (kpi) {
      kpi.innerHTML = `
        <div class="kpi-card"><div class="kpi-label">Tổng SM / Giờ</div><div class="kpi-value text-gold">${FMT.num(summary.total_power_per_hour)}/h</div><div class="kpi-sub">TB/acc: ${FMT.num(avgPowPerH)}/h</div></div>
        <div class="kpi-card"><div class="kpi-label">Tổng Vàng / Giờ</div><div class="kpi-value text-sky">${FMT.num(summary.total_gold_per_hour)}/h</div><div class="kpi-sub">TB/acc: ${FMT.num(avgGoldPerH)}/h</div></div>
        <div class="kpi-card"><div class="kpi-label">Tổng SM Đã Tăng</div><div class="kpi-value text-green">+${FMT.num(summary.total_gained_power)}</div><div class="kpi-sub">Đang chạy: ${summary.running_count || 0} acc</div></div>
        <div class="kpi-card"><div class="kpi-label">Tổng Vàng Kiếm Được</div><div class="kpi-value">+${FMT.num(summary.total_gained_gold)}</div><div class="kpi-sub">≈ ${((summary.total_gained_gold || 0) / 5e8).toFixed(2)} Thỏi Vàng</div></div>`;
    }
    const tb = document.getElementById("statsTableBody");
    if (tb) {
      tb.innerHTML = rows || `<tr><td colspan="10" style="text-align:center;color:var(--text-muted);padding:20px">Chưa có dữ liệu thống kê.</td></tr>`;
    }
  },

  fillFromLive() {
    const kind = document.getElementById("calcKind").value;
    const s = APP_STATE.snapshot.summary || {};
    const n = Math.max(1, s.running_count || 1);
    const rate = kind === "gold"
      ? Math.round((s.total_gold_per_hour || 0) / n)
      : Math.round((s.total_power_per_hour || 0) / n);
    if (rate <= 0) return FMT.toast("Chưa có acc chạy đủ lâu để lấy tốc độ live", "warn");
    document.getElementById("calcRate").value = rate;
    document.getElementById("calcAccs").value = kind === "gold" ? n : 1;
    this.recalc();
    FMT.toast("Đã điền tốc độ thực tế từ dàn acc!", "success");
  },

  recalc() {
    const out = document.getElementById("calcResults");
    if (!out) return;
    const kind = document.getElementById("calcKind").value;
    const cur = Number(document.getElementById("calcCur").value) || 0;
    const goal = Number(document.getElementById("calcGoal").value) || 0;
    const rate = Math.max(1, Number(document.getElementById("calcRate").value) || 1);
    const accs = Math.max(1, Number(document.getElementById("calcAccs").value) || 1);

    const remain = Math.max(0, goal - cur);
    const effRate = kind === "gold" ? rate * accs : rate;
    const hours = remain / effRate;
    const secs = Math.round(hours * 3600);
    const perDay = effRate * 24;
    const goldBarsPerDay = kind === "gold" ? (perDay / 5e8).toFixed(2) + " TV/ngày" : `${Math.ceil(hours)} giờ TĐLT`;

    out.innerHTML = `
      <div class="calc-box"><div class="lbl">Còn thiếu</div><div class="val">${FMT.num(remain)}</div></div>
      <div class="calc-box"><div class="lbl">Thời gian dự kiến (ETA)</div><div class="val text-green">${FMT.dur(secs)}</div></div>
      <div class="calc-box"><div class="lbl">Sản lượng 24 giờ</div><div class="val text-sky">+${FMT.num(perDay)} / ngày</div></div>
      <div class="calc-box"><div class="lbl">${kind === "gold" ? "Quy đổi Thỏi Vàng" : "TĐLT / Bùa 1h ước tính"}</div><div class="val">${goldBarsPerDay}</div></div>`;
  }
};
