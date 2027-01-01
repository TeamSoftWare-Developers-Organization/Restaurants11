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
