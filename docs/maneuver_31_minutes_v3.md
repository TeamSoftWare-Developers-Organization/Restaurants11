# محضر المناورة #31 (v3) — Restaurants11

- **خط أساس التشغيل المحلي:** `origin/main @ 4447617` (`2027-01-02`)
- **آخر تحديث للمستودع قبل هذه المسودة:** `origin/main @ 3a910bf` (حفظ المحضر `124da86` ← تقرير `Gitleaks` الأولي `75e5e61` ← حذف سكربت التشخيص وإضافة `.gitleaks.toml` في `8af8277` ← تنقيح المحضر في `9b18e9d` ← اجتياز مسارات CI الثلاثة وتفعيل `Release Resto Mobile APK (Signed)` على `8edf690` ← توثيق تدقيق أسرار GitHub في `3a910bf`)
- **حالة الإغلاق المرحلي للمناورة #31:** **`8/36` مكتمل** (التحقق المحلي + مسارات CI الثلاثة الخضراء). تُؤجَّل رسمياً بنود VPS الحيّة (`a1_4`، `a5_1`، `a7_2`، `a7_3`، الجزء الحي من `a7_1`، واستخراج/إدخال `SSL_PINS_SHA256` والتثبيت النهائي لـ `a7_4`) لحين حجز وتجهيز خادم `p1` (المتاح حالياً استضافة واجهة الويب على Vercel فقط، ويُحظر استخدام بصمة شهادة Vercel في التطبيقات).
- **مجلد الأدلة المنقّحة:** `/tmp/maneuver31_evidence_20270102T121941Z/` (`20270102T121941Z`)
- **بيئة التشغيل:** بيئة محلية معزولة على **Fedora Linux 45** عبر `podman` مربوطة على `127.0.0.1` فقط (`restoerp-openbao:8200`، `restoerp-postgres:5434`، `restoerp-redis:6379`، `restoerp-rabbitmq:5672`)، دون المساس بـ PostgreSQL المحلي (`5432`) أو حاويات `skystore-*` أو استخدام VPS.

---

## ملخص نتائج المحاور (1 إلى 7) وحالة الفحوصات

