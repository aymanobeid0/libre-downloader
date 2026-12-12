# Libre Downloader: وثيقة المعمارية

_آخر تحديث: 2026-12-12_

## نظرة عامة

Libre Downloader مدير تحميلات مفتوح لسطح المكتب مكتوب بـ Rust، يقسم الملف لأجزاء ويحمّلها بالتوازي، ويكمل من مكان ما وقف بعد أي انقطاع. ويندوز هو الهدف الأول، وبعده لينكس وماك (macOS 26).

**المبادئ**

- النواة (`core`) مكتبة Rust بلا أي واجهة، وكل الواجهات عملاء لها.
- خدمة خلفية (`daemon`) منفصلة من اليوم الأول، والتحميلات بتكمل حتى لو انسكّرت الواجهة.
- كل حالة مهمة بتنحفظ على القرص، فانقطاع الكهرباء أو إغلاق البرنامج ما بيضيّع تقدم التحميل.
- هوية وشكل خاصين بالمشروع، بدون نسخ واجهة أو اسم أي برنامج تاني.

**خارج النطاق حالياً**

- BitTorrent وتحميل الفيديو من مواقع البث (ممكن لاحقاً كـ plugins).
- مزامنة سحابية أو حسابات مستخدمين.
- نسخة موبايل.

## Tech stack

كل المكونات بـ Rust ما عدا واجهة Tauri (TypeScript) وإضافة المتصفح (JavaScript).

| الطبقة | الاختيار | السبب |
| --- | --- | --- |
| اللغة والبناء | Rust stable، Cargo workspace | أداء عالي، أمان ذاكرة، ملف تنفيذي واحد لكل منصة |
| التزامن | `tokio` | الـ runtime المعياري، كل مكتبات الشبكة مبنية عليه |
| HTTP | `reqwest` (فوق `hyper`) مع `rustls` | Range requests وredirects وproxy جاهزة، و`rustls` بيلغي الاعتماد على OpenSSL بويندوز |
| FTP | `suppaftp` | عميل FTP async (اتصال واحد + استكمال بـ REST) |
| التخزين | SQLite عبر `sqlx` (migrations مضمّنة) | ملف واحد، ما بدو سيرفر، آمن مع الانقطاع |
| API الخدمة | `axum` (HTTP + WebSocket) | من نفس فريق `tokio`، خفيف |
| الواجهة | Tauri 2 + React + TypeScript (Vite)، مع React Router للتنقل، Zustand لحالة الواجهة، TanStack Query لبيانات الخدمة، react-i18next للعربي والإنجليزي | حجم صغير (WebView2 جاهز بويندوز 10/11)، شكل حديث، نفس الكود للثلاث منصات |
| إضافة المتصفح | WebExtension Manifest V3 + Native Messaging | تشتغل على Chrome وEdge وFirefox |
| CLI | `clap` | أداة سطر أوامر للاختبار والسكربتات |
| الإعدادات | `serde` + TOML | ملف إعدادات مقروء ويتعدّل باليد |
| السجلات | `tracing` + `tracing-appender` | سجلات بملفات يومية للتشخيص |
| التحقق من السلامة | `sha2`، `md-5` | SHA-256 وMD5 للمقارنة مع اللي بينشره الموقع |
| التوزيع | Tauri bundler: MSI/NSIS لويندوز، AppImage/deb، DMG | مثبتات رسمية لكل منصة |
| الاختبارات | `cargo test` + سيرفر HTTP وهمي داخل الاختبارات | نختبر الاستئناف والانقطاع بدون إنترنت |

الواجهة ثنائية اللغة (عربي وإنجليزي) من البداية: كل النصوص بملفات ترجمة، والتخطيط بيقلب تلقائياً لـ RTL بالعربي (`dir="rtl"` و CSS logical properties). الرخصة MIT.

## المعمارية

الخدمة (`ld-daemon`) هي الوحيدة اللي بتحمّل وبتحفظ، وكل الواجهات عملاء إلها عبر API محلي.

```mermaid
flowchart TB
  UI["Tauri app<br/>React UI · tray"] -->|HTTP + WS| API
  CLI["ld-cli"] -->|HTTP| API
  EXT["Browser extension<br/>Chrome · Edge · Firefox"] -->|Native Messaging| NH["Native host"]
  NH -->|HTTP| API
  subgraph D["ld-daemon (127.0.0.1, bearer token)"]
    API["API · axum<br/>REST + WebSocket"] --> Q["Queue manager<br/>priorities · speed limit · scheduler"]
    Q --> S["ld-store · SQLite"]
    Q --> C["ld-core engine<br/>segments · resume · retries · checksum"]
  end
  C --> NET["Internet (HTTP/HTTPS/FTP, proxy)"]
  C -->|writes .part| DISK["Disk: library.db · config.toml · .part files"]
  S --> DISK
```

