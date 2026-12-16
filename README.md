<div align="center">
  <img src="app/src-tauri/icons/128x128.png" alt="Libre Downloader" width="72" />
  <h1>Libre Downloader</h1>
  <p>
    <strong>A fast, free, open-source download manager for Windows, Linux, and macOS — built with Rust and Tauri.</strong><br />
    مدير تحميلات سريع، حر ومفتوح المصدر لويندوز ولينكس وماك — مبني بلغة Rust وTauri.
  </p>
  <p>
    <a href="https://github.com/aymanobeid0/libre-downloader/releases/latest">
      <img src="https://img.shields.io/github/v/release/aymanobeid0/libre-downloader?style=flat-square&color=10b48a" alt="Latest Release" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT License" />
    </a>
    <img src="https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-informational?style=flat-square" alt="Platforms" />
    <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%202-orange?style=flat-square" alt="Built with Rust + Tauri 2" />
  </p>
</div>

<p align="center">
  <img src="docs/screenshots/app-main.png" alt="Libre Downloader main desktop interface" width="850" />
</p>

---

## Features · الميزات

- **Multi-connection segmented downloads** with dynamic splitting · تحميل متوازي متعدد الأجزاء مع تقسيم ديناميكي
- **Reliable resume** after network loss, crash, or reboot · استئناف حقيقي بعد الانقطاع أو إعادة التشغيل
- **Expired link refresh** without losing already downloaded progress · تجديد الروابط المنتهية مع الحفاظ على ما تم تحميله
- **Queues, priorities, speed limits, and categories** · طوابير وأولويات وحد سرعة وتصنيفات تلقائية
- **Download scheduling** (time window, weekdays, sleep or shut down when done) · جدولة التحميل مع السكون أو الإطفاء التلقائي
- **Browser integration** for Chrome, Edge, Brave, and Firefox (with cookies & referer forwarding) · تكامل مع المتصفحات
- **One-click video & audio downloads** from web pages via auto-managed `yt-dlp`, `ffmpeg`, and `Deno` · تحميل الفيديو والصوت بجودات متعددة
- **HTTP/SOCKS5 proxy** (system, none, or manual) and **`ftp://`** with resume (`REST`) · دعم البروكسي وFTP
- **Checksum verification** (`SHA-256`, `MD5`) · التحقق من سلامة الملفات
- **Bilingual UI**: native English and Arabic (full **RTL**) with Light & Dark themes · واجهة عربية أصلية (RTL) وإنجليزية
- **Lightweight architecture**: Rust background daemon (`ld-daemon`), Tauri 2 desktop UI, and `ld` CLI · معمارية خفيفة مع خدمة خلفية وواجهة أوامر

---

## Screenshots · لقطات الشاشة

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/download-progress.png" alt="Multi-connection download progress window" /><br />
      <sub><strong>Segmented download window</strong> — live speed, 8 connections, segment bar, and expired-link refresh</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/browser-video-picker.jpg" alt="Browser extension video quality picker" /><br />
      <sub><strong>Browser video picker</strong> — hover any video to choose MP4 quality or M4A/MP3 audio</sub>
    </td>
  </tr>
  <tr>
    <td align="center" colspan="2">
      <img src="docs/screenshots/app-arabic-rtl.png" alt="Native Arabic RTL interface" width="760" /><br />
      <sub><strong>Native Arabic (RTL) interface</strong> — full bilingual support in both the desktop app and browser extension</sub>
    </td>
  </tr>
</table>

---

## Install · التثبيت