| المحور / البند | الحالة | الخلاصة والدليل |
| :--- | :--- | :--- |
| **`p1`** (البنية المحلية) | 🟡 **جزئي (محلي)** | تشغيل الحاويات الأربع على `127.0.0.1` (`restoerp-openbao:8200`، `restoerp-postgres:5434`، `restoerp-redis:6379` `PONG`، `restoerp-rabbitmq:5672` `ok`)؛ يتبقى عند النشر الخارجي/VPS ربط `Headscale` و`step-ca` و`NGinx TLS Passthrough` و`R2` و`postgres:17` الفعلي. |
| **`p2`** (OpenBao) | ✅ **ناجح** | `01_openbao_bootstrap.log`: OpenBao `2.1.0` (`raft`، `Sealed: false`، `RUN_ENV=prod`)، مفتاحا `ed25519` (`restoerp-license`، `restoerp-audit`)، `approle` + سياسة `resto-backend`، ومسار `secret/restoerp/runtime` (`v1`). |
| **`p3` / `a1_1` / `a1_2`** (PostgreSQL وRLS) | ✅ **ناجح** | `02_postgres_role_tls.log`: دور `resto_app_rw` (`rolsuper=f`، `rolbypassrls=f`، `rolcreatedb=f`، `rolcreaterole=f`)، اتصال `TLSv1.3` (`TLS_AES_256_GCM_SHA384`)، و**`16/16`** جدولاً يحوي `tenant_id` مفعّل عليه `ENABLE` + `FORCE RLS`. ونجاح `live_postgres_rls_and_security_migrations_0001_to_0008` (`0.40s` — شاملاً رفض `UPDATE`/`DELETE`/`TRUNCATE` على `driver_settlements`) و`db::tests::rls_enforces_fail_closed_and_tenant_isolation` (`0.13s`) مع **`sslmode=require`** بعد الالتزام `4447617`. |
| **`a1_3`** (تدوير التدقيق) | ✅ **ناجح** | تدوير `transit/keys/restoerp-audit` من `v1` إلى `v2` (`min_decryption_version: 1`، `key_versions: ["1", "2"]`) ونجاح `ledger::tests::verify_entries_supports_multi_key_version_and_detects_breaks` (`0.06s`). |
| **`a1_4`** (عزل المنافذ) | 🟡 **محلي (`127.0.0.1`)** | `03_port_block_check.log`: الربط المحلي على `127.0.0.1` فقط؛ فحص الحجب الخارجي للمنافذ `8200`/`5432`/`8090` عبر `STAGING_PUBLIC_IP` يُوثَّق عند النشر على VPS/LAN. |
| **المحاور 2–4** (التوصيل، QR، الولاء، العهدة) | ✅ **ناجح (اختبارات)** | نجاح اختبارات `delivery` (بما فيها `five_concurrent_drivers_only_one_acquires_lock` و`commission_and_custody_modes_are_exact`)، `delivery_qr`، و`loyalty` ضمن `resto-core` (`18/18`) و`resto-server` (`19 passed; 0 failed`). |
| **المحور 5 / `a5_1`** (gRPC mTLS والسلاسل) | 🟡 **جزئي (شهادات + اختبارات)** | التحقق من `tenant_a.crt` (`SAN URI` + `SAN DNS` + `Subject CN`) ورفض `rogue_client.crt` (`error 20: unable to get local issuer certificate`)، ونجاح `6/6` اختبارات `grpc`/`cert_identity` وسلاسل/متجهات التزامن (`ledger_vector_test`, `deterministic_fuzz_test`)؛ يتبقى فحص `grpcurl` الحي ضد `:50051` باستخدام `PROTO_DIR=/opt/restoerp/resto-cloud/proto` و`-proto resto/v1/sync_and_streams.proto` وخدمة `resto.v1.OrderSyncService/SyncOfflineOrders` (عند تعطيل Reflection). |
| **المحور 6** (التراخيص والاشتراكات) | ✅ **ناجح (اختبارات)** | نجاح `rs2_verification_accepts_valid_and_rejects_tampered`، `subscription` (`3/3`)، `suspended_write_guard_blocks_mutations_and_rbac_protects_superdev_subs`، و`graphql_superdev_issue_license_produces_verifiable_rs2_token`. |
| **المحور 7 / `a7_1`** (`/graphql`) | ⏳ **معلّق (بانتظار المخرجات)** | جزء حماية `superdev` مُختبَر محلياً؛ يتبقى الفحص الحي على `/graphql` لتعطيل Introspection (`__schema`)، وحدود `depth(6)` و`complexity(100)`، وصلاحيات `RBAC`/`IDOR` (رفض `DRIVER` و`CASHIER` ومحاولة قراءة سجل `Tenant B`). |
| **المحور 7 / `a7_2`** (`resto-services` و`R2/OTS`) | ⏳ **معلّق (بانتظار المخرجات)** | يتبقى فحص مصادقة المسارات الفعلية في `InternalAnalyticsController.java` (`/internal/analytics/zakat`، `/internal/analytics/bcg-matrix`، `/internal/ai/executive-brief`) وأي مسار `/internal/batch/**` إن وُجد (بلا JWT ← `401`، `CASHIER` ← `403`، `MANAGER` على `/internal/batch/**` ← `403`)، وتشغيل `dailyMerkleAnchorJob` ومطابقة `Merkle Root` مع Rust ورفع `.ots` إلى `R2` (`PENDING` ثم `ANCHORED` بعد `upgrade`). |
| **المحور 7 / `a7_3`** (`ExecutiveBriefService`) | ⏳ **معلّق (بانتظار المخرجات)** | يتبقى التحقق الحي على `/internal/ai/executive-brief` من سلوك **Fail-Closed** عند تفعيل `openai`/`gemini` بلا مفتاح `API`، ومن خلوّ الطلب الصادر (`prompt`) من `PII`. |
| **المحور 7 / `a7_4`** (`Flutter` / `driver_app` و`staff_app` و`APK`) | 🟡 **جزئي (محلي + CI أخضر)** | اجتياز فحوصات `driver_app` المحلية (`flutter analyze`: `No issues found!` و`flutter test`: `4/4 passed` مع تفضيل `geo:` برمجياً)، واجتياز **`Build & Test Resto Mobile (Flutter)`** على **`origin/main @ 8edf690`** في **`7m 35s`** (`driver_app`: `5m 29s`، و`staff_app`: `1m 25s` مع **`R8`** و**`--obfuscate`** و**`freerasp 9.2.1`**)، وتفعيل **`.github/workflows/release-resto-mobile-apk.yml`** (`Release Resto Mobile APK (Signed)`) بحالة `active`. تدقيق `gh` على المستودع: الأسرار **`0/6`** (`no secrets found`)، المتغيّرات **`0/2`** (`[]`)، وغياب بيئة محمية حالياً (`Environments: []` مع بقاء `# environment: mobile-release` معلّقاً، أي القراءة من Repository Secrets/Variables مباشرةً)؛ يتبقى إضافة العناصر الثمانية وتشغيله يدوياً (دون `android-sdk` محلي) والتجربة على هاتف Android فعلي (`SSL Pinning` و`FLAG_SECURE` و`freeRASP`). |