الواجهة والـ CLI بيحكوا مع الخدمة مباشرة، والإضافة بتحكي عبر native host صغير لأن المتصفح ما بيسمح لإضافة تفتح اتصال حر للجهاز. الخدمة بتشغّل المحرك (`ld-core`) لكل تحميل وبتحفظ تقدّمه بـ SQLite.

## هيكل المستودع (Cargo workspace)

مستودع واحد (monorepo) فيه كل المكونات، والـ crates بتعتمد على بعض باتجاه واحد: `core` ما بيعرف شي عن غيره.

```
libre-downloader/
├── Cargo.toml              # workspace
├── crates/
│   ├── ld-core/            # محرك التحميل: probe, segments, resume, retries, checksum
│   ├── ld-store/           # SQLite: schema, migrations, repositories
│   ├── ld-protocol/        # أنواع الـ API المشتركة (DTOs, events) بـ serde
│   ├── ld-daemon/          # الخدمة: queue manager + axum API + native messaging host
│   └── ld-cli/             # أداة سطر الأوامر (عميل للـ daemon، أو وضع مستقل للاختبار)
├── app/                    # واجهة Tauri 2
│   ├── src/                # Svelte + TypeScript
│   └── src-tauri/          # Rust: يشغّل الـ daemon كـ sidecar ويتكلم معه
├── extension/              # إضافة المتصفح (MV3)
├── docs/
└── .github/workflows/      # CI: build + test على Windows و Linux و macOS
```

| Crate | يعتمد على | المسؤولية |
| --- | --- | --- |
| `ld-core` | لا شيء داخلي | تحميل ملف واحد من البداية للنهاية، بدون قاعدة بيانات ولا شبكة API |
| `ld-store` | `ld-protocol` | حفظ وقراءة التحميلات والإعدادات |
| `ld-protocol` | لا شيء داخلي | لغة مشتركة بين الخدمة والواجهة والإضافة |
| `ld-daemon` | الثلاثة فوق | الطابور، الأولويات، حد السرعة، الجدولة، الـ API |
| `ld-cli` | `ld-protocol`، `ld-core` | اختبار المحرك مباشرة، أو التحكم بالخدمة |
| `app/src-tauri` | `ld-protocol` | واجهة فقط، ما فيها منطق تحميل |

## تصميم محرك التحميل (ld-core)

المحرك بيقسم الملف لأجزاء (segments) وبيحمّلها بعدة اتصالات، ولما يخلص اتصال بياخد نص الجزء الأكبر الباقي من اتصال تاني (dynamic splitting)، فما في اتصال بيضل فاضي.

**مراحل تحميل ملف**

1. **Probe**: طلب `GET` مع `Range: bytes=0-0`. الرد `206` معناه السيرفر بيدعم الأجزاء، ومنه منعرف الحجم من `Content-Range`. منحفظ `ETag` و`Last-Modified` واسم الملف من `Content-Disposition` أو من الرابط، والرابط النهائي بعد الـ redirects.
2. **التحضير**: منحجز ملف `name.ext.part` بالحجم الكامل (`set_len`) ومنقسمه لـ N جزء (الافتراضي 8، الأقصى 32).
3. **التحميل**: كل اتصال بيطلب `Range: bytes=pos-end` مع `If-Range` (الـ ETag) وبيكتب بالمكان الصحيح بالملف. الكتابة بدفعات 256 KB، وبعد كل دفعة بيتحدّث `pos` للجزء.
4. **إعادة التقسيم**: الاتصال اللي خلص بيدور على أكبر جزء باقي (أكبر من 2 MB) وبياخد نصه التاني. صاحب الجزء الأصلي بيوقف لما يوصل للحد الجديد.
5. **حفظ الحالة**: كل ثانية منحفظ جدول الأجزاء (بداية، نهاية، pos) بقاعدة البيانات، أو بملف `.state.json` بوضع CLI المستقل. الحفظ ذرّي (ملف مؤقت ثم rename).
6. **الإنهاء**: لما تخلص كل الأجزاء منتحقق من الحجم، ومن SHA-256 أو MD5 إذا المستخدم أعطاه، ثم منعيد تسمية `.part` للاسم النهائي.

**الاستئناف**

