# خادم السحابة `resto-cloud` (المهمتان #11 و#12)

الأساس الهيكلي لخادم **RestoERP Enterprise Backend** بلغة Rust (`Axum + tokio + sqlx + Async-GraphQL`) مع عزل بيانات المطاعم على مستوى PostgreSQL (`tenant_id` + `FORCE ROW LEVEL SECURITY`)، والمصادقة `Argon2id + JWT`، وربط **OpenBao Transit Ed25519** لتوقيع والتحقق من تراخيص `RS2.*`.

## الهيكل
- `crates/resto-core`: `TenantId`، `CoreError`، ووحدة التحقق اللامتماثل **`RS2.*`** (`license.rs`) المطابقة 100% لـ Django وOpenBao (`prehashed = false`).
- `crates/resto-server`:
  - `openbao.rs`: عميل AppRole مع `RwLock` في الذاكرة وإعادة مصادقة تلقائية عند `401/403` وقراءة `latest_version`.
  - `auth/mod.rs`: `Argon2id`، `JWT (HS256)` (`access`/`refresh`/`jti`)، `TokenRevocationStore` (جاهز للربط بـ Redis في المهمة #9)، وFail-Closed لـ `SUPERDEV_MASTER_PASSCODE`.
  - `graphql/mod.rs`: خادم `POST /graphql` (حد 512KB) مع تعطيل Introspection خارج `local_dev`، و`limit_depth(6)`، و`limit_complexity(100)`.
- `migrations/`:
  - `0001_tenant_rls_foundation.sql`: جدولا `tenants` و`tenant_settings` مع `FORCE RLS`.
  - `0002_auth_rbac_schema.sql`: جدولا `users` (مع `FORCE RLS`) و`revoked_tokens`، ودالة تسجيل الدخول المقيّدة `auth_lookup_login_user(...)` (`SECURITY DEFINER`).

## ضوابط عزل PostgreSQL وPgBouncer
1. **ترتيب إنشاء `resto_app_rw`:** أنشئ دور `resto_app_rw` (بدون `SUPERUSER` وبدون `BYPASSRLS`) **قبل** تطبيق الهجرات `0001` و`0002`، أو أعد تشغيل أوامر `GRANT` بشكل متكرر بعد إنشائه.
2. **معاملات معزولة فقط (`set_config(..., true)`):** استخدم دائماً `db::begin_tenant_tx(&pool, tenant_id)`؛ يُمنع `SET` على مستوى الجلسة.
3. **PgBouncer Transaction Pooling:** اضبط `DB_DISABLE_PREPARED_CACHE=true` لتفعيل `statement_cache_capacity(0)`.
4. **TraceLayer آمن:** لا تُسجَّل ترويسات `Authorization` أو `Cookie` أو أجسام الطلبات.

## الاختبارات
```bash
cd resto-cloud
cargo check --workspace
cargo test --workspace

# اختبار تكامل RLS على PostgreSQL حقيقي بدور غير مالك بدون BYPASSRLS:
TEST_DATABASE_URL="postgresql://resto_app_rw:PASS@127.0.0.1:5432/restoerp" \
  cargo test --workspace -- --ignored
```

## خادم Tonic gRPC + mTLS (المهمة #13)
- العقد: `proto/resto/v1/sync_and_streams.proto` (`OrderSyncService`, `KitchenStreamService`, `DriverDispatchStreamService`).
- الهجرة: `migrations/0003_offline_sync_outbox.sql` (`synced_offline_orders`, `device_sync_heads` مع `FORCE RLS`).
- **التكامل مع NGinx:**
  - **الموصى به (mTLS من الطرف إلى الطرف):** استخدم `stream { proxy_pass ...; }` (TLS Passthrough) في NGinx لتصل شهادة العميل الموقّعة من `step-ca` مباشرةً إلى Tonic.
  - **بديل داخلي خلف Headscale:** إنهاء TLS عند NGinx محصوراً بعناوين VPN الخاصة فقط مع توثيق الثقة المتبادلة.
## السجل التشفيري وMerkle Root (المهمة #14)
- مفتاح توقيع التدقيق المستقل في OpenBao: `restoerp-audit` (`BAO_AUDIT_TRANSIT_KEY`) مع بادئتي فصل النطاق `RESTOERP_AUDIT_V1:` و`RESTOERP_MERKLE_V1:`.
- الهجرة: `migrations/0004_audit_hash_chain.sql` (`tenant_chain_heads`, `audit_hash_chain`, `daily_merkle_roots` مع `FORCE RLS` و`REVOKE UPDATE, DELETE, TRUNCATE` صراحةً على `audit_hash_chain` لدور `resto_app_rw`).
- إذا أُنشئ دور `resto_app_rw` بعد تطبيق الهجرات، أعد تشغيل كتل `GRANT/REVOKE` في الهجرات `0001`–`0005`.
- **تقسيم اليوم في `daily_merkle_roots`:** يعتمد على **`entry_epoch_ms` محوّلاً إلى UTC** (`[00:00:00Z, +86400000ms)`) لضمان تطابق الجذر مع Scala 3 / Spring Batch (#17).
- **توافق Scala 3 (#17):** معادلة السلسلة وجذر Merkle (بادئة `0x00` للأوراق و`0x01` للعقد الداخلية) موثّقة ومختبرة بمتجهات ثابتة في `crates/resto-core/src/ledger.rs`.

## الاشتراكات اليدوية للسحابة (المهمة #15)
- طرق الدفع المسموح بها حصرياً: `CASH` و`BANK_TRANSFER` (بدون أي بوابات دفع خارجية).
- الهجرة: `migrations/0005_manual_subscriptions.sql` مع فهرس فريد جزئي عبر جميع المستأجرين `uq_sub_payments_active_bank_ref` لمنع تكرار `transfer_reference` في `PENDING`/`APPROVED`.
- دورة الحياة: `TRIAL ← ACTIVE ← GRACE_PERIOD ← SUSPENDED`، مع حارس الكتابة (`SubscriptionWriteGuard`) لمنع التعديلات عند `SUSPENDED` وإبقاء تسجيل الدخول وقراءة الاشتراك ورفع الحوالة ومسارات SuperDev متاحة للتجديد.
- **سياسة `SyncOfflineOrders` أثناء `SUSPENDED`:** يُسمح بتفريغ الفواتير الأوفلاين المنشأة قبل `suspended_at` حتى لا تحدث فجوة محاسبية، بينما تُمنع الكتابة السحابية الجديدة.

## نظام ولاء الزبائن (المهمة #18)
- الهجرة: `migrations/0006_loyalty_schema.sql` (`loyalty_programs`, `customer_loyalty_accounts`, `loyalty_transactions` كدفتر Append-Only مع `REVOKE UPDATE, DELETE, TRUNCATE` و`FORCE RLS`).
- عقد رسالة RabbitMQ المتوقعة (`order.delivered.loyalty` للمهمة #16):
```json
{
  "event_id": "uuid",
  "idempotency_key": "uuid",
  "tenant_id": "uuid",
  "customer_id": "uuid-or-null",
  "customer_phone": "+218911234567",
  "order_id": "uuid",
  "order_subtotal_minor": 2550,
  "delivery_fee_minor": 500,
  "currency_minor_factor": 100,
  "occurred_at_epoch_ms": 1735747200000
}
```
- **الخصوصية:** لا تُسجَّل أرقام الهواتف أو أسماء الزبائن داخل `audit_hash_chain` (`LOYALTY`).

## توليد شهادات اختبار محلية بـ OpenSSL
  ```bash
  openssl req -x509 -newkey ed25519 -nodes -keyout ca.key -out ca.crt -subj "/CN=RestoDevCA" -days 365
  openssl req -newkey ed25519 -nodes -keyout server.key -out server.csr -subj "/CN=localhost"
  openssl x509 -req -in server.csr -CA ca.crt -CAkey ca.key -CAcreateserial -out server.crt -days 90
  ```

## هوية المستأجر داخل شهادات mTLS (`step-ca` / gRPC)

يطابق خادم `Tonic gRPC` (`OrderSyncService` و`KitchenStreamService` و`DriverDispatchStreamService`) هوية المستأجر في شهادة العميل الورقية (`peer_certs()[0]`) مع `tenant_id` داخل `JWT` ورسالة الطلب.

### الصيغ المعتمدة
- **`SAN URI` (مُوصى به):** `urn:restoerp:tenant:<uuid>`
- **`SAN DNS`:** `tenant-<uuid>`
- **`Subject CN`:** `tenant:<uuid>`

### متغير البيئة
- **`GRPC_REQUIRE_CERT_TENANT_CLAIM`:** الافتراضي `true` خارج `local_dev` (يرفض الشهادات التي لا تحمل ادعاء مستأجر بـ `PermissionDenied`). يمكن ضبطه مؤقتاً إلى `false` أثناء ترحيل الشهادات فقط، لكن **متى وُجد ادعاء صالح في الشهادة تُفرَض مطابقته دائماً مع `JWT` والطلب**.

### مثال توليد شهادة اختبار عبر `step`
```bash
step ca certificate "tenant:<TENANT_UUID>" client.crt client.key \
  --san "urn:restoerp:tenant:<TENANT_UUID>"
```