---

## سجل الملاحظات وما تبقّى (`g4` و`g5`)

- **حالة مسارات CI على `origin/main @ 8edf690`:**
  - ✅ **`Build & Test Resto Cloud (Rust + Live PostgreSQL RLS)`** — ناجح.
  - ✅ **`Build & Test Resto Services (JVM)`** — ناجح.
  - ✅ **`Build & Test Resto Mobile (Flutter)`** — ناجح في **`7m 35s`** (`driver_app`: **`5m 29s`**، و`staff_app`: **`1m 25s`** مع **`R8`** و**`--obfuscate`** و**`freerasp 9.2.1`**).
  - 🟡 **`Release Resto Mobile APK (Signed)` (`.github/workflows/release-resto-mobile-apk.yml`)** — بحالة **`active`** وجاهز للتشغيل اليدوي عبر **GitHub Actions فقط** (دون الحاجة إلى تثبيت `android-sdk` محلياً).
  - **نتيجة تدقيق `gh` على `TeamSoftWare-Developers-Organization/Restaurants11` (أسماء فقط، دون أي قيم سرّية):**
    - **`environment:`** سطر **`# environment: mobile-release`** معلّق حالياً، ولا توجد بيئات محمية مضافة بعد (**`Environments: []`**) ← يقرأ الـ workflow حالياً من **Repository Secrets / Variables** مباشرةً.
    - **`inputs.*`:** `inputs.app` (`driver_app` | `staff_app`)، و`inputs.rasp_allow_sideload` (`false` افتراضياً | `true`).
    - **الأسرار (`secrets.*`) — `0/6` (`no secrets found`):** `ANDROID_KEYSTORE_BASE64`، `ANDROID_KEYSTORE_PASSWORD`، `ANDROID_KEY_ALIAS`، `ANDROID_KEY_PASSWORD`، `RASP_SIGNING_CERT_HASHES`، و`SSL_PINS_SHA256`.
    - **المتغيّرات (`vars.*`) — `0/2` (`[]`):** `API_BASE_URL` (يبدأ بـ `https://`)، و`SSL_PIN_ALLOWED_HOST`.
