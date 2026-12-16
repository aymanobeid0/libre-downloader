# Libre Downloader

A free, open-source download manager for the desktop, written in Rust, for
Windows, Linux and macOS.

مدير تحميلات حر ومفتوح المصدر لسطح المكتب، مكتوب بلغة Rust، لويندوز ولينكس وماك.

## Features (planned) · الميزات المخططة

- Multi-connection segmented downloads with dynamic splitting · تحميل متوازي متعدد الأجزاء
- Resume after network loss, crash or reboot · استئناف بعد الانقطاع أو إعادة التشغيل
- Queues, priorities, speed limits, categories, scheduling · طوابير وأولويات وحد سرعة وجدولة
- Browser integration (Chrome, Edge, Brave, Firefox) · تكامل مع المتصفح
- Checksum verification (SHA-256, MD5) · التحقق من سلامة الملف
- Bilingual UI: Arabic (RTL) and English · واجهة عربي وإنجليزي

## Architecture · المعمارية

A background service (`ld-daemon`) owns all downloads; the Tauri desktop app,
the CLI and the browser extension are clients of its local API.
See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

| Layer | Choice |
| --- | --- |
| Engine | Rust, tokio, reqwest + rustls |
| Storage | SQLite (sqlx) |
| Service API | axum (REST + WebSocket, localhost only) |
| Desktop UI | Tauri 2, React, TypeScript, React Router, Zustand, TanStack Query, react-i18next |
| Browser | WebExtension (MV3) + Native Messaging |

## Status · الحالة

Phase 5: a download schedule (time window, days, sleep or shut down when done),
proxy settings (system, none, or a manual HTTP/SOCKS5 proxy) and `ftp://` links
with resume. The browser extension (Chrome, Edge, Brave, Firefox) hands downloads to the
desktop app (Tauri + React, Arabic/English with RTL), which runs on the
background service (`ld-daemon`). Also the `ld` command-line client.

## Install · التثبيت

