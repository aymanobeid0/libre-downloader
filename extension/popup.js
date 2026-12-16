import { ext } from "./api.js";
import { DEFAULTS, HOST, loadSettings, saveSettings } from "./settings.js";

const t = (k) => ext.i18n.getMessage(k) || k;
// Follow the language the messages came from (ar → right to left).
const lang = t("langCode");
document.documentElement.lang = lang;
document.documentElement.dir = lang === "ar" ? "rtl" : "ltr";
for (const el of document.querySelectorAll("[data-i18n]")) el.textContent = t(el.dataset.i18n);

const $ = (id) => document.getElementById(id);

async function checkHost() {
  const box = $("status");
  try {
    const r = await ext.runtime.sendNativeMessage(HOST, { type: "ping" });
    box.className = `status ${r?.service_running ? "ok" : "idle"}`;
    $("status-text").textContent = t(r?.service_running ? "statusOk" : "statusIdle");
  } catch {
    box.className = "status missing";
    $("status-text").textContent = t("statusMissing");
    $("help").hidden = false;
  }
}

// Firefox may install us without access to sites; downloads and the video
// button need it, and only a click in the popup may ask for it.
const ALL_SITES = { origins: ["<all_urls>"] };
async function checkAccess() {
  if (!ext.permissions || (await ext.permissions.contains(ALL_SITES))) return;
  $("access").hidden = false;
  $("grant").onclick = async () => {
    if (await ext.permissions.request(ALL_SITES)) $("access").hidden = true;
  };
}

async function init() {
  const s = await loadSettings();
  $("enabled").checked = s.enabled;
  $("videoButton").checked = s.videoButton;
  $("videoButton").onchange = (e) => saveSettings({ videoButton: e.target.checked });
  $("minSize").value = s.minSizeMB;
  $("exts").value = s.exts;
  $("enabled").addEventListener("change", (e) => saveSettings({ enabled: e.target.checked }));
  $("minSize").addEventListener("change", (e) => saveSettings({ minSizeMB: Math.max(0, Number(e.target.value) || 0) }));
  $("exts").addEventListener("change", (e) => saveSettings({ exts: e.target.value }));
  $("reset").addEventListener("click", async () => {
    await saveSettings(DEFAULTS);
    init();
  });
  $("open").addEventListener("click", () => ext.runtime.sendNativeMessage(HOST, { type: "open_app" }).catch(() => {}));
  checkHost();
  checkAccess();
}

init();