- **ملاحظة مُغلقة (`4447617`):** رفض `sqlx` الاتصال بـ PostgreSQL مع `sslmode=require` بسبب غياب ميزة TLS؛ تم الإصلاح بتفعيل **`tls-rustls-ring-webpki`** في `resto-cloud/crates/resto-server/Cargo.toml` وإثبات نجاح الاختبارين الحيين على `restoerp-postgres`.
- **تنظيف البيئة المحلية (`g5`):** تم حذف `/tmp/mtls_staging_test`، وإيقاف وحذف حاويات `restoerp-openbao` و`restoerp-postgres` و`restoerp-redis` و`restoerp-rabbitmq`، وحذف `/tmp/restoerp-staging-local/`، مع الإبقاء على `/tmp/maneuver31_evidence_20270102T121941Z/` كمرجع أدلة منقّح.
- **ملاحظة نسخة PostgreSQL:** استُخدمت صورة `postgres:16-alpine` المحلية مؤقتاً لانقطاع تنزيل `postgres:17-alpine`؛ بينما مسار GitHub Actions (`build-resto-cloud.yml`) اجتاز الهجرات `0001..0008` حياً على `postgres:17`.
- **خطوات الميدان المتبقية:**
  - فحص الحجب الخارجي للمنافذ `8200`/`5432`/`8090` عبر `STAGING_PUBLIC_IP` من خارج `Headscale` (`a1_4`).
  - فحص `grpcurl` الحي ضد `:50051` باستخدام `PROTO_DIR=/opt/restoerp/resto-cloud/proto` و`-proto resto/v1/sync_and_streams.proto` وخدمة `resto.v1.OrderSyncService/SyncOfflineOrders` (`a5_1` — عند تعطيل Reflection).
  - فحص `/graphql` الحي لتعطيل Introspection (`__schema`)، وحدود `depth(6)`/`complexity(100)`، وصلاحيات `RBAC`/`IDOR` (`a7_1`).
  - فحص مصادقة `/internal/**` في `resto-services` عبر مسارات `InternalAnalyticsController.java` (`/internal/analytics/zakat`، `/internal/analytics/bcg-matrix`، `/internal/ai/executive-brief`) والتحقق من أي مسار `/internal/batch/**` أو تشغيل المهمة المجدوَلة `dailyMerkleAnchorJob` ومطابقة `Merkle Root` ورفع `.ots` إلى `R2` (`a7_2`).
  - فحص سلوك **Fail-Closed** وخلوّ `prompt` من `PII` في `ExecutiveBriefService` عبر `/internal/ai/executive-brief` (`a7_3`).
  - إضافة العناصر الثمانية الناقصة في GitHub (`0/6` أسرار و`0/2` متغيّرات على مستوى المستودع، أو إنشاء بيئة محمية `mobile-release` وإزالة التعليق عن `environment: mobile-release` في **`.github/workflows/release-resto-mobile-apk.yml`**) — مع استخراج بصمتَي **`SSL_PINS_SHA256`** من `SHA-256(cert.der)` (بصمتان على الأقل في `APP_ENV=prod`، أو اعتماد `trustedCaPemBytes` في `createPinnedHttpClient()` عند التخطيط لتجديد الشهادات الطرفية دون إعادة بناء) — ثم تشغيل **`Release Resto Mobile APK (Signed)`** عبر **GitHub Actions فقط** (باستدعاء `resto-mobile/scripts/build_release.sh` دون `android-sdk` محلي) بقيمة `RASP_ALLOW_SIDELOAD=true` مؤقتاً لتجربة `SSL Pinning` و`FLAG_SECURE` و`freeRASP` على هاتف Android فعلي (`a7_4`)، وإعادة تشغيل الـ workflow بقيمة `RASP_ALLOW_SIDELOAD=false` لنسخة الإطلاق النهائي.
