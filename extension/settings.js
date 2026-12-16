// Capture rules, shared by the background worker and the popup.

import { ext } from "./api.js";

export const HOST = "org.libredownloader.host";

export const DEFAULTS = {
  enabled: true,
  videoButton: true,
  minSizeMB: 1,
  exts: [
    "zip rar 7z tar gz xz bz2 zst",
    "iso img exe msi dmg pkg deb rpm apk appimage",
    "mp4 mkv avi mov webm wmv flv m4v",
    "mp3 flac wav m4a aac ogg opus",
    "pdf epub",
  ].join(" "),
};

export async function loadSettings() {
  return { ...DEFAULTS, ...(await ext.storage.local.get(DEFAULTS)) };
}

export function saveSettings(patch) {
  return ext.storage.local.set(patch);
}

/** "zip, .RAR  7z" -> Set {"zip","rar","7z"} */
export function extSet(text) {
  return new Set(
    String(text)
      .toLowerCase()
      .split(/[\s,;]+/)
      .map((e) => e.replace(/^\./, ""))
      .filter(Boolean),
  );
}

export function extOf(name) {
  const base = String(name).split(/[\\/]/).pop().split(/[?#]/)[0];
  const dot = base.lastIndexOf(".");
  return dot > 0 ? base.slice(dot + 1).toLowerCase() : "";
}

/**
 * Should this browser download go to Libre Downloader?
 * `item` is a chrome.downloads.DownloadItem (filename may be a full path).
 */
export function shouldCapture(item, s) {
  if (!s.enabled || item.incognito) return false;
  const url = item.finalUrl || item.url || "";
  if (!/^https?:/i.test(url)) return false; // blob:, data:, file: stay in the browser
  const ext = extOf(item.filename || "") || extOf(new URL(url).pathname);
  if (!extSet(s.exts).has(ext)) return false;
  const min = Number(s.minSizeMB) * 1024 * 1024;
  if (item.totalBytes > 0 && item.totalBytes < min) return false;
  return true;
}
