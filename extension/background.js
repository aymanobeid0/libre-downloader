// Libre Downloader browser extension: hands downloads to the desktop app
// through the native messaging host (`ld-native-host`).

import { HOST, loadSettings, shouldCapture } from "./settings.js";

const t = (key, ...subs) => chrome.i18n.getMessage(key, subs) || key;

/** URLs we gave back to the browser after a failure; don't catch them again. */
const giveBack = new Set();

function send(msg) {
  return chrome.runtime.sendNativeMessage(HOST, msg);
}

async function cookieHeader(url) {
  try {
    const list = await chrome.cookies.getAll({ url });
    return list.map((c) => `${c.name}=${c.value}`).join("; ") || undefined;
  } catch {
    return undefined;
  }
}

/** Send one download to the app. Throws with a readable message on failure. */
async function handOver(url, { referrer, fileName } = {}) {
  let reply;
  try {
    reply = await send({
      type: "add",
      url,
      referrer: referrer || undefined,
      file_name: fileName || undefined,
      cookies: await cookieHeader(url),
      user_agent: navigator.userAgent,
    });
  } catch (e) {
    // The host is not registered, or failed to start.
    throw new Error(t("errNoHost"));
  }
  if (!reply?.ok) throw new Error(reply?.error || t("errNoHost"));
  return reply;
}

function notify(title, message) {
  chrome.notifications.create({ type: "basic", iconUrl: "icons/icon128.png", title, message });
}

const baseName = (p) => String(p || "").split(/[\\/]/).pop();

async function take(item) {
  const url = item.finalUrl || item.url;
  // Stop the browser's own copy first so the file isn't fetched twice.
  await chrome.downloads.cancel(item.id).catch(() => {});
  await chrome.downloads.erase({ id: item.id }).catch(() => {});
  try {
    const r = await handOver(url, { referrer: item.referrer, fileName: baseName(item.filename) });
    notify(t("sentTitle"), r.file_name || baseName(item.filename) || url);
  } catch (e) {
    // Never lose a download: give it back to the browser.
    giveBack.add(url);
    chrome.downloads.download({ url }).catch(() => {});
    notify(t("failedTitle"), e.message);
  }
}

chrome.downloads.onDeterminingFilename.addListener((item, suggest) => {
  const url = item.finalUrl || item.url;
  if (item.byExtensionId === chrome.runtime.id || giveBack.has(url)) {
    giveBack.delete(url);
    suggest();
    return;
  }
  loadSettings().then((s) => {
    // A taken download is cancelled, so it needs no filename.
    if (shouldCapture(item, s)) take(item);
    else suggest();
  });
  return true; // answering asynchronously
});

// Right-click menu on links and media.
chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: "ld-download",
    title: t("menuDownload"),
    contexts: ["link", "video", "audio"],
  });
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId !== "ld-download") return;
  const url = info.linkUrl || info.srcUrl;
  if (!url) return;
  try {
    const r = await handOver(url, { referrer: info.pageUrl || tab?.url });
    notify(t("sentTitle"), r.file_name || url);
  } catch (e) {
    notify(t("failedTitle"), e.message);
  }
});

// Badge shows when capturing is switched off.
async function refreshBadge() {
  const s = await loadSettings();
  chrome.action.setBadgeText({ text: s.enabled ? "" : t("badgeOff") });
  chrome.action.setBadgeBackgroundColor({ color: "#8a94a6" });
}
chrome.storage.onChanged.addListener(refreshBadge);
chrome.runtime.onStartup.addListener(refreshBadge);
refreshBadge();