- **فحص Gitleaks (عبر `podman` بوضع `--redact`):**
  - **قبل الحذف (`origin/main @ 124da86` / `75e5e61`):**
    - فحص الشجرة الحالية (`dir`, `4.67 MB`): `3` تنبيهات (`exit code 2`) — صفر تسريبات إنتاجية:
      1. `resto-cloud/crates/resto-server/src/ledger/mod.rs:307` — إنذار كاذب (استعلام SQL لأعمدة سلسلة التدقيق).
      2. `resto-services/.../ServicesUnitTest.java:20` — قيمة اختبار وهمية داخل اختبار JUnit.
      3. `restaurantsApi/verify_token_manually.py:13` — رمز JWT تطويري منتهي الصلاحية في سكربت تشخيص قديم (`0706f4b`, `2026-09-16`).
    - فحص تاريخ Git (`193` التزاماً، `6.49 MB`): نفس التنبيهات الثلاثة فقط (لا توجد مفاتيح إنتاج أو ملفات `.env`/`.key`/`.pem` متتبَّعة).
  - **بعد التنظيف (`origin/main @ 8af8277`):**
    - تم حذف `restaurantsApi/verify_token_manually.py` من `origin/main` وإضافة `.gitleaks.toml` (`useDefault = true` مع استثناء محصور بالإنذارين الكاذبين فقط).
    - فحص الشجرة الحالية (`dir`, `4,646,244 bytes` / `4.65 MB` في `949ms`): **`no leaks found` (`GITLEAKS_DIR_RC=0`)**.
- **بنود ما قبل الإنتاج (`g4`) — مصنّفة حسب الاعتمادية:**
  - **بنود مستقلة عن VPS:**
    1. *(يدوي في لوحة تحكم المزوّد)* تدوير مفتاح API الذي ظهر سابقاً في المحادثة فوراً.
    2. *(مُنجز على `origin/main @ 8af8277`)* إتمام فحص `Gitleaks` وحذف `restaurantsApi/verify_token_manually.py` وإضافة `.gitleaks.toml` (`GITLEAKS_DIR_RC=0`)؛ يبقى فقط تدوير `SECRET_KEY` القديم إذا كان قد استُخدم يوماً خارج التطوير المحلي.
    3. *(محلياً خارج Git — `5 من 6` أسرار توقيع)* تجهيز `release.jks` ونسخته الاحتياطية المشفّرة خارج المستودع ورفع أسرار التوقيع الـ 5 (`ANDROID_KEYSTORE_BASE64`، `ANDROID_KEYSTORE_PASSWORD`، `ANDROID_KEY_ALIAS`، `ANDROID_KEY_PASSWORD`، `RASP_SIGNING_CERT_HASHES` بصيغة SHA-256 DER Base64) إلى GitHub Repository Secrets، مع إرجاء `SSL_PINS_SHA256` و`API_BASE_URL` و`SSL_PIN_ALLOWED_HOST` لحين تجهيز `:443` على `p1` (أو اعتماد `trustedCaPemBytes` في `createPinnedHttpClient()`).
  - **بنود مرتبطة بـ `p1` / خادم الإنتاج (مؤجّلة لحين تجهيز VPS):**
    4. تنفيذ `ALTER USER` لكلمة مرور PostgreSQL الفعلية.
    5. ضبط مفاتيح الإنتاج المستقلة في OpenBao على خادم الإنتاج (مع `postgres:17` الفعلي وحفظ `unseal keys` خارج الخادم).
    6. إيقاف `ALLOW_LEGACY_HMAC_KEYS` بعد ترحيل العملاء القدامى.
- **نقاط مراجعة `ILicenseStatus` و`Fail-Closed` (`a6_1` / `RS2.*`) عند وصول تعديل أيوب:**
  - التحقق في `restaurant-frontend/src/hooks/useLicenseGuard.ts` وعميل Tauri من حصر أي محاكاة أو تخطٍّ تطويري في وضع `dev/debug` فقط (`#[cfg(debug_assertions)]` في Rust) ومنعه كلياً في `release` أو `RUN_ENV=prod`، وعدم الوثوق بحقل `is_cloud` غير موقّع دون تحقق `RS2.*` (`ed25519-dalek`).
