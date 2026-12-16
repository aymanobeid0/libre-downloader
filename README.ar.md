<div align="center">
  <img src="app/src-tauri/icons/128x128.png" alt="Libre Downloader" width="72" />
  <h1>Libre Downloader</h1>
  <p dir="rtl">
    <strong>مدير تحميلات سريع، حر ومفتوح المصدر لأنظمة Windows وLinux وmacOS — مبني بلغة Rust وTauri.</strong>
  </p>
  <p>
    <a href="https://github.com/aymanobeid0/libre-downloader/releases/latest">
      <img src="https://img.shields.io/github/v/release/aymanobeid0/libre-downloader?style=flat-square&color=10b48a" alt="أحدث إصدار" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="رخصة MIT" />
    </a>
    <img src="https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-informational?style=flat-square" alt="الأنظمة المدعومة" />
    <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%202-orange?style=flat-square" alt="مبني بـ Rust + Tauri 2" />
  </p>
  <p>
    <a href="README.md">English</a> · <strong>العربية</strong>
  </p>
</div>

<p align="center">
  <img src="docs/screenshots/app-arabic-rtl.png" alt="الواجهة العربية الكاملة لبرنامج Libre Downloader" width="850" />
</p>

<div dir="rtl">

---

## الميزات

- **تحميل متوازي متعدد الأجزاء** مع تقسيم ديناميكي لتسريع التنزيل
- **استئناف موثوق** بعد انقطاع الشبكة أو إغلاق البرنامج أو إعادة تشغيل الجهاز
- **تجديد الروابط المنتهية** بدون فقدان ما تم تحميله مسبقاً
- **طوابير، أولويات، تحديد السرعة، وتصنيفات تلقائية** للملفات
- **جدولة التحميل** (نافذة زمنية، أيام الأسبوع، وإطفاء أو سكون الجهاز عند الانتهاء)
- **تكامل مع المتصفحات** Chrome وEdge وBrave وFirefox (مع تمرير الـ cookies والـ referer للروابط التي تتطلب تسجيل دخول)
- **تحميل الفيديو والصوت بضغطة زر** من صفحات الويب عبر `yt-dlp` و`ffmpeg` و`Deno` مع إدارتها وتحديثها تلقائياً
- **دعم البروكسي `HTTP`/`SOCKS5`** (النظام، بدون بروكسي، أو يدوي) وبروتوكول **`ftp://`** مع الاستئناف (`REST`)
- **التحقق من سلامة الملفات** (`SHA-256` و`MD5`)
- **واجهة ثنائية اللغة**: عربية أصلية (**RTL**) وإنجليزية مع الوضع الفاتح والداكن
- **معمارية خفيفة**: خدمة خلفية بـ Rust (`ld-daemon`)، واجهة سطح مكتب بـ Tauri 2، وأداة سطر أوامر `ld`

---

## لقطات الشاشة

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/download-progress.png" alt="نافذة تقدم التحميل متعدد الاتصالات" /><br />
      <sub><strong>نافذة التحميل المتوازي</strong> — السرعة اللحظية، 8 اتصالات، شريط الأجزاء، وتجديد الرابط المنتهي</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/browser-video-picker.jpg" alt="زر اختيار جودة الفيديو في المتصفح" /><br />
      <sub><strong>التقاط الفيديو من المتصفح</strong> — مرّر المؤشر على أي فيديو لاختيار جودة MP4 أو صوت M4A/MP3</sub>
    </td>
  </tr>
  <tr>
    <td align="center" colspan="2">
      <img src="docs/screenshots/app-main.png" alt="الواجهة الرئيسية باللغة الإنجليزية" width="760" /><br />
      <sub><strong>الواجهة الإنجليزية</strong> — تبديل فوري بين العربية والإنجليزية في التطبيق وإضافة المتصفح</sub>
    </td>
  </tr>
</table>

---

## التثبيت

