// Kho trạng thái toàn cục Web QLTK
window.APP_STATE = {
  activeTab: "accounts",
  snapshot: { accounts: [], servers: [], proxies: [], settings: {}, summary: {}, logs: [] },
  selectedIds: new Set(),
  logFilter: "ALL",
  logSearch: "",
  dirtyTabs: { train: false, proxies: false, settings: false },

  setSnapshot(snap) {
    this.snapshot = snap || this.snapshot;
    const valid = new Set((this.snapshot.accounts || []).map((r) => r.account.id));
    for (const id of Array.from(this.selectedIds)) {
      if (!valid.has(id)) this.selectedIds.delete(id);
    }
  },

  collectLiveSkills() {
    const map = new Map();
    for (const row of this.snapshot.accounts || []) {
      for (const sk of row.runtime?.learned_skills || []) {
        if (!map.has(sk.id)) map.set(sk.id, sk);
      }
    }
    return Array.from(map.values()).sort((a, b) => a.id - b.id);
  },

  async saveSettingsPatch(patch, silent = false) {
    const merged = Object.assign({}, this.snapshot.settings || {}, patch);
    try {
      const res = await API.saveSettings(merged);
      if (res && res.settings) this.snapshot.settings = res.settings;
      if (!silent) FMT.toast("Đã lưu & đồng bộ ngay tới toàn dàn acc!", "success");
      return true;
    } catch (e) {
      FMT.toast("Lỗi lưu cài đặt: " + e.message, "error");
      return false;
    }
  }
};