- عند الاستئناف منعيد الـ probe ومنقارن الحجم والـ ETag/Last-Modified بالمحفوظ. إذا تغيّر الملف على السيرفر منبلّش من الصفر ومنبلّغ المستخدم.
- إذا السيرفر رجّع `200` بدل `206` لطلب Range، فهذا يعني إن الملف تغيّر أو إن السيرفر ما بيدعم الأجزاء: خطأ نهائي بدون retry.
- الروابط المؤقتة (signed URLs) اللي بتنتهي: الواجهة بتسمح بـ "تحديث الرابط" لنفس التحميل بشرط نفس الحجم والـ ETag.

**الأخطاء وإعادة المحاولة**

| نوع الخطأ | التصرف |
| --- | --- |
| انقطاع اتصال، timeout، `5xx`، `408`، `429` | إعادة محاولة للجزء نفسه مع exponential backoff (1، 2، 4… حتى 30 ثانية)، والعداد بيرجع صفر إذا صار تقدّم |
| `403`، `404`، `410`، تغيّر الملف | إيقاف التحميل كاملاً مع رسالة واضحة |
| فشل جزء بعد كل المحاولات | الجزء بيتحرر وبياخده اتصال تاني، وإذا فشلت كل الاتصالات التحميل بيصير "متوقف بخطأ" وبيقبل استئناف |
| السيرفر ما بيدعم Range أو الحجم مجهول | اتصال واحد، وبدون استئناف (بيعيد من الصفر) |

**واجهة المكتبة (مبدئية)**

```rust
let job = Download::new(url, DownloadOptions { connections: 8, ..Default::default() });
let handle = engine.start(job, store).await?;   // يرجع handle فيه progress و pause/cancel
handle.pause().await;                            // يحفظ الحالة ويغلق الاتصالات
```

حد السرعة بيكون token bucket مشترك بين كل الأجزاء (عام أو لكل تحميل)، وبيتطبّق قبل كل كتابة.

## نموذج البيانات (SQLite)

> **ملاحظة تنفيذ (المرحلة 2):** جدول الأجزاء (`segments`) ما انعمل بقاعدة البيانات. تقدّم الأجزاء بينحفظ بملف `<file>.state.json` جنب كل ملف (نفس آلية `ld-core`)، والقاعدة فيها القائمة والطابور والمجاميع. جداول `categories` و`queues` مؤجلة لمرحلة لاحقة. الـ schema الفعلي بـ `crates/ld-store/migrations/`.

قاعدة واحدة `library.db` بمجلد بيانات التطبيق، بوضع WAL مشان الكتابة المتكررة لتقدّم الأجزاء ما تبطّئ القراءة.

```sql
CREATE TABLE downloads (
  id            INTEGER PRIMARY KEY,
  url           TEXT NOT NULL,      -- الرابط الأصلي
  final_url     TEXT,               -- بعد الـ redirects
  referer       TEXT,               -- من إضافة المتصفح
  file_name     TEXT NOT NULL,
  save_dir      TEXT NOT NULL,
  category_id   INTEGER REFERENCES categories(id),
  queue_id      INTEGER REFERENCES queues(id),
  status        TEXT NOT NULL,      -- queued | running | paused | completed | failed
  priority      INTEGER NOT NULL DEFAULT 0,
  total_size    INTEGER,            -- NULL إذا مجهول
  downloaded    INTEGER NOT NULL DEFAULT 0,
  connections   INTEGER NOT NULL DEFAULT 8,
  speed_limit   INTEGER,            -- bytes/s، NULL = بلا حد
  etag          TEXT,
  last_modified TEXT,
  checksum      TEXT,               -- مثال: sha256:ab12...
  error         TEXT,
  created_at    INTEGER NOT NULL,
  completed_at  INTEGER
);

CREATE TABLE segments (
  download_id INTEGER NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
  idx         INTEGER NOT NULL,
  start       INTEGER NOT NULL,
  end         INTEGER NOT NULL,     -- exclusive
  pos         INTEGER NOT NULL,     -- أول بايت لسا ما انكتب
  PRIMARY KEY (download_id, idx)
);

CREATE TABLE categories (id INTEGER PRIMARY KEY, name TEXT, extensions TEXT, save_dir TEXT);
CREATE TABLE queues     (id INTEGER PRIMARY KEY, name TEXT, max_parallel INTEGER, schedule TEXT);
CREATE TABLE request_headers (download_id INTEGER REFERENCES downloads(id) ON DELETE CASCADE, name TEXT, value TEXT);
```

