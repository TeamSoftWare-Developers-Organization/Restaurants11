# بنية OpenBao لنظام RestoERP (المهمة #7)

يوفر هذا المجلد إعداداً محلياً جاهزاً لـ **OpenBao** مع تخزين `raft` فعلي (بدون وضع `-dev`)، مقيّداً على `127.0.0.1:8200` أثناء التطوير، وجاهزاً للربط خلف **Headscale VPN** و**TLS** في الإنتاج.

## 1. التشغيل والتهيئة الأولية
```bash
cd infra/openbao
docker compose up -d

export BAO_ADDR="http://127.0.0.1:8200"
docker exec -it restoerp-openbao bao operator init -key-shares=3 -key-threshold=2
# احفظ مفاتيح فك القفل خارج السيرفر ولا ترفعها إلى Git أبداً!
docker exec -it restoerp-openbao bao operator unseal
docker exec -it restoerp-openbao bao operator unseal

# سجّل الدخول بالـ root token مؤقتاً للإعداد فقط ثم شغّل التهيئة:
bao login
bash ./bootstrap.sh
```

## 2. فصل صلاحية الهجرات عن صلاحية التشغيل الديناميكي
- **وقت التشغيل (`resto_app_rw` — ديناميكي):** تُولَّد بيانات اتصال قصيرة العمر (`1h` إلى `24h`) عبر `database/creds/resto-runtime` بصلاحيات `SELECT, INSERT, UPDATE, DELETE` فقط (ومستقبلاً في المهمة #14 يُسحب `UPDATE, DELETE, TRUNCATE` عن `audit_hash_chain`).
- **وقت النشر والهجرات (دور مالك ثابت):** يُحفظ في **KV v2** تحت `secret/restoerp/cloud/migrations` ويُستدعى فقط أثناء `migrate / ALTER TABLE` حتى لا يفشل حذف الأدوار المؤقتة.

## 3. صيغة توقيع `Ed25519` (`RS2.*`)
دالة التحقق في `restaurantsApi/core/license_service.py` تتحقق من التوقيع مباشرةً على **بايتات الحمولة القياسية الخام** (`canonical JSON bytes`) وليس على بصمة SHA-256. لذلك يرسل `openbao_client.py` نفس البايتات مرمّزةً بـ Base64 إلى `transit/sign/restoerp-license` ويُرجِع:
```
RS2.<base64url_nopad(payload_bytes)>.<base64url_nopad(signature_bytes)>
```

## 4. الانتقال إلى الإنتاج مع Headscale VPN
- استبدل `tls_disable = 1` بشهادة TLS صالحة، واربط `api_addr` و`BAO_ADDR` بعنوان واجهة Headscale الداخلية.
- عطّل استخدام `root token` نهائياً واعتمد `AppRole` (`BAO_ROLE_ID` و`BAO_SECRET_ID`) في الذاكرة فقط.
