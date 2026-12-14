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
async function handOver(url, { referrer, fileName, mediaFormat, type = "add" } = {}) {
  let reply;
  try {
    reply = await send({
      type,
      url,
      referrer: referrer || undefined,
      file_name: fileName || undefined,
      media_format: mediaFormat || undefined,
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
    // The app opens a window for the download, so no notification on success.
    await handOver(url, { referrer: item.referrer, fileName: baseName(item.filename) });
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
    await handOver(url, { referrer: info.pageUrl || tab?.url });
  } catch (e) {
    notify(t("failedTitle"), e.message);
  }
});

// The video button (video.js) asks for qualities and sends the chosen one.
chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (!sender.tab || !/^https?:/i.test(msg?.url || "")) return;
  const page = sender.tab.url;
  let job;
  if (msg.type === "ld-probe") job = handOver(msg.url, { type: "probe", referrer: page });
  else if (msg.type === "ld-add")
    job = handOver(msg.url, { referrer: msg.referrer || page, fileName: msg.file_name, mediaFormat: msg.media_format });
  else return;
  job.then(
    (r) => reply(r),
    (e) => reply({ ok: false, error: e.message }),
  );
  return true; // answering asynchronously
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

// After the app updates, it copies the new extension files over the folder the
// browser loaded us from. An unpacked extension only re-reads its files when
// reloaded, so reload once when the app's version differs from ours.
async function followAppVersion() {
  try {
    const self = await chrome.management.getSelf();
    if (self.installType !== "development") return; // store installs update themselves
    const reply = await send({ type: "ping" });
    const mine = chrome.runtime.getManifest().version;
    if (!reply?.ok || !reply.version || reply.version === mine) return;
    // Once per app version: if the files haven't changed yet, don't loop.
    const { reloadedFor } = await chrome.storage.local.get("reloadedFor");
    if (reloadedFor === reply.version) return;
    await chrome.storage.local.set({ reloadedFor: reply.version });
    chrome.runtime.reload();
  } catch {
    // No app installed or not reachable: nothing to follow.
  }
}
followAppVersion();
