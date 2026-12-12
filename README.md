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

Phase 0: project setup. No release yet.

## License

[MIT](LICENSE)
