// HTTP API client, SSE realtime listener & compact formatters
window.API = {
  async req(path, method = "GET", body = null) {
    const opts = { method, headers: {} };
    if (body !== null) {
      opts.headers["Content-Type"] = "application/json";
      opts.body = JSON.stringify(body);
    }
    const res = await fetch(path, opts);
    const data = await res.json().catch(() => ({ ok: false, error: `HTTP ${res.status}` }));
    if (!res.ok && data && data.error) throw new Error(data.error);
    return data;
  },
  getState: () => API.req("/api/state"),
  saveAccount: (acc) => API.req("/api/accounts", "POST", acc),
  importAccounts: (text, default_server, default_map_id) =>
    API.req("/api/accounts/import", "POST", { text, default_server, default_map_id }),
  deleteAccounts: (ids) => API.req("/api/accounts/bulk-delete", "POST", { ids }),
  bulkUpdateAccounts: (payload) => API.req("/api/accounts/bulk-update", "POST", payload),
  startAccounts: (payload) => API.req("/api/accounts/start", "POST", payload),
  stopAccounts: (payload) => API.req("/api/accounts/stop", "POST", payload),
  switchMode: (account_id, headless) => API.req("/api/accounts/switch-mode", "POST", { account_id, headless }),
  openSoi: (account_id) => API.req("/api/accounts/soi", "POST", { account_id }),
  saveSettings: (cfg) => API.req("/api/settings", "POST", cfg),
  saveServers: (list) => API.req("/api/servers", "POST", list),
  importProxies: (text, default_type) => API.req("/api/proxies/import", "POST", { text, default_type }),
  checkProxies: () => API.req("/api/proxies/check", "POST", {}),
  deleteProxies: (payload) => API.req("/api/proxies/delete", "POST", payload),
  testFlashProxy: (cfg) => API.req("/api/flashproxy/test", "POST", cfg),
  rotateFlashAccount: (account_id) => API.req("/api/flashproxy/rotate", "POST", { account_id }),
  rotateFlashAll: () => API.req("/api/flashproxy/rotate-all", "POST", {}),
  testCaptcha: (api_key, url) => API.req("/api/captcha/test", "POST", { api_key, url }),
  manualCaptcha: (account_id, answer) => API.req("/api/captcha/manual", "POST", { account_id, answer }),
  testTelegram: (token, chat_id) => API.req("/api/telegram/test", "POST", { token, chat_id }),
  hotAction: (account_id, action, params = {}) => API.req("/api/action", "POST", { account_id, action, params }),
  checkUpdate: (force = false) => API.req(`/api/update/check${force ? "?force=1" : ""}`),
  applyUpdate: (download_url, version) => API.req("/api/update/apply", "POST", { download_url, version })
};

window.FMT = {
  esc(s) {
    return String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  },
  num(v) {
    const n = Number(v || 0);
    if (!Number.isFinite(n)) return "0";
    if (Math.abs(n) >= 1e9) return (n / 1e9).toFixed(2) + "B";
    if (Math.abs(n) >= 1e6) return (n / 1e6).toFixed(1) + "M";
    if (Math.abs(n) >= 1e3) return (n / 1e3).toFixed(1) + "K";
    return Math.round(n).toLocaleString("vi-VN");
  },
  dur(sec) {
    const s = Math.max(0, Math.floor(Number(sec || 0)));
    if (s <= 0) return "—";
    const d = Math.floor(s / 86400);
    const h = Math.floor((s % 86400) / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    if (d > 0) return `${d}n ${h}g`;
    if (h > 0) return `${h}g ${m}p`;
    if (m > 0) return `${m}p ${r}s`;
    return `${r}s`;
  },
  toast(msg, kind = "info") {
    const stack = document.getElementById("toastStack");
    if (!stack) return;
    const el = document.createElement("div");
    el.className = `toast toast-${kind}`;
    el.textContent = msg;
    stack.appendChild(el);
    setTimeout(() => { el.remove(); }, 3400);
  }
};
