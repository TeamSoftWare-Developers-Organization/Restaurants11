# RestoERP Mobile (`resto-mobile/`)

تطبيقات Flutter لنظام **RestoERP** مبنية على حزمة مشتركة ومحصّنة:

- **`packages/resto_core_client`**:
  - `ApiConfig` (`--dart-define=API_BASE_URL=https://...` مع رفض `http://` خارج وضع التطوير).
  - `SslPinningConfig` و`createPinnedHttpClient` (`SecurityContext(withTrustedRoots: false)` + مقارنة `SHA-256(cert.der)` بزمن ثابت + بصمتان نشطة واحتياطية في `prod`).
  - `RaspPolicyConfig` و`ThreatGuardController` (`RASP_ALLOW_SIDELOAD=true` افتراضياً لتوزيع APK الداخلي في السوق الليبي مع قفل العمليات الحساسة ومسح الجلسة عند رصد `Root`/`Frida`/`Tamper`/`Debugger`).
  - `RoleGate` و`ScreenSecurity` (`FLAG_SECURE` على Android).
  - `SecureTokenStore` (`flutter_secure_storage`) + Single-Flight `refreshToken`.
  - `formatMinorUnits` (أعداد صحيحة `int` فقط دون `double`) + `Rqr1ParseResult` (فحص بنية ومحارف فقط دون حظر صارم بساعة الهاتف) + `SanitizedLogger`.
- **`apps/driver_app`** (المهمة **#26**): تطبيق المناديب (`DRIVER` فقط).
- **`apps/staff_app`** (المهمة **#27**): تطبيق المدير والنادل (`MANAGER` / `WAITER` فقط) — مربوط حرفياً بعقد GraphQL القائم في `resto-cloud/crates/resto-server/src/graphql/mod.rs`، مع واجهة `DiningFloorRepository` مجردة للنادل جاهزة للربط بخدمة `KitchenStreamService gRPC` لاحقاً.

## استخراج بصمات SSL وAndroid Signing
```bash
# استخراج بصمة SHA-256 لشهادة وسيطة/خادم (Base64 أو Hex)
openssl s_client -showcerts -connect api.example.com:443 </dev/null 2>/dev/null \
  | openssl x509 -outform DER | openssl dgst -sha256 -binary | base64

# استخراج بصمة شهادة توقيع Android (Base64) لـ freeRASP
keytool -list -v -keystore /path/to/upload-keystore.jks -alias upload \
  | grep SHA256
```

> **تحذير Cloudflare Free SSL:** شهادات الحافة الطرفية قصيرة العمر وتتجدد تلقائياً؛ ثبّت دائماً بصمة **Intermediate/Root CA** أو **بصمتين (نشطة + احتياطية)** مع خطة تدوير لتجنب انقطاع الاتصال.

## بناء الإصدار المحصّن
```bash
API_BASE_URL=https://api.example.com \
SSL_PIN_ALLOWED_HOST=api.example.com \
SSL_PINS_SHA256="<ACTIVE_SHA256>,<BACKUP_SHA256>" \
RASP_ANDROID_PACKAGE_NAME=com.techtwo.restodriver \
RASP_SIGNING_CERT_HASHES="<KEYSTORE_SHA256_BASE64>" \
./resto-mobile/scripts/build_release.sh
```
> **تنبيه أمني:** احتفظ بمجلد `release_artifacts/symbols/` وملفات `*.jks`/`key.properties`/`google-services.json` **خارج Git** دائماً. وراجع حدود الخطة المجانية لـ **freeRASP / Talsec** عند التوسع التجاري.

## التحليل والاختبارات محلياً
```bash
cd resto-mobile/packages/resto_core_client && flutter pub get && flutter analyze && flutter test
cd ../../apps/driver_app && flutter pub get && flutter analyze && flutter test
cd ../staff_app && flutter pub get && flutter analyze && flutter test
```
