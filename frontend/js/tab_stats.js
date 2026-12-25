// Tab 4: Thông Tin Úp Live (Chuẩn 100% gói server) + Máy Tính Dự Báo
window.TAB_STATS = {
  _shellInited: false,
  _calcOpen: false,
  selectedAccountId: "",

  _planetName(gender) {
    if (gender === 0) return "Trái Đất";
    if (gender === 1) return "Namek";
    if (gender === 2) return "Xayda";
    return "—";
  },

  _int(v) {
    const n = Number(v || 0);
    if (!Number.isFinite(n)) return "0";
    return Math.round(n).toLocaleString("vi-VN");
  },

  _dec(v, digits = 1) {
    const n = Number(v || 0);
    if (!Number.isFinite(n)) return (0).toLocaleString("vi-VN", { minimumFractionDigits: digits, maximumFractionDigits: digits });
    return n.toLocaleString("vi-VN", { minimumFractionDigits: digits, maximumFractionDigits: digits });
  },

  _compact(v, exactBelow = 10000) {
    const n = Number(v || 0);
    if (!Number.isFinite(n)) return "0";
    const abs = Math.abs(n);
    if (abs >= 1e9) return this._dec(n / 1e9, 2).replace(/,00$/, "") + "B";
    if (abs >= 1e6) return this._dec(n / 1e6, 1).replace(/,0$/, "") + "M";
    if (abs >= exactBelow) {
      const k = n / 1e3;
      return (Math.abs(k) >= 100 ? Math.round(k).toLocaleString("vi-VN") : this._dec(k, 1).replace(/,0$/, "")) + "k";
    }
    return this._int(n);
  },

  _clock(sec) {
    const s = Math.max(0, Math.floor(Number(sec || 0)));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    const pad = (x) => String(x).padStart(2, "0");
    return h > 0 ? `${pad(h)}:${pad(m)}:${pad(r)}` : `${pad(m)}:${pad(r)}`;
  },

  _paceText(s) {
    const cdMs = Number(s.effective_cd_ms || 0);
    const secStr = cdMs > 0 ? `${this._dec(cdMs / 1000, 3)} giây một đòn` : "đang đo nhịp...";
    const mode = s.pace_mode || "auto";
    if (mode === "turbo") return `ép sát tối đa, ${secStr}`;
    if (mode === "safe_pc") return `an toàn chuẩn PC, ${secStr}`;
    return `ép sát hồi chiêu, ${secStr}`;
  },

  selectAccount(id) {
    this.selectedAccountId = id || "";
    this.render();
  },

  toggleCalc() {
    this._calcOpen = !this._calcOpen;
    const box = document.getElementById("statsCalcCollapse");
    if (box) box.classList.toggle("hidden", !this._calcOpen);
    const btn = document.getElementById("btnToggleStatsCalc");
    if (btn) btn.classList.toggle("active", this._calcOpen);
    if (this._calcOpen) this.recalc();
  },

  _pickActiveRow(accounts) {
    if (!accounts.length) return { row: null, idx: -1 };
    if (this.selectedAccountId) {
      const idx = accounts.findIndex((r) => r.account.id === this.selectedAccountId);
      if (idx >= 0) return { row: accounts[idx], idx };
    }
    const runIdx = accounts.findIndex((r) => r.runtime && (r.runtime.status === "running" || r.runtime.status === "starting"));
    const idx = runIdx >= 0 ? runIdx : 0;
    this.selectedAccountId = accounts[idx].account.id;
    return { row: accounts[idx], idx };
  },

  render() {
    const el = document.getElementById("tab-stats");
    if (!el) return;
    const { accounts = [], summary = {}, settings = {} } = APP_STATE.snapshot;

    if (!this._shellInited || !document.getElementById("statsLiveRoot")) {
      this._shellInited = true;
      const avgPowPerH = summary.running_count > 0 ? Math.round((summary.total_power_per_hour || 0) / summary.running_count) : 0;
      el.innerHTML = `
        <div id="statsLiveRoot"></div>
        <div class="pro-card ${this._calcOpen ? "" : "hidden"}" id="statsCalcCollapse" style="margin-top:12px">
          <div class="pro-card-hdr">
            <span class="pro-card-title">🧮 Máy Tính Dự Báo Up Sức Mạnh &amp; Up Vàng</span>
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
            <div class="form-field"><label>Số acc cùng cày</label><input id="calcAccs" type="number" min="1" max="200" value="1" oninput="TAB_STATS.recalc()" /></div>
          </div>
          <div class="calc-result-grid" id="calcResults"></div>
        </div>`;
      this.recalc();
    }

    const root = document.getElementById("statsLiveRoot");
    if (!root) return;
    if (!accounts.length) {
      root.innerHTML = `<div class="pro-card" style="text-align:center;padding:34px;color:var(--text-muted)">Chưa có tài khoản nào. Thêm tài khoản ở tab <strong>Tài Khoản</strong> để xem Thông Tin Úp trực tiếp.</div>`;
      return;
    }

    const { row, idx } = this._pickActiveRow(accounts);
    const a = row.account;
    const rt = row.runtime || {};
    const s = rt.stats || {};
    const running = rt.status === "running" || rt.status === "starting";

    // Thanh chọn nhanh acc khi dàn có > 1 acc
    const switcherHtml = accounts.length > 1 ? `
      <div class="up-acc-pills">
        ${accounts.map((r, i) => {
          const rRt = r.runtime || {};
          const rRun = rRt.status === "running" || rRt.status === "starting";
          const activeCls = r.account.id === a.id ? "active" : "";
          const name = rRt.char_name || r.display_label;
          const rateTag = rRun ? `${Math.round(rRt.stats?.mobs_per_min || 0)} q/p` : "dừng";
          return `<button class="up-acc-pill ${activeCls}" onclick="TAB_STATS.selectAccount('${r.account.id}')">
            <span class="up-pill-idx">${i + 1}</span>
            <span class="up-dot ${rRun ? (rRt.paused ? "warn" : "on") : "off"}"></span>
            <span class="up-pill-name">${FMT.esc(name)}</span>
            <span class="up-pill-meta">${FMT.esc(r.server_name)} · ${rateTag}</span>
          </button>`;
        }).join("")}
      </div>` : "";

    const hpFull = Math.max(1, Number(rt.hp_full || rt.hp || 1));
    const hpPct = Math.max(0, Math.min(100, Math.round((Number(rt.hp || 0) / hpFull) * 100)));
    const mpFull = Math.max(1, Number(rt.mp_full || rt.mp || 1));
    const mpPct = Math.max(0, Math.min(100, Math.round((Number(rt.mp || 0) / mpFull) * 100)));
    const effMap = rt.map_id >= 0 ? rt.map_id : (a.farm_map_id >= 0 ? a.farm_map_id : settings.farm_map_id);
    const mapName = rt.map_name || NRO_CATALOG.mapNameById(effMap);
    const locText = rt.map_id >= 0 ? `${mapName} khu ${rt.zone_id >= 0 ? rt.zone_id : "—"}` : `${mapName} (chưa vào)`;
    const luong = Number(rt.luong || 0);
    const luongKhoa = Number(rt.luong_khoa || 0);
    const ngocXanh = (luong === 0 && luongKhoa === 0) ? Number(rt.gems || 0) : luong;
    const runDurSec = Number(rt.daily_online_sec || s.elapsed_sec || 0);

    const statusBadgeText = running ? (rt.status_text || "Đang úp") : (rt.status === "error" ? (rt.last_error || "Lỗi") : "Đang dừng");
    const statusDotCls = running ? (rt.paused ? "warn" : "on") : "off";

    const ctrlHtml = running
      ? `<button class="btn btn-sm" onclick="TAB_ACCOUNTS.editOne('${a.id}')">Sửa</button>
         <button class="btn btn-sm" onclick="API.hotAction('${a.id}','${rt.paused ? "resume" : "pause"}')">${rt.paused ? "▶ Tiếp tục" : "⏸ Dừng auto"}</button>
         ${rt.running_mode === "headless"
            ? `<button class="btn btn-sm" title="Mở cửa sổ xem 30 FPS — 0ms ngắt mạng, không out game" onclick="TAB_ACCOUNTS.openSoi('${a.id}')">👁 Hiện game</button>`
            : `<button class="btn btn-sm" title="Ẩn về chạy ngầm ~3MB RAM — 0ms ngắt mạng, không out game" onclick="TAB_ACCOUNTS.switchMode('${a.id}',true)">👻 Ẩn game</button>`}
         <button class="btn btn-sm btn-danger" onclick="API.stopAccounts({ids:['${a.id}']})">⏹ Đóng game</button>`
      : `<button class="btn btn-sm" onclick="TAB_ACCOUNTS.editOne('${a.id}')">Sửa</button>
         <button class="btn btn-sm btn-primary" onclick="TAB_ACCOUNTS.startOne('${a.id}',false)">👁 Chạy hiện</button>
         <button class="btn btn-sm" onclick="TAB_ACCOUNTS.startOne('${a.id}',true)">👻 Chạy ẩn</button>`;

    const mobList = Array.isArray(s.mob_breakdown) ? s.mob_breakdown : [];
    const mobRowsHtml = mobList.length
      ? mobList.map((m) => `
          <div class="up-row">
            <span class="up-k">${FMT.esc(m.name || ("Quái #" + m.template_id))}</span>
            <span class="up-v">chạm ${this._int(m.touches)}, last ${this._int(m.lasthits)}, ${this._dec(m.hits_per_mob, 1)} đòn</span>
          </div>`).join("")
      : `<div class="up-empty">Chưa ghi nhận đòn đánh nào lên quái.</div>`;

    const lasthitsTotal = Number(s.mob_lasthits || 0);
    const touchesTotal = Number(s.mob_touches || 0);
    const oneShotCount = Number(s.one_shot_kills || 0);
    const pickedExtra = ((s.loot_skh || 0) + (s.loot_star || 0)) > 0
      ? ` <span class="text-gold">(${s.loot_skh || 0} SKH · ${s.loot_star || 0}★)</span>`
      : "";
    const relogExtra = (s.relogs || 0) > 0 ? ` <span class="text-dim">(relog ${s.relogs})</span>` : "";

    root.innerHTML = `
      ${switcherHtml}

      <div class="up-hero-card">
        <div class="up-hero-top">
          <div class="up-identity">
            <span class="up-idx-badge">${idx + 1}</span>
            <span class="up-char-name">${FMT.esc(rt.char_name || row.display_label)}</span>
            <span class="up-meta-sub">${FMT.esc(this._planetName(rt.gender))}, ${FMT.esc(row.server_name)}</span>
            <span class="up-live-pill ${statusDotCls}"><span class="up-dot ${statusDotCls}"></span>${FMT.esc(statusBadgeText)}</span>
          </div>
          <div class="up-hero-actions">${ctrlHtml}</div>
        </div>

        <div class="up-res-strip">
          <div class="up-res-item">
            <div class="up-res-lbl">Sức mạnh</div>
            <div class="up-res-val mono">${this._int(rt.power)}</div>
          </div>
          <div class="up-res-item up-res-bar">
            <div class="up-res-lbl">HP</div>
            <div class="up-res-val mono">${this._compact(rt.hp, 1000)} / ${this._compact(rt.hp_full, 1000)}</div>
            <div class="up-bar"><span class="up-bar-fill hp" style="width:${hpPct}%"></span></div>
          </div>
          <div class="up-res-item up-res-bar">
            <div class="up-res-lbl">KI</div>
            <div class="up-res-val mono">${this._compact(rt.mp, 1000)} / ${this._compact(rt.mp_full, 1000)}</div>
            <div class="up-bar"><span class="up-bar-fill mp" style="width:${mpPct}%"></span></div>
          </div>
          <div class="up-res-item">
            <div class="up-res-lbl">Vàng</div>
            <div class="up-res-val mono text-gold">${this._compact(rt.gold, 1000)}${rt.gold_bars ? ` <span class="text-dim">(${rt.gold_bars} TV)</span>` : ""}</div>
          </div>
          <div class="up-res-item">
            <div class="up-res-lbl">Ngọc xanh</div>
            <div class="up-res-val mono">${this._int(ngocXanh)}</div>
          </div>
          <div class="up-res-item">
            <div class="up-res-lbl">Hồng ngọc</div>
            <div class="up-res-val mono">${this._int(luongKhoa)}</div>
          </div>
          <div class="up-res-item up-res-loc">
            <div class="up-res-lbl">Vị trí</div>
            <div class="up-res-val">${FMT.esc(locText)}</div>
          </div>
          <div class="up-res-item">
            <div class="up-res-lbl">Đã chạy</div>
            <div class="up-res-val mono">${FMT.dur(runDurSec)}</div>
          </div>
        </div>
      </div>

      <div class="up-panel">
        <div class="up-toolbar">
          <div class="up-timer">
            <span class="text-dim">Thời gian úp</span>
            <strong class="mono up-clock">${this._clock(s.elapsed_sec)}</strong>
          </div>
          <div class="up-toolbar-btns">
            <button class="btn btn-sm ${this._calcOpen ? "active" : ""}" id="btnToggleStatsCalc" onclick="TAB_STATS.toggleCalc()">🧮 Máy tính dự báo</button>
            <button class="btn btn-sm" onclick="API.hotAction('${a.id}','reset_stats').then(()=>FMT.toast('Đã đặt lại bộ đếm từ đầu!','success'))">↺ Đếm lại từ đầu</button>
          </div>
        </div>

        <div class="up-kpi-grid">
          <div class="up-kpi">
            <div class="up-kpi-lbl">Sức mạnh đã úp</div>
            <div class="up-kpi-val up-val-orange mono">${this._compact(s.gained_power, 10000)}</div>
            <div class="up-kpi-sub mono">${this._compact(s.power_per_hour, 10000)} mỗi giờ</div>
          </div>
          <div class="up-kpi">
            <div class="up-kpi-lbl">Vàng đã úp</div>
            <div class="up-kpi-val up-val-gold mono">${this._compact(s.gained_gold, 10000)}</div>
            <div class="up-kpi-sub mono">${this._compact(s.gold_per_hour, 10000)} mỗi giờ</div>
          </div>
          <div class="up-kpi">
            <div class="up-kpi-lbl">Quái hạ</div>
            <div class="up-kpi-val mono">${this._int(s.mobs_killed)}</div>
            <div class="up-kpi-sub mono">${Math.round(s.mobs_per_min || 0)} mỗi phút</div>
          </div>
          <div class="up-kpi">
            <div class="up-kpi-lbl">Lasthit quái</div>
            <div class="up-kpi-val mono">${this._int(lasthitsTotal)}</div>
            <div class="up-kpi-sub mono">${Math.round(s.lasthits_per_min || 0)} mỗi phút</div>
          </div>
        </div>

        <div class="up-cols">
          <div class="up-col">
            <div class="up-sec-title">Đã úp được</div>
            <div class="up-list">
              <div class="up-row"><span class="up-k">Vàng</span><span class="up-v up-val-gold mono">${this._int(s.gained_gold)}</span></div>
              <div class="up-row sub"><span class="up-k">Vàng / 1h</span><span class="up-v up-val-green mono">${this._int(s.gold_per_hour)}</span></div>
              <div class="up-row"><span class="up-k">SM</span><span class="up-v up-val-orange mono">${this._int(s.gained_power)}</span></div>
              <div class="up-row sub"><span class="up-k">SM / 1h</span><span class="up-v up-val-green mono">${this._int(s.power_per_hour)}</span></div>
              <div class="up-row"><span class="up-k">TN</span><span class="up-v mono">${this._int(s.gained_potential)}</span></div>
              <div class="up-row sub"><span class="up-k">TN / 1h</span><span class="up-v up-val-green mono">${this._int(s.potential_per_hour)}</span></div>
              <div class="up-row"><span class="up-k">Quái hạ</span><span class="up-v mono">${this._int(s.mobs_killed)}</span></div>
              <div class="up-row sub"><span class="up-k">Quái hạ / phút</span><span class="up-v up-val-green mono">${Math.round(s.mobs_per_min || 0)}</span></div>
              <div class="up-row sub"><span class="up-k">Quái hạ / 1h</span><span class="up-v up-val-green mono">${this._int(s.mobs_per_hour)}</span></div>
              <div class="up-row"><span class="up-k">Nhặt được</span><span class="up-v mono">${this._int(s.items_picked)} món${pickedExtra}</span></div>
              <div class="up-row"><span class="up-k">Chết</span><span class="up-v mono">${this._int(s.deaths)} lần${relogExtra}</span></div>
            </div>

            <div class="up-sec-title" style="margin-top:18px">5 phút gần nhất</div>
            <div class="up-list">
              <div class="up-row"><span class="up-k">Quái hạ / phút</span><span class="up-v mono">${this._dec(s.recent_5m_mobs_per_min, 1)}</span></div>
              <div class="up-row"><span class="up-k">Đòn gửi / phút</span><span class="up-v mono">${this._dec(s.recent_5m_shots_per_min, 1)}</span></div>
              <div class="up-row"><span class="up-k">Máy chủ nhận</span><span class="up-v mono">${Math.round(s.recent_5m_ack_pct || 0)}% số đòn</span></div>
            </div>
          </div>

          <div class="up-col">
            <div class="up-sec-title">Đòn đánh</div>
            <div class="up-list">
              <div class="up-row"><span class="up-k">Chạm quái</span><span class="up-v mono">${this._dec(s.touches_per_min, 1)} / phút (tổng ${this._int(touchesTotal)})</span></div>
              <div class="up-row"><span class="up-k">Lasthit quái</span><span class="up-v mono">${this._dec(s.lasthits_per_min, 1)} / phút (tổng ${this._int(lasthitsTotal)})</span></div>
              <div class="up-row"><span class="up-k">Chạm quái (Đệ)</span><span class="up-v mono">${this._dec(s.pet_touches_per_min, 1)} / phút (tổng ${this._int(s.pet_touches)})</span></div>
              <div class="up-row"><span class="up-k">Lasthit quái (Đệ)</span><span class="up-v mono">${this._dec(s.pet_lasthits_per_min, 1)} / phút (tổng ${this._int(s.pet_lasthits)})</span></div>
              <div class="up-row"><span class="up-k">Đòn / quái</span><span class="up-v mono">${this._dec(s.hits_per_mob, 1)} trúng, ${this._dec(s.shots_per_mob, 1)} gửi</span></div>
              <div class="up-row"><span class="up-k">1 cú chết</span><span class="up-v mono">${this._dec(s.one_shot_pct, 1)}% (${this._int(oneShotCount)}/${this._int(lasthitsTotal)})</span></div>
              <div class="up-row"><span class="up-k">Trúng chưa chết</span><span class="up-v mono">${this._dec(s.hit_not_dead_pct, 1)}%</span></div>
              <div class="up-row"><span class="up-k">Hụt</span><span class="up-v mono">${this._dec(s.miss_pct, 1)}%</span></div>
              <div class="up-row"><span class="up-k">Đòn thừa (quái đã chết)</span><span class="up-v mono">${this._dec(s.corpse_shot_pct, 1)}%</span></div>
              <div class="up-row"><span class="up-k">Server không nhận</span><span class="up-v mono">${this._dec(s.unack_pct, 1)}%</span></div>
              <div class="up-row"><span class="up-k">Nhịp đánh</span><span class="up-v mono">${FMT.esc(this._paceText(s))}</span></div>
            </div>

            <div class="up-sec-title" style="margin-top:18px">Từng loại quái</div>
            <div class="up-list">${mobRowsHtml}</div>
          </div>
        </div>
      </div>`;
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
