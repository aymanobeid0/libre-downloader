# Libre Downloader

A free, open-source download manager for the desktop, written in Rust.
Windows first, then Linux and macOS.

مدير تحميلات حر ومفتوح المصدر لسطح المكتب، مكتوب بلغة Rust. ويندوز أولاً، ثم لينكس وماك.

## Features (planned) · الميزات المخططة

- Multi-connection segmented downloads with dynamic splitting · تحميل متوازي متعدد الأجزاء
- Resume after network loss, crash or reboot · استئناف بعد الانقطاع أو إعادة التشغيل
- Queues, priorities, speed limits, categories, scheduling · طوابير وأولويات وحد سرعة وجدولة
- Browser integration (Chrome, Edge, Firefox) · تكامل مع المتصفح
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

Phase 1: the download engine (`ld-core`) and a command-line client (`ld`).
The background service and the desktop app come next.

## Try it · جرّبه

```sh
cargo build --release
./target/release/ld get https://example.com/big-file.zip            # 8 connections
./target/release/ld get URL -c 16 -d Downloads --sha256 <hex>        # more connections, verify
./target/release/ld info URL                                         # size, resumable?
```

Press Ctrl+C to pause; run the same command again to resume.
اضغط Ctrl+C للإيقاف المؤقت، وشغّل نفس الأمر مرة ثانية للاستئناف.

## Repository layout

| Path | What |
| --- | --- |
| `crates/ld-core` | Download engine: probe, segments, dynamic splitting, resume, retries, checksum |
| `crates/ld-cli` | `ld` command-line client |
| `docs/` | Architecture document |

## License

[MIT](LICENSE)
