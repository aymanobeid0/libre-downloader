// Makes the Firefox version of the browser extension: the same files, with a
// manifest Firefox accepts (event-page background, add-on id, update feed).
//
//   node scripts/firefox-extension.mjs <out-dir>
//
// The add-on id must match FIREFOX_EXTENSION_ID in crates/ld-native-host,
// which lets it talk to the app.
import { cpSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const REPO = "aymanobeid0/libre-downloader";
export const FIREFOX_ID = "extension@libredownloader.org";
/** Signed copies update from here (written by scripts/publish-release.ps1). */
export const UPDATE_URL = `https://github.com/${REPO}/releases/download/updater/firefox-updates.json`;

export function firefoxManifest(chrome) {
  const m = structuredClone(chrome);
  delete m.key; // Chrome-only: fixes the Chrome extension id
  delete m.minimum_chrome_version;
  // Firefox runs background scripts as an event page, not a service worker.
  m.background = { scripts: [chrome.background.service_worker], type: chrome.background.type };
  m.browser_specific_settings = {
    gecko: {
      id: FIREFOX_ID,
      strict_min_version: "140.0",
      update_url: UPDATE_URL,
      // Everything goes to the app on this computer; nothing is collected.
      data_collection_permissions: { required: ["none"] },
    },
  };
  return m;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const out = process.argv[2];
  if (!out) throw new Error("usage: node scripts/firefox-extension.mjs <out-dir>");
  const src = new URL("../extension/", import.meta.url).pathname;
  rmSync(out, { recursive: true, force: true });
  cpSync(src, out, { recursive: true, filter: (p) => !p.includes("/tests") });
  const chrome = JSON.parse(readFileSync(join(src, "manifest.json"), "utf8"));
  writeFileSync(join(out, "manifest.json"), JSON.stringify(firefoxManifest(chrome), null, 2) + "\n");
  console.log(`Firefox extension in ${out}`);
}