حمّل المثبّت المناسب لنظامك من صفحة [الإصدارات (Releases)](https://github.com/aymanobeid0/libre-downloader/releases):

| النظام | الملف |
| --- | --- |
| Windows 10/11 | `LibreDownloader_<version>_x64.msi` أو `_x64-setup.exe` (بدون صلاحيات مسؤول) |
| Ubuntu, Debian, Mint | `LibreDownloader_<version>_amd64.deb` (`sudo apt install ./LibreDownloader_*.deb`) |
| Fedora, openSUSE | `LibreDownloader_<version>_x86_64.rpm` (`sudo dnf install ./LibreDownloader_*.rpm`) |
| macOS 11+ (Apple silicon وIntel) | `LibreDownloader_<version>_universal.dmg` |

يحدّث التطبيق نفسه تلقائياً على جميع الأنظمة: يفحص وجود إصدارات جديدة عند التشغيل وفي **الإعدادات ← حول** (وعلى Linux يطلب كلمة المرور لتثبيت الحزمة).

> **ملاحظة لمستخدمي macOS:** التطبيق غير موثّق (Notarized) لدى Apple بعد، لذلك قد يظهر تحذير عند أول تشغيل بأنه «تعذّر التحقق من المطور». افتحه لمرة واحدة عبر **System Settings ← Privacy & Security ← Open Anyway** (أو بالزر الأيمن على التطبيق ← **Open**).

### إضافة المتصفح

- **Chrome وEdge وBrave:** افتح **الإعدادات ← إضافة المتصفح** داخل التطبيق لمعرفة مسار المجلد (`%APPDATA%\LibreDownloader\extension` على Windows)، ثم حمّله مرة واحدة من `chrome://extensions` عبر تفعيل **وضع المطور (Developer mode)** ← **Load unpacked**. يقوم التطبيق بتحديث المجلد عند كل تشغيل وتعيد الإضافة تحميل نفسها تلقائياً بعد التحديث.
- **Firefox:** افتح ملف `LibreDownloader-firefox-<version>.xpi` من صفحة الإصدار داخل Firefox ووافق على التثبيت؛ وتصلها التحديثات تلقائياً.

لتفاصيل نشر إصدار جديد: راجع [docs/RELEASING.md](docs/RELEASING.md).

---

## تحميل الفيديو

مرّر المؤشر فوق أي فيديو في المتصفح واضغط على زر **Download** الأخضر لاختيار الجودة (`1080p`، `720p`... أو الصوت بصيغة `M4A`/`MP3`)، أو الصق رابط صفحة الفيديو في **إضافة رابط**.

تعتمد هذه الميزة على [yt-dlp](https://github.com/yt-dlp/yt-dlp) الذي يدعم يوتيوب ومئات المواقع الأخرى. تقوم الخدمة الخلفية بتنزيل `yt-dlp` داخل مجلد البيانات (`tools/`) عند أول استخدام وتحديثه عند كل تشغيل، كما تجلب `ffmpeg` لمرة واحدة (لدمج الفيديو والصوت) ما لم يكن مثبتاً على النظام، وبيئة **Deno** لتشغيل JavaScript الخاص بيوتيوب.

يمكن إيقاف تحميلات الفيديو واستئنافها كأي تحميل عادي، كما يمكن إخفاء زر الفيديو من نافذة الإضافة المنبثقة. *(متجر Chrome Web Store لا يسمح بإضافات تحميل يوتيوب، لذلك تُحمَّل إضافة كروميوم بصيغة unpacked.)*

---

## الجدولة والبروكسي وFTP

جميعها متوفرة في صفحة **الإعدادات** داخل التطبيق (أو عبر ملف `config.toml` في مجلد البيانات):

- **الجدولة:** عند تفعيلها، تبدأ التحميلات المنتظرة فقط ضمن النافذة الزمنية المحددة (مثلاً من `02:00` إلى `08:00` في الأيام التي تختارها، ويمكن للنافذة عبور منتصف الليل). عند انتهاء الوقت تعود التحميلات الجارية إلى قائمة الانتظار لتُستكمل في المرة القادمة، ويمكن جعل الجهاز يدخل في السكون أو ينطفئ بعد الانتهاء (على Windows يظهر تنبيه لمدة 60 ثانية ويمكن إلغاؤه بأمر `shutdown /a`).
- **البروكسي:** خيار **النظام** يستخدم إعدادات النظام، **بدون** يتصل مباشرة، و**يدوي** يقبل `http://host:port` أو `socks5://host:port` (مع دعم `user:password@`). الخدمة المحلية والإضافة لا تستخدمان البروكسي.
- **FTP:** بصيغة `ftp://user:password@host/path/file` (أو اتصال مجهول بدون مستخدم). اتصال واحد مع استئناف عبر `REST`، وبدون استخدام البروكسي.

---

## سطر الأوامر والخدمة الخلفية

```sh
cargo build --release
./target/release/ld get https://example.com/big-file.zip            # 8 connections
./target/release/ld get URL -c 16 -d Downloads --sha256 <hex>        # more connections, verify
./target/release/ld info URL                                         # size, resumable?
```

اضغط `Ctrl+C` للإيقاف المؤقت، وشغّل نفس الأمر مرة ثانية للاستئناف.

### مع الخدمة الخلفية `ld-daemon`

```sh
./target/release/ld-daemon            # keep it running (Ctrl+C stops it; downloads resume next start)
./target/release/ld add URL           # queue a download
./target/release/ld add URL -p 10     # higher priority starts first
./target/release/ld list
./target/release/ld pause 3
./target/release/ld resume 3
./target/release/ld rm 3 --delete-file
```

تُحفظ الإعدادات في `config.toml` داخل مجلد البيانات (`%APPDATA%\LibreDownloader` على Windows): `max_parallel` (الافتراضي `3`)، `connections` (`8`)، `speed_limit` بالبايت/ثانية (`0` = غير محدود)، `download_dir`، و`port` (`47615`).

---

## البناء من المصدر

يتطلب **Node.js 22+** و**Rust** (إصدار 1.88+). على Linux يلزم أيضاً تثبيت حزم التطوير `WebKitGTK 4.1`.

```sh
cargo build --release -p ld-daemon      # the app starts this service when it is not running
cd app
npm install
npm run tauri dev                        # or: npm run tauri build
```

يبحث التطبيق عن `ld-daemon` بجانب الملف التنفيذي أولاً، ثم في متغير البيئة `LD_DAEMON`، ثم في `PATH`. إغلاق النافذة يُخفي البرنامج إلى شريط النظام (Tray) وتستمر التحميلات في الخلفية.

لتطوير الواجهة داخل المتصفح مباشرة، شغّل الخدمة مع `LD_DEV_ORIGIN=http://localhost:1420` ثم شغّل `npm run dev` مع `VITE_LD_TOKEN=<محتوى ملف api-token>`.

### إضافة المتصفح من المصدر

1. ضع `ld-native-host` بجانب `ld-daemon` وشغّل `ld-native-host install` مرة واحدة (التطبيق ينفذ هذا أيضاً عند كل تشغيل).
2. افتح `chrome://extensions` (أو `edge://extensions`)، فعّل **وضع المطور**، واختر **Load unpacked** ثم حدد المجلد الظاهر في **الإعدادات ← إضافة المتصفح** (أو مجلد `extension/` مباشرة من المصدر).

تُحوَّل ملفات الأنواع المحددة (افتراضياً: الأرشيفات، البرامج، الفيديو، الصوت، PDF؛ أكبر من 1 MB) إلى Libre Downloader مع cookies والـ referer، كما يتوفر خيار **"Download with Libre Downloader"** عند النقر بالزر الأيمن. لاختبار القواعد: `node extension/tests/rules.test.mjs`.

---

## المعمارية

تدير الخدمة الخلفية (`ld-daemon`) جميع التحميلات، بينما يعمل تطبيق Tauri وأداة سطر الأوامر وإضافة المتصفح كعملاء يتصلون بواجهتها البرمجية المحلية. راجع [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

| الطبقة | التقنية |
| --- | --- |
| محرك التحميل | Rust, `tokio`, `reqwest` + `rustls` |
| التخزين | SQLite (`sqlx`) |
| واجهة الخدمة | `axum` (REST + WebSocket محلياً فقط) |
| واجهة سطح المكتب | Tauri 2, React, TypeScript, React Router, Zustand, TanStack Query, `react-i18next` |
| إضافة المتصفح | WebExtension (MV3) + Native Messaging |

### هيكلة المشروع

| المسار | الدور |
| --- | --- |
| `crates/ld-core` | محرك التحميل: الفحص، الأجزاء، التقسيم الديناميكي، الاستئناف، إعادة المحاولة، التحقق من البصمة |
| `crates/ld-protocol` | الأنواع المشتركة بين الخدمة والعملاء، الإعدادات ومجلد البيانات |
| `crates/ld-store` | قاعدة بيانات SQLite (`library.db`) |
| `crates/ld-daemon` | الخدمة الخلفية: الطوابير، الأولويات، تحديد السرعة، وREST + WebSocket API |
| `crates/ld-cli` | عميل سطر الأوامر `ld` |
| `crates/ld-native-host` | جسر Native Messaging بين إضافة المتصفح والخدمة، وتسجيل الإضافة في المتصفحات |
| `extension/` | إضافة المتصفح (Manifest V3)؛ و`scripts/firefox-extension.mjs` لتجهيز نسخة Firefox |
| `app/` | تطبيق سطح المكتب: واجهة React (`src/`) وصدفة Tauri (`src-tauri/`) |
| `docs/` | وثائق المعمارية والنشر ولقطات الشاشة |

---

## الرخصة

[MIT](LICENSE)

</div>