Download the latest installer for your system from [Releases](https://github.com/aymanobeid0/libre-downloader/releases):

| System | File |
| --- | --- |
| Windows 10/11 | `LibreDownloader_<version>_x64.msi`, or `_x64-setup.exe` (no admin rights) |
| Ubuntu, Debian, Mint | `LibreDownloader_<version>_amd64.deb` (`sudo apt install ./LibreDownloader_*.deb`) |
| Fedora, openSUSE | `LibreDownloader_<version>_x86_64.rpm` (`sudo dnf install ./LibreDownloader_*.rpm`) |
| macOS 11+ (Apple silicon & Intel) | `LibreDownloader_<version>_universal.dmg` |

The app updates itself on every system: it checks for new versions on start and in **Settings → About** (on Linux it asks for your password to install the package).

> **macOS note:** The app is not notarized by Apple yet, so on first launch macOS may say it "cannot verify" it. Open it once via **System Settings → Privacy & Security → Open Anyway** (or right-click the app → **Open**).

### Browser extension · إضافة المتصفح

- **Chrome, Edge, Brave:** Open **Settings → Browser extension** in the app to see the folder path (`%APPDATA%\LibreDownloader\extension` on Windows), then load it once in `chrome://extensions` with **Developer mode** → **Load unpacked**. The app keeps that folder updated on every start and the extension reloads itself after updates.
- **Firefox:** Open `LibreDownloader-firefox-<version>.xpi` from the release in Firefox and accept. It updates itself automatically.

Publishing a release: see [docs/RELEASING.md](docs/RELEASING.md).

---

## Videos · الفيديو

Hover a video in the browser and click the green **Download** badge to pick a quality (`1080p`, `720p`, ... or audio as `M4A`/`MP3`), or paste a video page link in **Add URL**.

This uses [yt-dlp](https://github.com/yt-dlp/yt-dlp), which works with YouTube and many other sites. The service downloads `yt-dlp` into its data folder (`tools/`) the first time and updates it on each start. It also fetches `ffmpeg` once (to join video and audio) unless the system already has it, and the Deno JavaScript runtime for YouTube.

Video downloads pause and resume like any other. The badge can be turned off in the extension's popup. *(Chrome Web Store doesn't allow YouTube downloaders, so the Chromium extension is loaded unpacked.)*

---

## Schedule, Proxy & FTP · الجدولة والبروكسي وFTP

All three are configurable from the app's **Settings** page (or `config.toml` in the data folder):

- **Schedule:** When enabled, queued downloads only start inside your configured time window (e.g. `02:00` to `08:00`, on chosen days; windows can cross midnight). When the window ends, running downloads return to the queue and continue next time. After a scheduled run finishes, the computer can sleep or shut down (Windows shows a 60-second warning; `shutdown /a` cancels it).
- **Proxy:** **System** uses OS proxy settings, **None** connects directly, and **Manual** accepts `http://host:port` or `socks5://host:port` (`user:password@` supported). The local service and the extension never use the proxy.
- **FTP:** `ftp://user:password@host/path/file` (anonymous when no user is given). Single connection, resumed with `REST`. FTP links bypass the proxy.

---

## CLI & Background Service · سطر الأوامر والخدمة الخلفية

```sh
cargo build --release
./target/release/ld get https://example.com/big-file.zip            # 8 connections
./target/release/ld get URL -c 16 -d Downloads --sha256 <hex>        # more connections, verify
./target/release/ld info URL                                         # size, resumable?
```

Press `Ctrl+C` to pause; run the same command again to resume.
اضغط `Ctrl+C` للإيقاف المؤقت، وشغّل نفس الأمر مرة ثانية للاستئناف.

### With `ld-daemon` · مع الخدمة الخلفية

```sh
./target/release/ld-daemon            # keep it running (Ctrl+C stops it; downloads resume next start)
./target/release/ld add URL           # queue a download
./target/release/ld add URL -p 10     # higher priority starts first
./target/release/ld list
./target/release/ld pause 3
./target/release/ld resume 3
./target/release/ld rm 3 --delete-file
```

Settings live in `config.toml` in the data folder (`%APPDATA%\LibreDownloader` on Windows): `max_parallel` (default `3`), `connections` (`8`), `speed_limit` in bytes/s (`0` = unlimited), `download_dir`, and `port` (`47615`).

---

## Build from Source · البناء من المصدر

Needs **Node.js 22+** and **Rust** (1.88+). On Linux, also install the WebKitGTK 4.1 development packages.

```sh
cargo build --release -p ld-daemon      # the app starts this service when it is not running
cd app
npm install
npm run tauri dev                        # or: npm run tauri build
```

The app looks for `ld-daemon` next to its own executable, then `LD_DAEMON`, then `PATH`. Closing the window hides it to the system tray while downloads keep running in the service.

To work on the UI in a browser instead, run the daemon with `LD_DEV_ORIGIN=http://localhost:1420` and start `npm run dev` with `VITE_LD_TOKEN=<contents of the api-token file>`.

### Browser extension from source

1. Put `ld-native-host` next to `ld-daemon` and run `ld-native-host install` once (the desktop app also does this every time it starts).
2. Open `chrome://extensions` (or `edge://extensions`), turn on **Developer mode**, click **Load unpacked**, and pick the folder shown in **Settings → Browser extension** (or `extension/` from a source checkout).

Downloads of matching file types (default: archives, programs, video, audio, PDF; over 1 MB) go to Libre Downloader with the page's cookies and referer so authenticated links still work. Right-click any link for **"Download with Libre Downloader"**. If the app cannot accept a download, the browser falls back to downloading normally. Rules test: `node extension/tests/rules.test.mjs`.

---

## Architecture · المعمارية

A background service (`ld-daemon`) owns all downloads; the Tauri desktop app, the CLI, and the browser extension are clients of its local API. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

| Layer | Choice |
| --- | --- |
| Engine | Rust, `tokio`, `reqwest` + `rustls` |
| Storage | SQLite (`sqlx`) |
| Service API | `axum` (REST + WebSocket, localhost only) |
| Desktop UI | Tauri 2, React, TypeScript, React Router, Zustand, TanStack Query, `react-i18next` |
| Browser | WebExtension (MV3) + Native Messaging |

### Repository layout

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
| `docs/` | Architecture, releasing docs, and screenshots |

---

## License

[MIT](LICENSE)
