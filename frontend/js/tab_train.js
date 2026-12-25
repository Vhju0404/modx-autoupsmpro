// Tab 2: Train & Combo Pro (Chọn Map, TĐLT / Up Chay, 27 Skill, Goback chuẩn Mod PC, Bùa, Tiềm Năng, Nhặt đồ & Mục tiêu)
window.TAB_TRAIN = {
  _draftSkills: null,
  _draftCharms: null,
  _mounted: false,
  _lastLiveSig: "",

  _buildLiveSkillsHtml(liveSkills) {
    if (!liveSkills.length) return "";
    return `
      <div class="skill-planet-group">
        <div class="skill-planet-title" style="color:var(--green-hover)">⚡ Skill thật đang có trên acc chạy (${liveSkills.length})</div>
        <div class="skill-chip-grid">${liveSkills.map((sk) => `
          <button type="button" class="skill-chip ${this._draftSkills.has(sk.id) ? "active" : ""}"
            onclick="TAB_TRAIN.toggleSkill(${sk.id}, this)">#${sk.id} ${FMT.esc(sk.name)} (CD ${sk.cooldown}ms)</button>`).join("")}
        </div>
      </div>`;
  },

  render(force = false) {
    const el = document.getElementById("tab-train");
    if (!el) return;
    const liveSkills = APP_STATE.collectLiveSkills();
    const liveSig = liveSkills.map((s) => `${s.id}:${s.cooldown}`).join(",");

    // Không bao giờ ghi đè lại toàn bộ form khi SSE heartbeat 1s về -> thao tác sửa mượt kể cả khi acc đang chạy!
    if (!force && this._mounted) {
      if (liveSig !== this._lastLiveSig) {
        this._lastLiveSig = liveSig;
        const box = document.getElementById("tLiveSkillsBox");
        if (box) box.innerHTML = this._buildLiveSkillsHtml(liveSkills);
      }
      return;
    }
    if (force && this._mounted && APP_STATE.dirtyTabs.train) return;

    const cfg = APP_STATE.snapshot.settings || {};
    this._draftSkills = new Set(cfg.attack_skill_ids || []);
    this._draftCharms = new Set(cfg.charm_item_ids || []);
    this._mounted = true;
    this._lastLiveSig = liveSig;

    const mapOptGroups = NRO_CATALOG.renderMapOptions(cfg.farm_map_id ?? 29);

    const liveHtml = `<div id="tLiveSkillsBox">${this._buildLiveSkillsHtml(liveSkills)}</div>`;

    const skillGroupsHtml = NRO_CATALOG.skills.map((grp) => `
      <div class="skill-planet-group">
        <div class="skill-planet-title">${FMT.esc(grp.planet)}</div>
        <div class="skill-chip-grid">${grp.items.map((sk) => `
          <button type="button" class="skill-chip ${sk.kind === "sup" ? "support" : ""} ${this._draftSkills.has(sk.id) ? "active" : ""}"
            onclick="TAB_TRAIN.toggleSkill(${sk.id}, this)">[${sk.id}] ${FMT.esc(sk.name)}</button>`).join("")}
        </div>
      </div>`).join("");

    const charmChips = NRO_CATALOG.charms.map((ch) => `
      <button type="button" class="skill-chip ${this._draftCharms.has(ch.id) ? "active" : ""}"
        onclick="TAB_TRAIN.toggleCharm(${ch.id}, this)">${FMT.esc(ch.name)}</button>`).join("");

    el.innerHTML = `
      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;margin-bottom:10px">
        <div class="text-dim">Sửa trực tiếp ngay cả khi đang chạy — bấm <strong>💾 Lưu &amp; Đồng Bộ Ngay</strong> để đẩy tức thì xuống toàn dàn acc.</div>
        <button class="btn btn-primary" onclick="TAB_TRAIN.save()">💾 Lưu &amp; Đồng Bộ Ngay</button>
      </div>

      <div class="grid-2">
        <div class="pro-card">
          <div class="pro-card-hdr"><span class="pro-card-title">🗺 1. Bản Đồ, Khu Vực &amp; Lọc Quái</span></div>
          <div class="form-grid">
            <div class="form-field"><label>Chọn Map Up (gõ tên hoặc ID để lọc nhanh)</label>
              <input id="tMapSearch" type="text" placeholder="🔍 Tìm tên map (vd: ngục tù, nam kame, lãnh địa...)" oninput="TAB_TRAIN.filterMapSelect(this.value)" style="margin-bottom:4px" />
              <select id="tMapSel" onchange="TAB_TRAIN.onMapSelChange(this.value)">${mapOptGroups}</select>
            </div>
            <div class="form-field"><label>Hoặc nhập ID Map tay</label>
              <input id="tMapId" type="number" value="${cfg.farm_map_id ?? 29}" oninput="TAB_TRAIN.onMapIdInput(this.value)" />
              <div id="tMapHint" class="text-dim" style="font-size:11px;margin-top:3px">→ ${FMT.esc(NRO_CATALOG.mapLabel(cfg.farm_map_id ?? 29))}</div>
            </div>
            <div class="form-field"><label>Khu Up (-1 = tự tách/chọn khu vắng; ≥0 = cố định)</label><input id="tZoneId" type="number" value="${cfg.farm_zone_id ?? -1}" /></div>
            <div class="form-field"><label>Đổi khu khi ≥ N người</label><input id="tMaxPl" type="number" min="1" max="30" value="${cfg.max_players_zone ?? 3}" /></div>
            <div class="form-field"><label>Lọc HP quái tối thiểu (0=tắt)</label><input id="tMinHp" type="number" value="${cfg.min_mob_hp || 0}" /></div>
            <div class="form-field"><label>Lọc HP quái tối đa (0=tắt)</label><input id="tMaxHp" type="number" value="${cfg.max_mob_hp || 0}" /></div>
            <div class="form-field"><label>Loại quái tàn sát</label>
              <select id="tMobKind" onchange="APP_STATE.dirtyTabs.train=true">
                <option value="all" ${(cfg.mob_kind_filter || "all") === "all" ? "selected" : ""}>⚔️ Tàn sát cả 2 (Quái Đất + Quái Bay)</option>
                <option value="ground" ${cfg.mob_kind_filter === "ground" ? "selected" : ""}>🐾 Chỉ đánh Quái Dưới Đất</option>
                <option value="fly" ${cfg.mob_kind_filter === "fly" ? "selected" : ""}>🦅 Chỉ đánh Quái Bay</option>
              </select>
            </div>
            <div class="form-field"><label>Chỉ đánh quái tên chứa</label><input id="tMobName" value="${FMT.esc(cfg.target_mob_name || "")}" placeholder="vd: khỉ, ốc mượn hồn..." /></div>
            <div class="form-field" style="grid-column:1 / -1">
              <label>💰 KS Vàng — bỏ qua quái dưới % HP khi có đối thủ đang đánh trong khu (0 = tắt)</label>
              <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap">
                <input id="tKsSkipHp" type="number" min="0" max="99" value="${cfg.ks_skip_hp_pct || 0}" style="max-width:110px" oninput="APP_STATE.dirtyTabs.train=true" />
                <button type="button" class="btn-xs" onclick="TAB_TRAIN.setKsPct(0)">Tắt (0%)</button>
                <button type="button" class="btn-xs" onclick="TAB_TRAIN.setKsPct(45)">45%</button>
                <button type="button" class="btn-xs ok" onclick="TAB_TRAIN.setKsPct(50)">50% (KS Vàng)</button>
                <span class="text-dim" style="font-size:11px">1 mình hoặc đối thủ đứng nhìn không đánh → tự đánh chết 100% như bình thường.</span>
              </div>
            </div>
          </div>
          <div class="toggle-row">
            <label class="chk-pill" title="Chỉ tích khi muốn ghi đè Map/Khu chung này lên tất cả acc (xóa khu riêng từng acc)"><input type="checkbox" id="tApplyMapAll" /> Áp dụng Map/Khu này cho mọi acc</label>
            <label class="chk-pill"><input type="checkbox" id="tLockZone" ${cfg.lock_zone ? "checked" : ""} /> Khóa khu hiện tại</label>
            <label class="chk-pill" title="Khi khu hiện tại hết sạch quái sống, tự nhảy sang khu 0 người hoặc ít người nhất (tôn trọng cooldown 10s)"><input type="checkbox" id="tSwitchEmpty" ${cfg.switch_zone_when_empty ? "checked" : ""} onchange="TAB_TRAIN.onSwitchEmptyToggle(this.checked)" /> 🔄 Đổi khu khi hết quái</label>
            <label class="chk-pill"><input type="checkbox" id="tAvoidCrowd" ${cfg.avoid_crowded ? "checked" : ""} /> Tránh khu đông</label>
            <label class="chk-pill"><input type="checkbox" id="tAutoSplit" ${cfg.auto_split_zones ? "checked" : ""} onchange="TAB_TRAIN.onAutoSplitToggle(this.checked)" /> Tự tách khu liên acc</label>
            <label class="chk-pill"><input type="checkbox" id="tSkipSuper" ${cfg.skip_super_mob ? "checked" : ""} /> Bỏ qua Siêu Quái</label>
            <label class="chk-pill"><input type="checkbox" id="tDodgeBoss" ${cfg.dodge_boss_pk ? "checked" : ""} /> Radar né Boss/PK</label>
          </div>
        </div>

        <div class="pro-card">
          <div class="pro-card-hdr"><span class="pro-card-title">⚡ 2. Train Mượt Chuẩn Mod PC (TĐLT / Up Chay)</span></div>
          <div class="form-grid">
            <div class="form-field"><label>Chế độ Train</label>
              <select id="tTrainMode">
                <option value="tdlt" ${cfg.train_mode === "tdlt" ? "selected" : ""}>🟢 Dùng TĐLT (Đứng 1 chỗ đánh toàn map — nhanh nhất, 0 giật)</option>
                <option value="chay" ${cfg.train_mode === "chay" ? "selected" : ""}>🏃 Up Chay (Không TĐLT, lướt cụm quái mượt)</option>
              </select>
            </div>
            <div class="form-field"><label>Nhịp gửi gói đánh</label>
              <select id="tPaceMode">
                <option value="auto" ${cfg.attack_pace_mode === "auto" ? "selected" : ""}>⚡ Auto-Tuner Sát Trần (Tự dò ms nhanh nhất theo server &amp; ping)</option>
                <option value="safe_pc" ${cfg.attack_pace_mode === "safe_pc" ? "selected" : ""}>🛡 Chuẩn Mod PC (≥415ms, cd×1.2 — 0 miss/0 kick)</option>
                <option value="turbo" ${cfg.attack_pace_mode === "turbo" ? "selected" : ""}>🔥 Turbo Cố Định (≥390ms, cd×1.1)</option>
              </select>
            </div>
            <div class="form-field"><label>Chế độ chọn Skill</label>
              <select id="tSkillMode">
                <option value="punch_only" ${cfg.attack_skill_mode === "punch_only" ? "selected" : ""}>Chỉ Đấm cơ bản (0/2/4/17)</option>
                <option value="melee_only" ${cfg.attack_skill_mode === "melee_only" ? "selected" : ""}>Đấm + Kaioken</option>
                <option value="all" ${cfg.attack_skill_mode === "all" ? "selected" : ""}>Tất cả Skill đã học + Hỗ trợ</option>
                <option value="slots" ${cfg.attack_skill_mode === "slots" ? "selected" : ""}>Tùy chọn Combo bên dưới (27 Skill)</option>
              </select>
            </div>
            <div class="form-field"><label>Tốc độ game (1.0 .. 2.0)</label><input id="tGameSpd" type="number" step="0.1" min="1" max="2" value="${cfg.game_speed ?? 1.0}" /></div>
            <div class="form-field"><label>Tốc độ chạy nhân vật (4..15)</label><input id="tCharSpd" type="number" min="4" max="15" value="${cfg.char_speed ?? 9}" /></div>
            <div class="form-field"><label>🔮 Mua Bùa hỗ trợ Kilis (Map 181 Ôsin)</label>
              <select id="tKilisAmulet" onchange="APP_STATE.dirtyTabs.train=true">
                <option value="0" ${!cfg.kilis_amulet_minutes ? "selected" : ""}>Tắt</option>
                <option value="10" ${cfg.kilis_amulet_minutes === 10 ? "selected" : ""}>10 phút (5 ngọc)</option>
                <option value="60" ${cfg.kilis_amulet_minutes === 60 ? "selected" : ""}>60 phút (28 ngọc)</option>
                <option value="530" ${cfg.kilis_amulet_minutes === 530 ? "selected" : ""}>530 phút (250 ngọc)</option>
              </select>
            </div>
          </div>
          <div class="toggle-row">
            <label class="chk-pill"><input type="checkbox" id="tNoAnim" ${cfg.fast_attack_no_anim ? "checked" : ""} /> Xóa hoạt ảnh skill &amp; xả gói trực tiếp</label>
            <label class="chk-pill" title="Mặc định TẮT để đứng 1 chỗ đánh toàn map (0 gửi bước đi, nhanh & ít miss nhất). Chỉ bật khi muốn nhảy sát từng con quái."><input type="checkbox" id="tTeleTdlt" ${cfg.tele_to_mob_tdlt ? "checked" : ""} /> Blink sát từng quái khi dùng TĐLT (tắt = đứng 1 chỗ đánh toàn map)</label>
            <label class="chk-pill"><input type="checkbox" id="tUseTdlt" ${cfg.use_tdlt_if_have ? "checked" : ""} /> Tự bật TĐLT trong túi (521/1523/1524)</label>
            <label class="chk-pill"><input type="checkbox" id="tBuyTdlt" ${cfg.auto_buy_tdlt ? "checked" : ""} /> Tự qua Santa mua TĐLT (521)</label>
          </div>
        </div>
      </div>

      <div class="pro-card">
        <div class="pro-card-hdr">
          <span class="pro-card-title">🥋 3. Chọn Combo 27 Skill 3 Hành Tinh (Dùng khi chọn "Tùy chọn Combo")</span>
          <span class="text-dim" style="font-size:11.5px">Màu vàng = Skill đánh · Màu xanh = Skill hỗ trợ/buff</span>
        </div>
        ${liveHtml}
        ${skillGroupsHtml}
      </div>

      <div class="grid-2">
        <div class="pro-card">
          <div class="pro-card-hdr"><span class="pro-card-title">📍 4. Goback Chuẩn Mod PC (Chết / Hết KI / Sau Mua Đồ)</span></div>
          <div class="toggle-row" style="margin-top:0;margin-bottom:8px">
            <label class="chk-pill"><input type="checkbox" id="tGbOn" ${cfg.goback_enabled ? "checked" : ""} /> Bật Goback tự động</label>
            <label class="chk-pill"><input type="checkbox" id="tGbCoords" ${cfg.goback_use_coords ? "checked" : ""} /> Quay về đúng tọa độ (X, Y)</label>
            <label class="chk-pill"><input type="checkbox" id="tGbLowMp" ${cfg.goback_on_low_mp ? "checked" : ""} /> Hết KI về nhà ăn Đùi Gà rồi Goback</label>
          </div>
          <div class="form-grid">
            <div class="form-field"><label>Map Goback (-1 = theo Map Up)</label><input id="tGbMap" type="number" value="${cfg.goback_map_id ?? -1}" /></div>
            <div class="form-field"><label>Khu Goback (-1 = giữ khu gần nhất)</label><input id="tGbZone" type="number" value="${cfg.goback_zone_id ?? -1}" /></div>
            <div class="form-field"><label>Tọa độ X (-1 = tự nhớ)</label><input id="tGbX" type="number" value="${cfg.goback_x ?? -1}" /></div>
            <div class="form-field"><label>Tọa độ Y (-1 = tự nhớ)</label><input id="tGbY" type="number" value="${cfg.goback_y ?? -1}" /></div>
            <div class="form-field"><label>Về nhà khi MP ≤ (tuyệt đối)</label><input id="tGbMpAbs" type="number" value="${cfg.goback_mp_abs ?? 10}" /></div>
            <div class="form-field"><label>Hoặc khi %MP ≤ (%)</label><input id="tGbMpPct" type="number" value="${cfg.goback_mp_pct ?? 5}" /></div>
          </div>
        </div>

        <div class="pro-card">
          <div class="pro-card-hdr"><span class="pro-card-title">🫘 5. Sinh Tồn, Bùa Bà Hạt Mít &amp; Cộng Tiềm Năng</span></div>
          <div class="form-grid">
            <div class="form-field"><label>Ăn đậu khi HP ≤ %</label><input id="tBeanHp" type="number" value="${cfg.eat_bean_hp_pct ?? 25}" /></div>
            <div class="form-field"><label>Ăn đậu khi KI ≤ %</label><input id="tBeanMp" type="number" value="${cfg.eat_bean_mp_pct ?? 20}" /></div>
            <div class="form-field"><label>Ăn Nho khi Thể lực ≤ %</label><input id="tGrapePct" type="number" value="${cfg.eat_grape_stamina_pct ?? 20}" /></div>
            <div class="form-field"><label>Ưu tiên loại Nho</label>
              <select id="tGrapePref">
                <option value="auto" ${cfg.grape_preference === "auto" ? "selected" : ""}>Tự động (Xanh -> Tím)</option>
                <option value="green" ${cfg.grape_preference === "green" ? "selected" : ""}>Nho Xanh (212)</option>
                <option value="purple" ${cfg.grape_preference === "purple" ? "selected" : ""}>Nho Tím (211)</option>
              </select>
            </div>
            <div class="form-field"><label>Gói Bùa Bà Hạt Mít</label>
              <select id="tCharmDur">
                <option value="1h" ${cfg.charm_duration === "1h" ? "selected" : ""}>Bùa 1 Giờ</option>
                <option value="8h" ${cfg.charm_duration === "8h" ? "selected" : ""}>Bùa 8 Giờ</option>
                <option value="1m" ${cfg.charm_duration === "1m" ? "selected" : ""}>Bùa 1 Tháng</option>
              </select>
            </div>
            <div class="form-field"><label>Chế độ cộng Tiềm Năng</label>
              <select id="tPotMode">
                <option value="balanced" ${cfg.potential_mode === "balanced" ? "selected" : ""}>Cân bằng (HP/KI/SĐ)</option>
                <option value="sd_first" ${cfg.potential_mode === "sd_first" ? "selected" : ""}>Ưu tiên Sức Đánh</option>
                <option value="hp_ki_first" ${cfg.potential_mode === "hp_ki_first" ? "selected" : ""}>Ưu tiên HP &amp; KI</option>
                <option value="custom" ${cfg.potential_mode === "custom" ? "selected" : ""}>Theo mốc chỉ số tùy chọn</option>
              </select>
            </div>
          </div>
          <div class="toggle-row">
            <label class="chk-pill"><input type="checkbox" id="tAutoFusion" ${cfg.auto_fusion_porata ? "checked" : ""} /> 🔮 Auto Hợp Thể Bông Tai (454/921/1884)</label>
            <label class="chk-pill"><input type="checkbox" id="tAutoGrape" ${cfg.auto_eat_grape ? "checked" : ""} /> Tự ăn Nho</label>
            <label class="chk-pill"><input type="checkbox" id="tHarvestPea" ${cfg.auto_harvest_pea ? "checked" : ""} /> Thu hoạch cây đậu</label>
            <label class="chk-pill"><input type="checkbox" id="tClanBean" ${cfg.auto_ask_clan_bean ? "checked" : ""} /> Xin đậu bang</label>
            <label class="chk-pill"><input type="checkbox" id="tAutoCharm" ${cfg.auto_buy_charm ? "checked" : ""} /> Tự mua Bùa BHM</label>
            <label class="chk-pill"><input type="checkbox" id="tAutoPot" ${cfg.auto_up_potential ? "checked" : ""} /> Tự cộng Tiềm Năng</label>
          </div>
          <div style="margin-top:8px"><div class="skill-chip-grid">${charmChips}</div></div>
        </div>
      </div>

      <div class="grid-2">
        <div class="pro-card">
          <div class="pro-card-hdr"><span class="pro-card-title">💰 6. Up Vàng, Nhặt Đồ, SKH &amp; Hành Trang</span></div>
          <div class="toggle-row" style="margin-top:0;margin-bottom:8px">
            <label class="chk-pill"><input type="checkbox" id="tPickGold" ${cfg.auto_pick_gold ? "checked" : ""} /> Hút Vàng</label>
            <label class="chk-pill"><input type="checkbox" id="tPickGems" ${cfg.auto_pick_gems ? "checked" : ""} /> Hút Ngọc</label>
            <label class="chk-pill"><input type="checkbox" id="tKeepSkh" ${cfg.keep_all_skh ? "checked" : ""} /> Giữ mọi đồ SKH</label>
            <label class="chk-pill"><input type="checkbox" id="tPickAll" ${cfg.pick_all ? "checked" : ""} /> Nhặt tất cả</label>
            <label class="chk-pill"><input type="checkbox" id="tStoreBox" ${cfg.auto_store_house ? "checked" : ""} /> Tự cất SKH/Sao vào Rương</label>
            <label class="chk-pill" title="Bán trang bị (Áo/Quần/Găng/Giày/Rađa) không SKH và dưới N sao pha lê tại Santa"><input type="checkbox" id="tSellTrash" ${cfg.auto_sell_trash ? "checked" : ""} /> Tự bán rác trắng (&lt;N sao, ko SKH)</label>
            <label class="chk-pill"><input type="checkbox" id="tDropItems" ${cfg.auto_drop_items ? "checked" : ""} /> 🗑 Tự vứt item theo ID</label>
            <label class="chk-pill"><input type="checkbox" id="tUseItems" ${cfg.auto_use_items ? "checked" : ""} /> 🧪 Tự dùng item theo ID</label>
            <label class="chk-pill"><input type="checkbox" id="tBuyBar" ${cfg.auto_buy_gold_bar ? "checked" : ""} /> Tự mua Thỏi Vàng (457)</label>
          </div>
          <div class="form-grid">
            <div class="form-field"><label>Giữ trang bị ≥ N sao pha lê</label><input id="tMinStar" type="number" min="1" max="8" value="${cfg.min_keep_stars ?? 3}" /></div>
            <div class="form-field"><label>Ngưỡng vàng đi mua Thỏi Vàng</label><input id="tBarThr" type="number" value="${cfg.gold_bar_threshold ?? 1900000000}" /></div>
            <div class="form-field"><label>ID vật phẩm nhặt thêm (phẩy)</label><input id="tPickIds" value="${(cfg.pick_item_ids || []).join(",")}" /></div>
            <div class="form-field"><label>ID item tự vứt tại bãi (khóa SKH/TV/TĐLT/Porata)</label><input id="tDropIds" value="${(cfg.drop_item_ids || []).join(",")}" placeholder="vd: 225, 190..." /></div>
            <div class="form-field"><label>ID item tự dùng (tự nhận icon buff ItemTime)</label><input id="tUseIds" value="${(cfg.use_item_ids || []).join(",")}" placeholder="vd: 381,382,383,384,385" /></div>
            <div class="form-field"><label>Chu kỳ dùng lại item ko icon buff (giây)</label><input id="tUseInterval" type="number" min="5" max="7200" value="${cfg.use_item_interval_sec ?? 600}" /></div>
          </div>
        </div>

        <div class="pro-card">
          <div class="pro-card-hdr"><span class="pro-card-title">🏁 7. Mục Tiêu Dừng, Tự Tắt Theo Ngày &amp; Telegram</span></div>
          <div class="form-grid">
            <div class="form-field"><label>Dừng khi đạt SM (0 = treo mãi)</label><input id="tTPow" type="number" value="${cfg.target_power || 0}" /></div>
            <div class="form-field"><label>Dừng khi đạt Vàng (0 = treo mãi)</label><input id="tTGold" type="number" value="${cfg.target_gold || 0}" /></div>
            <div class="form-field">
              <label>⏰ Tự tắt acc sau N giờ online/ngày (0 = tắt)</label>
              <input id="tMaxHours" type="number" step="0.5" min="0" max="24" value="${cfg.max_online_minutes ? +(cfg.max_online_minutes / 60).toFixed(2) : 0}" />
              <div style="display:flex;gap:4px;margin-top:4px;flex-wrap:wrap">
                <button type="button" class="btn-xs" onclick="TAB_TRAIN.setMaxHours(0)">Tắt</button>
                <button type="button" class="btn-xs" onclick="TAB_TRAIN.setMaxHours(3)">3h</button>
                <button type="button" class="btn-xs" onclick="TAB_TRAIN.setMaxHours(5)">5h</button>
                <button type="button" class="btn-xs ok" onclick="TAB_TRAIN.setMaxHours(8)">8h (NRO)</button>
              </div>
            </div>
            <div class="form-field"><label>Giờ reset ngày mặc định (sau bảo trì 03:30–04:00)</label><input id="tDailyReset" type="time" value="${FMT.esc(cfg.daily_reset_time || "04:00")}" /></div>
          </div>
          <div class="toggle-row">
            <label class="chk-pill"><input type="checkbox" id="tAutoMaint" ${cfg.auto_detect_maintenance !== false ? "checked" : ""} /> 🛠 Tự đọc thông báo bảo trì trong game để reset giờ ngày</label>
            <label class="chk-pill"><input type="checkbox" id="tStopTarget" ${cfg.stop_on_target ? "checked" : ""} /> Tự dừng acc &amp; báo Telegram khi chạm mục tiêu</label>
          </div>
        </div>
      </div>`;
  },

  toggleSkill(id, btn) {
    APP_STATE.dirtyTabs.train = true;
    if (this._draftSkills.has(id)) { this._draftSkills.delete(id); btn.classList.remove("active"); }
    else { this._draftSkills.add(id); btn.classList.add("active"); }
  },
  toggleCharm(id, btn) {
    APP_STATE.dirtyTabs.train = true;
    if (this._draftCharms.has(id)) { this._draftCharms.delete(id); btn.classList.remove("active"); }
    else { this._draftCharms.add(id); btn.classList.add("active"); }
  },
  setMaxHours(h) {
    const inp = document.getElementById("tMaxHours");
    if (inp) { inp.value = h; APP_STATE.dirtyTabs.train = true; }
  },
  setKsPct(v) {
    const inp = document.getElementById("tKsSkipHp");
    if (inp) { inp.value = v; APP_STATE.dirtyTabs.train = true; }
  },
  filterMapSelect(query) {
    const sel = document.getElementById("tMapSel");
    const cur = parseInt(document.getElementById("tMapId")?.value, 10);
    if (sel) sel.innerHTML = NRO_CATALOG.renderMapOptions(Number.isFinite(cur) ? cur : 29, { query });
  },
  onMapSelChange(val) {
    const id = parseInt(val, 10);
    if (!Number.isFinite(id)) return;
    const inp = document.getElementById("tMapId");
    const hint = document.getElementById("tMapHint");
    if (inp) inp.value = id;
    if (hint) hint.textContent = "→ " + NRO_CATALOG.mapLabel(id);
    APP_STATE.dirtyTabs.train = true;
  },
  onMapIdInput(val) {
    const id = parseInt(val, 10);
    const sel = document.getElementById("tMapSel");
    const hint = document.getElementById("tMapHint");
    if (Number.isFinite(id)) {
      if (sel) sel.value = String(id);
      if (hint) hint.textContent = "→ " + NRO_CATALOG.mapLabel(id);
    }
    APP_STATE.dirtyTabs.train = true;
  },
  onAutoSplitToggle(checked) {
    APP_STATE.dirtyTabs.train = true;
    const zEl = document.getElementById("tZoneId");
    if (checked && zEl && parseInt(zEl.value, 10) >= 0) {
      zEl.value = -1;
      FMT.toast("Đã chuyển Khu Up về -1 để Tự tách khu liên acc hoạt động!", "info");
    }
  },
  onSwitchEmptyToggle(checked) {
    APP_STATE.dirtyTabs.train = true;
    if (!checked) return;
    const zEl = document.getElementById("tZoneId");
    const lockEl = document.getElementById("tLockZone");
    let adjusted = false;
    if (zEl && parseInt(zEl.value, 10) >= 0) { zEl.value = -1; adjusted = true; }
    if (lockEl && lockEl.checked) { lockEl.checked = false; adjusted = true; }
    if (adjusted) FMT.toast("Đã chuyển Khu Up về -1 và mở khóa khu để Đổi khu khi hết quái hoạt động!", "info");
  },

  async save() {
    const parseIdList = (elId) => (document.getElementById(elId)?.value || "")
      .split(/[,\s;]+/).map((x) => parseInt(x, 10)).filter((n) => Number.isFinite(n) && n > 0 && n <= 9999);
    const pickIds = parseIdList("tPickIds");
    const dropIds = parseIdList("tDropIds");
    const useIds = parseIdList("tUseIds");
    const maxHours = parseFloat(document.getElementById("tMaxHours")?.value || "0") || 0;
    const maxMins = maxHours > 0 ? Math.min(1440, Math.max(1, Math.round(maxHours * 60))) : 0;
    const applyAll = document.getElementById("tApplyMapAll")?.checked;
    if (applyAll) {
      const overridden = (APP_STATE.snapshot.accounts || [])
        .filter((r) => r.account && (
          r.account.farm_map_id >= 0 || r.account.farm_zone_id >= 0
          || r.account.goback_map_id >= 0 || r.account.goback_zone_id >= 0
        ))
        .map((r) => r.account.id);
      if (overridden.length) {
        try {
          await API.bulkUpdateAccounts({
            ids: overridden,
            farm_map_id: -1,
            farm_zone_id: -1,
            goback_map_id: -1,
            goback_zone_id: -1,
            goback_use_coords: false
          });
        } catch {}
      }
    }
    const ok = await APP_STATE.saveSettingsPatch({
      farm_map_id: parseInt(document.getElementById("tMapId").value, 10) || 29,
      farm_zone_id: parseInt(document.getElementById("tZoneId").value, 10),
      max_players_zone: parseInt(document.getElementById("tMaxPl").value, 10) || 3,
      min_mob_hp: parseInt(document.getElementById("tMinHp").value, 10) || 0,
      max_mob_hp: parseInt(document.getElementById("tMaxHp").value, 10) || 0,
      mob_kind_filter: document.getElementById("tMobKind").value || "all",
      target_mob_name: document.getElementById("tMobName").value.trim(),
      ks_skip_hp_pct: Math.max(0, Math.min(99, parseInt(document.getElementById("tKsSkipHp")?.value, 10) || 0)),
      lock_zone: document.getElementById("tLockZone").checked,
      switch_zone_when_empty: document.getElementById("tSwitchEmpty").checked,
      kilis_amulet_minutes: parseInt(document.getElementById("tKilisAmulet")?.value, 10) || 0,
      avoid_crowded: document.getElementById("tAvoidCrowd").checked,
      auto_split_zones: document.getElementById("tAutoSplit").checked,
      skip_super_mob: document.getElementById("tSkipSuper").checked,
      dodge_boss_pk: document.getElementById("tDodgeBoss").checked,

      train_mode: document.getElementById("tTrainMode").value,
      attack_pace_mode: document.getElementById("tPaceMode").value,
      attack_skill_mode: document.getElementById("tSkillMode").value,
      attack_skill_ids: Array.from(this._draftSkills || []),
      game_speed: parseFloat(document.getElementById("tGameSpd").value) || 1.0,
      char_speed: parseInt(document.getElementById("tCharSpd").value, 10) || 9,
      fast_attack_no_anim: document.getElementById("tNoAnim").checked,
      tele_to_mob_tdlt: document.getElementById("tTeleTdlt").checked,
      use_tdlt_if_have: document.getElementById("tUseTdlt").checked,
      auto_buy_tdlt: document.getElementById("tBuyTdlt").checked,

      goback_enabled: document.getElementById("tGbOn").checked,
      goback_use_coords: document.getElementById("tGbCoords").checked,
      goback_on_low_mp: document.getElementById("tGbLowMp").checked,
      goback_map_id: parseInt(document.getElementById("tGbMap").value, 10),
      goback_zone_id: parseInt(document.getElementById("tGbZone").value, 10),
      goback_x: parseInt(document.getElementById("tGbX").value, 10),
      goback_y: parseInt(document.getElementById("tGbY").value, 10),
      goback_mp_abs: parseInt(document.getElementById("tGbMpAbs").value, 10) || 0,
      goback_mp_pct: parseInt(document.getElementById("tGbMpPct").value, 10) || 0,

      eat_bean_hp_pct: parseInt(document.getElementById("tBeanHp").value, 10) || 0,
      eat_bean_mp_pct: parseInt(document.getElementById("tBeanMp").value, 10) || 0,
      eat_grape_stamina_pct: parseInt(document.getElementById("tGrapePct").value, 10) || 20,
      grape_preference: document.getElementById("tGrapePref").value,
      charm_duration: document.getElementById("tCharmDur").value,
      charm_item_ids: Array.from(this._draftCharms || []),
      potential_mode: document.getElementById("tPotMode").value,
      auto_eat_grape: document.getElementById("tAutoGrape").checked,
      auto_harvest_pea: document.getElementById("tHarvestPea").checked,
      auto_ask_clan_bean: document.getElementById("tClanBean").checked,
      auto_buy_charm: document.getElementById("tAutoCharm").checked,
      auto_up_potential: document.getElementById("tAutoPot").checked,
      auto_fusion_porata: document.getElementById("tAutoFusion").checked,

      auto_pick_gold: document.getElementById("tPickGold").checked,
      auto_pick_gems: document.getElementById("tPickGems").checked,
      keep_all_skh: document.getElementById("tKeepSkh").checked,
      pick_all: document.getElementById("tPickAll").checked,
      auto_store_house: document.getElementById("tStoreBox").checked,
      auto_sell_trash: document.getElementById("tSellTrash").checked,
      auto_drop_items: document.getElementById("tDropItems").checked,
      drop_item_ids: dropIds,
      auto_use_items: document.getElementById("tUseItems").checked,
      use_item_ids: useIds,
      use_item_interval_sec: parseInt(document.getElementById("tUseInterval").value, 10) || 600,
      auto_buy_gold_bar: document.getElementById("tBuyBar").checked,
      min_keep_stars: parseInt(document.getElementById("tMinStar").value, 10) || 3,
      gold_bar_threshold: parseInt(document.getElementById("tBarThr").value, 10) || 1900000000,
      pick_item_ids: pickIds,

      target_power: parseInt(document.getElementById("tTPow").value, 10) || 0,
      target_gold: parseInt(document.getElementById("tTGold").value, 10) || 0,
      max_online_minutes: maxMins,
      daily_reset_time: (document.getElementById("tDailyReset")?.value || "04:00").trim(),
      auto_detect_maintenance: document.getElementById("tAutoMaint").checked,
      stop_on_target: document.getElementById("tStopTarget").checked
    });
    if (ok) { APP_STATE.dirtyTabs.train = false; this._mounted = false; this.render(true); }
  }
};
