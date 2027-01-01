# خادم السحابة `resto-cloud` (المهمة #11)

الأساس الهيكلي لخادم **RestoERP Enterprise Backend** بلغة Rust (`Axum + tokio + sqlx`) مع عزل بيانات المطاعم على مستوى PostgreSQL (`tenant_id` + `FORCE ROW LEVEL SECURITY`)، بدون التأثير على خادم Django أو بناء Windows الحالي.

## الهيكل
- `crates/resto-core`: أنواع مشتركة (`TenantId`، `CoreError`)، وجاهز لوحدات التحقق `Ed25519` (`RS2.*`) والسجل التشفيري.
- `crates/resto-server`: خادم Axum مع `TraceLayer`، `TimeoutLayer`، `DefaultBodyLimit`، تسجيل JSON، وإيقاف آمن.
- `migrations/0001_tenant_rls_foundation.sql`: جدولا `tenants` و`tenant_settings` مع `ENABLE` و`FORCE ROW LEVEL SECURITY` وسياسة `USING` و`WITH CHECK`.

## ضوابط عزل PostgreSQL وPgBouncer
1. **فصل أدوار قاعدة البيانات:**
   - **الهجرات (`0001_*.sql`):** تُشغَّل بدور مالك ثابت (`owner`) يُحفظ في OpenBao KV v2.
   - **وقت التشغيل:** يتصل خادم Axum بدور `resto_app_rw` (بدون `SUPERUSER` وبدون `BYPASSRLS`).
2. **معاملات معزولة فقط (`set_config(..., true)`):**
   استخدم دائماً `db::begin_tenant_tx(&pool, tenant_id)` التي تستدعي `SELECT set_config('app.current_tenant_id', $1, true)` داخل معاملة؛ يُمنع استخدام `SET` على مستوى الجلسة.
3. **PgBouncer Transaction Pooling:**
   اضبط `DB_DISABLE_PREPARED_CACHE=true` لتفعيل `statement_cache_capacity(0)`.

## الاختبارات
```bash
cd resto-cloud
cargo check --workspace
cargo test --workspace

# اختبار تكامل RLS على PostgreSQL حقيقي بدور غير مالك بدون BYPASSRLS:
TEST_DATABASE_URL="postgresql://resto_app_rw:PASS@127.0.0.1:5432/restoerp" \
  cargo test --workspace -- --ignored
```