- `request_headers` بتخزّن الكوكيز وUser-Agent اللي بتبعتهم الإضافة، لأن كتير مواقع بترفض التحميل بدونهم.
- الإعدادات العامة (مجلد الحفظ، عدد الاتصالات الافتراضي، حد السرعة العام، المنفذ) بملف `config.toml` مش بالقاعدة، مشان تنقرأ وتتعدّل بالإيد.
- الكوكيز حساسة: بتنحذف من القاعدة أول ما يخلص التحميل.

## Daemon API

الخدمة بتسمع على `127.0.0.1` فقط (المنفذ الافتراضي 47615، قابل للتغيير)، والأوامر عبر REST والتحديثات الحية عبر WebSocket واحد.

| Method | Path | الوظيفة |
| --- | --- | --- |
| `GET` | `/v1/downloads` | قائمة التحميلات مع الحالة والتقدّم |
| `POST` | `/v1/downloads` | إضافة تحميل: url، مجلد، اسم، headers، checksum، queue |
| `GET` | `/v1/downloads/{id}` | تفاصيل تحميل مع أجزائه |
| `POST` | `/v1/downloads/{id}/pause` | إيقاف مؤقت |
| `POST` | `/v1/downloads/{id}/resume` | استئناف |
| `PATCH` | `/v1/downloads/{id}` | تعديل الأولوية أو حد السرعة أو الرابط |
| `DELETE` | `/v1/downloads/{id}?delete_file=true` | حذف من القائمة، والملف اختيارياً |
| `GET` / `PUT` | `/v1/settings` | قراءة وتعديل الإعدادات |
| `GET` / `POST` | `/v1/queues`, `/v1/categories` | إدارة الطوابير والتصنيفات |
| `GET` | `/v1/events` (WebSocket) | أحداث حية |

**الأحداث على WebSocket** (JSON، معرّفة بـ `ld-protocol`):

```json
{"type":"progress","id":42,"downloaded":10485760,"total":52428800,"speed":2097152,"eta":19}
{"type":"status","id":42,"status":"completed"}
{"type":"added","download":{...}}
```

التقدّم بيتبعت كل 500ms كحد أقصى لكل تحميل، مشان الواجهة ما تنضغط.

**الأمان**

- الاستماع على localhost بس، ما في أي منفذ مفتوح للشبكة.
- عند أول تشغيل الخدمة بتولّد token عشوائي بملف بمجلد بيانات المستخدم (صلاحيات المستخدم فقط)، وكل طلب لازم يحمل `Authorization: Bearer <token>`. هيك أي موقع ويب مفتوح بالمتصفح ما بيقدر يكلّم الخدمة.
- تطبيق Tauri بيقرأ الـ token من الملف مباشرة. الإضافة ما بتحتاجه لأنها بتتكلم عبر Native Messaging (القسم التالي).
- رفض أي طلب فيه `Origin` من موقع ويب.

**دورة حياة الخدمة**: تطبيق Tauri بيشغّل الخدمة كـ sidecar إذا ما كانت شغالة، وإغلاق نافذة الواجهة بيخليها شغالة بالـ tray. خيار "تشغيل مع بدء ويندوز" بيضيف الخدمة للـ startup.

## إضافة المتصفح

الإضافة بتلتقط التحميلات من المتصفح وبتسلّمها للخدمة عبر Native Messaging، وهي الطريقة الرسمية لإضافة تتكلم مع برنامج على الجهاز.

1. المتصفح بيبدأ تحميل، والإضافة بتلتقطه عبر `chrome.downloads.onDeterminingFilename` (Chrome/Edge) أو `downloads.onCreated` (Firefox)، أو المستخدم بيختار "تحميل بـ Libre Downloader" من قائمة الزر اليمين.
2. الإضافة بتلغي تحميل المتصفح وبتبعت للـ native host: الرابط، الـ referer، الكوكيز الخاصة بهالموقع، والـ User-Agent.
3. الـ native host هو ملف تنفيذي صغير منفصل (`ld-native-host`، لأن المتصفح ما بيقدر يمرّر خيارات للبرنامج) بيقرأ رسائل JSON من stdin وبيمرّرها للخدمة عبر الـ API المحلي، وبيشغّل الخدمة إذا كانت مسكّرة.
4. الخدمة بتضيف التحميل، والواجهة بتطلع نافذة تأكيد صغيرة (مكان الحفظ والاسم) حسب الإعدادات.

**قواعد الالتقاط**: حسب امتداد الملف (zip، exe، iso، mp4…) وحد أدنى للحجم، وزر لإيقاف الالتقاط مؤقتاً، وضغطة Alt بتعدّي التحميل للمتصفح.

