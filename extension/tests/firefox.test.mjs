// Firefox has no downloads.onDeterminingFilename. Run: node extension/tests/firefox.test.mjs
// Firefox-like API: no onDeterminingFilename. Checks a matching download is
// cancelled and handed to the app, and the browser's own downloads are left.
const calls = [];
const ev = () => { const l = []; return { addListener: (f) => l.push(f), fire: (...a) => l.map((f) => f(...a)), l }; };
const created = ev();
globalThis.browser = {
  i18n: { getMessage: (k) => k },
  runtime: { id: "me", sendNativeMessage: async (h, m) => (calls.push(["native", m.type, m.url]), { ok: true, version: "x" }),
    onInstalled: ev(), onStartup: ev(), onMessage: ev(), getManifest: () => ({ version: "x" }), reload() {} },
  storage: { local: { get: async (d) => (typeof d === "string" ? {} : d), set: async () => {} }, onChanged: ev() },
  cookies: { getAll: async () => [] },
  downloads: { onCreated: created, cancel: async (id) => calls.push(["cancel", id]), erase: async () => {}, download: async () => {} },
  contextMenus: { create() {}, onClicked: ev() },
  action: { setBadgeText() {}, setBadgeBackgroundColor() {} },
  notifications: { create: (o) => calls.push(["notify", o.message]) },
  management: { getSelf: async () => ({ installType: "normal" }) },
};
globalThis.navigator ??= { userAgent: "test" };
await import("../background.js");
created.fire({ id: 1, url: "https://x/big.zip", filename: "/d/big.zip", totalBytes: 5e7 });
created.fire({ id: 2, url: "https://x/page.html", filename: "/d/page.html", totalBytes: 5e7 });
created.fire({ id: 3, url: "https://x/mine.zip", filename: "/d/mine.zip", totalBytes: 5e7, byExtensionId: "me" });
await new Promise((r) => setTimeout(r, 50));
console.log(JSON.stringify(calls));
const ok = calls.some((c) => c[0] === "cancel" && c[1] === 1) && calls.some((c) => c[1] === "add" && c[2] === "https://x/big.zip")
  && !calls.some((c) => c[1] === 2 || c[1] === 3);
console.log(ok ? "firefox path OK" : "FAIL"); process.exit(ok ? 0 : 1);