From [Releases](https://github.com/aymanobeid0/libre-downloader/releases):

| System | File |
| --- | --- |
| Windows 10/11 | `LibreDownloader_<version>_x64.msi`, or `_x64-setup.exe` (no admin rights) |
| Ubuntu, Debian, Mint | `LibreDownloader_<version>_amd64.deb` (`sudo apt install ./LibreDownloader_*.deb`) |
| Fedora, openSUSE | `LibreDownloader_<version>_x86_64.rpm` (`sudo dnf install ./LibreDownloader_*.rpm`) |
| macOS 11+ (Apple silicon and Intel) | `LibreDownloader_<version>_universal.dmg` |

The app updates itself on every system: it offers new versions on start and in
Settings → About (on Linux it asks for your password to install the package).

**macOS:** the app is not notarized by Apple yet, so the first time macOS says
it "cannot verify" it. Open it once from System Settings → Privacy & Security
→ "Open Anyway" (or right-click the app → Open).

**Browser extension.**
- *Chrome, Edge, Brave:* Settings → Browser extension shows the folder to load
  it from with "Load unpacked" (`%APPDATA%\LibreDownloader\extension` on
  Windows). The app refreshes that folder on every start and the extension
  reloads itself after an update, so it is loaded once.
- *Firefox:* open `LibreDownloader-firefox-<version>.xpi` from the release in
  Firefox and accept. It updates itself.

Publishing a version: [docs/RELEASING.md](docs/RELEASING.md).

## Try it · جرّبه

```sh
cargo build --release
./target/release/ld get https://example.com/big-file.zip            # 8 connections
./target/release/ld get URL -c 16 -d Downloads --sha256 <hex>        # more connections, verify
./target/release/ld info URL                                         # size, resumable?
```

Press Ctrl+C to pause; run the same command again to resume.
اضغط Ctrl+C للإيقاف المؤقت، وشغّل نفس الأمر مرة ثانية للاستئناف.

### With the background service · مع الخدمة الخلفية

```sh
./target/release/ld-daemon            # keep it running (Ctrl+C stops it; downloads resume next start)
./target/release/ld add URL           # queue a download
./target/release/ld add URL -p 10     # higher priority starts first
./target/release/ld list
./target/release/ld pause 3
./target/release/ld resume 3
./target/release/ld rm 3 --delete-file
```

Settings live in `config.toml` in the data folder
(`%APPDATA%\LibreDownloader` on Windows): `max_parallel` (default 3),
`connections` (8), `speed_limit` in bytes/s (0 = none), `download_dir`, `port` (47615).

### Desktop app · الواجهة

Needs Node.js 22+ and Rust. On Linux also the WebKitGTK 4.1 dev packages.

```sh
cargo build --release -p ld-daemon      # the app starts this service when it is not running
cd app
npm install
npm run tauri dev                        # or: npm run tauri build
```

The app looks for `ld-daemon` next to its own exe, then `LD_DAEMON`, then PATH.
Closing the window hides it to the tray; downloads keep going in the service.

To work on the UI in a browser instead, run the daemon with
`LD_DEV_ORIGIN=http://localhost:1420` and start `npm run dev` with
`VITE_LD_TOKEN=<contents of the api-token file>`.

### Browser extension · إضافة المتصفح

1. Put `ld-native-host` next to `ld-daemon` and run `ld-native-host install` once
   (the desktop app also does this every time it starts).
2. Open `chrome://extensions` (or `edge://extensions`), turn on Developer mode,
   click "Load unpacked" and pick the folder shown in Settings → Browser
   extension (`install` copies the shipped `extension/` there and keeps it up
   to date; from a source checkout, pick `extension/` itself).

Downloads of the listed file types (default: archives, programs, video, audio,
PDF; over 1 MB) go to Libre Downloader with the page's cookies and referer, so
links that need a sign-in still work. Right-click a link for
"Download with Libre Downloader". If the app can't take a download, the browser
downloads it as usual. Rules test: `node extension/tests/rules.test.mjs`.

### Schedule, proxy, FTP · الجدولة والبروكسي وFTP

All three are in the app's Settings page (or `config.toml` in the data folder).

- **Schedule.** When on, queued downloads only start inside the window (for
  example 02:00 to 08:00, on the days you pick; a window may cross midnight).
  When the window ends, running downloads go back to the queue and continue
  next time. After a scheduled run finishes, the computer can sleep or shut
  down (Windows shows a 60-second warning; `shutdown /a` cancels it).
- **Proxy.** "System" uses the OS proxy settings, "None" connects directly,
  "Manual" takes `http://host:port` or `socks5://host:port`
  (`user:password@` allowed). The local service and the extension never use it.
- **FTP.** `ftp://user:password@host/path/file` (anonymous without a user).
  One connection, resumed with `REST`. FTP links don't use the proxy.

### Videos · الفيديو

Hover a video in the browser and click the green **Download** badge to pick a
quality (1080p, 720p, ... or audio as M4A/MP3); or paste a video page link in
"Add URL". This uses [yt-dlp](https://github.com/yt-dlp/yt-dlp), which works
with YouTube and many other sites. The service downloads yt-dlp into its data
folder (`tools/`) the first time and updates it on each start. It also
fetches ffmpeg once (to join video and audio) unless the system already has
it, and for YouTube the Deno JavaScript runtime.
Video downloads pause and resume like any other. The badge can be turned off
in the extension's popup. (Chrome's web store doesn't allow YouTube
downloaders, so the extension is loaded unpacked.)

## Repository layout

| Path | What |
| --- | --- |
| `crates/ld-core` | Download engine: probe, segments, dynamic splitting, resume, retries, checksum |
| `crates/ld-protocol` | Types shared by the daemon and its clients; settings and data folder |
| `crates/ld-store` | SQLite storage (`library.db`) |
| `crates/ld-daemon` | Background service: queue, priorities, speed limits, REST + WebSocket API |
| `crates/ld-cli` | `ld` command-line client |
| `crates/ld-native-host` | Native messaging host: browser extension → daemon; registers itself with the browsers |
| `extension/` | Browser extension (Manifest V3); `scripts/firefox-extension.mjs` makes the Firefox version |
| `app/` | Desktop app: React UI (`src/`) and Tauri shell (`src-tauri/`, its own Cargo workspace) |
| `docs/` | Architecture document |

## License

[MIT](LICENSE)