**التسجيل على ويندوز**: المثبّت بيكتب ملف manifest للـ native host وبيسجّله بالـ Registry تحت `HKCU\Software\Google\Chrome\NativeMessagingHosts\` (ونفسه لـ Edge وFirefox). على لينكس وماك بينحط ملف manifest بمجلد خاص لكل متصفح.

**النشر**: Chrome Web Store وEdge Add-ons وFirefox Add-ons. بالتطوير منحمّلها unpacked.

## المنصات: ويندوز أولاً

كل الكود مشترك، والفروقات بين المنصات محصورة بـ module واحد `platform` داخل كل crate بيحتاجها.

| الموضوع | ويندوز | لينكس | ماك |
| --- | --- | --- | --- |
| الـ target | `x86_64-pc-windows-msvc` | `x86_64-unknown-linux-gnu` | `x86_64-apple-darwin` (الـ Hackintosh) و`aarch64-apple-darwin` |
| الـ WebView | WebView2 (موجود بويندوز 10/11) | WebKitGTK | WKWebView |
| مجلد البيانات | `%APPDATA%\LibreDownloader` | `~/.local/share/libre-downloader` | `~/Library/Application Support/LibreDownloader` |
| المثبّت | MSI أو NSIS | AppImage وdeb | DMG |
| التشغيل مع النظام | مفتاح Run بالـ Registry | XDG autostart | LaunchAgent |
| التوقيع | بدون توقيع بالبداية (SmartScreen بيحذّر) | مش مطلوب | بدون توقيع، الفتح بـ "Open Anyway" |

**نقاط خاصة بويندوز**

- المسارات الطويلة (أكثر من 260 حرف): منستعمل مسارات `\\?\` لما يلزم.
- أسماء الملفات: تنظيف الأحرف الممنوعة `<>:"/\|?*` والأسماء المحجوزة (CON، NUL…) ودعم الأسماء العربية كاملاً.
- الـ antivirus بيقفل الملف لحظات بعد التحميل: الـ rename الأخير بيعيد المحاولة عدة مرات قبل ما يعتبرها خطأ.
- الـ build الرسمي بـ MSVC على GitHub Actions. بالتطوير منقدر نبني من لينكس بـ `x86_64-pc-windows-gnu` للتجربة السريعة.

**الـ Hackintosh (macOS 26)**: جهازك Intel، فمنبني لـ `x86_64-apple-darwin`. Apple قالت إن macOS 26 آخر إصدار بيدعم Intel، لهيك منبني نسخة Universal (Intel + Apple Silicon) لما نوصل لمرحلة الماك.

## خارطة الطريق

كل مرحلة بتنتهي بشي بتقدر تجرّبه على ويندوز، وما منبلّش بالمرحلة اللي بعدها قبل موافقتك.

| المرحلة | المحتوى | بتخلص لما |
| --- | --- | --- |
| 0. الأساس | مستودع GitHub، الـ workspace، CI للمنصات التلاتة | الـ CI أخضر على ويندوز ولينكس وماك |
| 1. المحرك | `ld-core` + `ld-cli`: أجزاء متوازية، استئناف، retries، checksum | تحميل ملف 1 GB على ويندوز، تقطع النت بالنص، ويكمل صح |
| 2. الخدمة | `ld-daemon` + `ld-store`: طابور، أولويات، حد سرعة، تصنيفات، الـ API | الـ CLI بيتحكم بالخدمة، والتحميلات بتكمل بعد إعادة تشغيل الجهاز |
| 3. الواجهة | تطبيق Tauri، tray، إشعارات، مثبّت MSI | مثبّت ويندوز بتنزّله وبتستعمله يومياً |
| 4. الإضافة | إضافة Chrome/Edge/Firefox + native host | الضغط على رابط تحميل بالمتصفح بيفتحه بـ Libre Downloader |
| 5. الإضافات | جدولة، FTP، proxy، تحديث الروابط المنتهية | حسب أولوياتك |
| 6. لينكس وماك | مثبتات AppImage وDMG، اختبار على الـ Hackintosh | نفس الميزات شغالة على التلاتة |

**قرارات مفتوحة**

- [x] الواجهة: React + React Router + Zustand + TanStack Query (تقرر)
- [x] الرخصة: MIT (تقرر)
- [x] المستودع: `libre-downloader` على GitHub (تقرر)
- [x] لغة الواجهة: عربي + إنجليزي من البداية مع RTL (تقرر)
