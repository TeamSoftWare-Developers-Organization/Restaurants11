# دليل التنفيذ الميداني لمحضر المناورة `#31 (v3)`

> يُستخدم هذا الدليل على بيئة **Staging** المعزولة فقط (لا تُستعمل بيانات أو مفاتيح الإنتاج).
> **حالة الإغلاق المرحلي (`8/36` مكتمل):** التحقق المحلي + مسارات CI الثلاثة خضراء على `origin/main @ 8edf690` / `3a910bf`. تُؤجَّل بنود VPS الحيّة (`a1_4`, `a5_1`, `a7_2`, `a7_3`، الجزء الحي من `a7_1`، واستخراج `SSL_PINS_SHA256` في `a7_4`) لحين حجز وتجهيز `p1` (يُمنع استخراج بصمة من نطاق Vercel).

## 1. الحالة المبدئية (تم التحقق برمجياً vs ينتظر Staging)

| البند | التحقق البرمجي / CI | التنفيذ الحي على Staging |
| :--- | :---: | :---: |
| مفاتيح OpenBao المستقلة (`RUN_ENV=prod`) | ✅ سكربت `infra/openbao/bootstrap_staging_secrets.sh` | ⏳ يُشغَّل على خادم Staging |
| دور `resto_app_rw` + TLS (`sslmode=require`) + `pg_roles` | ✅ سكربت `infra/postgres/verify_staging_role_tls.sh` + CI `postgres:17` | ⏳ يُشغَّل عبر Headscale |
| تجهيز `Tenant A` / `Tenant B` وحسابات الأدوار (5 `DRIVER` + `MANAGER`/`CASHIER`/`WAITER`/`is_superdev`) | — | ⏳ يُنفَّذ بـ `psql` مع هاشات Argon2id عشوائية |
| توقيع APK + `step-ca` + بناء `restaurant-frontend` | ✅ `android-unsigned-check` (`R8` + `--obfuscate` + `freerasp 9.2.1`) و`next build` (`32/32`) | ⏳ توقيع بـ `key.properties` والتجربة على هاتف فعلي |
| تدوير مفتاح `restoerp-audit` (`v1 → v2`) | ✅ `verify_entries_supports_multi_key_version_and_detects_breaks` | ⏳ `bao write -f transit/keys/restoerp-audit/rotate` ثم `verifyAuditChain` |
| طلب `READY` وحجب PII في `ORDER_READY` و`FCM` | ✅ `RedactedDispatchOut` خالٍ من الاسم/الهاتف/العنوان/`lat`/`lng` | ⏳ فحص الحمولة الفعلية على الهواتف الخمسة |
| إيقاف Redis وتكرار سباق 5 سائقين | ✅ `five_concurrent_drivers_only_one_acquires_lock` + تحديث PG الشرطي | ⏳ إيقاف Redis مؤقتاً ثم إعادة التشغيل |
| تكرار `order.delivered.loyalty` + `retryPendingDeliveryLoyalty` | ✅ فريد `uq_loyalty_earn_per_order` + طفرة `retryPendingDeliveryLoyalty` | ⏳ إعادة التسليم 2–3 مرات في RabbitMQ |
| سباق `settleDriverCustody` وتكرار `treasury_receipt_no` | ✅ `FOR UPDATE` + `UNIQUE (tenant_id, treasury_receipt_no)` + `REVOKE UPDATE/DELETE` | ⏳ إطلاق طلبَين متزامنَين في Staging |
| دفعة مزامنة أوفلاين (مكررة + معدّلة) | ✅ `valid_chain_passes_and_tampering_fails` + `MAX_OFFLINE_SYNC_BATCH = 200` | ⏳ فحص `DUPLICATE_IGNORED` و`REJECTED_HASH_CHAIN_BROKEN` |
| تعديل بايت في رخصة `RS2.*` | ✅ `rs2_verification_accepts_valid_and_rejects_tampered` | ⏳ تمرير رخصة معدّلة إلى `verifyLicenseToken` |
| تعليق `Tenant B` (`SUSPENDED`) و`Write-Guard` | ✅ `suspended_write_guard_blocks_mutations_and_rbac_protects_superdev_subs` | ⏳ تأكيد Trigger `sync_tenant_status_from_subscription` |
| `/internal/**` + `dailyMerkleAnchorJob` + R2 (`.ots`) | ✅ `ledger_v1.json` + نجاح `JVM #6` + `ExecutiveBriefService` Fail-Closed | ⏳ تشغيل Job ورفع `.ots` (`PENDING → ANCHORED`) |
| `SSL Pinning` + `FLAG_SECURE` + `freeRASP 9.2.1` | ✅ اختبارات Dart (`13/13`) + بناء Android R8 | ⏳ اختبار `mitmproxy` ولقطة الشاشة على هاتف فعلي |
| تنظيف Staging وتدوير الأسرار بعد المناورة | — | ⏳ حذف قواعد التجربة وإلغاء جميع مفاتيح وشهادات Staging |

---

## 2. أوامر التشغيل المباشرة على Staging

```bash
# 1) مفاتيح OpenBao المستقلة (RUN_ENV=prod)
RUN_ENV=prod BAO_ADDR="http://127.0.0.1:8200" ./infra/openbao/bootstrap_staging_secrets.sh

# 2) التحقق من دور resto_app_rw وTLS وpg_roles وpg_class
DATABASE_URL="postgres://resto_app_rw:<PASS>@<HEADSCALE_PG_IP>:5432/<DB>?sslmode=require" \
  ./infra/postgres/verify_staging_role_tls.sh

# 3) تدوير مفتاح التدقيق (v1 -> v2)
bao write -f transit/keys/restoerp-audit/rotate

# 4) توقيع APK وإنتاج رموز الفحص (خارج Git)
API_BASE_URL=https://<STAGING_API> \
SSL_PIN_ALLOWED_HOST=<STAGING_API_HOST> \
SSL_PINS_SHA256="<ACTIVE_SHA256>,<BACKUP_SHA256>" \
RASP_SIGNING_CERT_HASHES="<KEYSTORE_SHA256_BASE64>" \
./resto-mobile/scripts/build_release.sh
```

---

## 3. بنود جاهزية الإنتاج (`g4` — مصنّفة)
**مستقلة عن VPS:**
1. تدوير أي مفتاح API ظهر في المحادثات فوراً من لوحة تحكم المزوّد (خطوة يدوية).
2. *(مُنجز على `8af8277`)* إزالة `verify_token_manually.py` وتفعيل `.gitleaks.toml` (`GITLEAKS_DIR_RC=0`).

**مؤجّلة لحين تجهيز `p1` (VPS / الإنتاج):**
3. تنفيذ `ALTER USER` لتغيير كلمة مرور PostgreSQL الفعلية.
4. إنشاء مفاتيح الإنتاج داخل **OpenBao** وحفظ مفاتيح فك القفل (`unseal keys`) خارج الخادم.
5. إيقاف `ALLOW_LEGACY_HMAC_KEYS` بعد ترحيل العملاء القدامى إلى `RS2.*`.
