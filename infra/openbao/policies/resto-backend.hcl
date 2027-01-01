# سياسة أقل الصلاحيات لخادم RestoERP (لا يُستخدم root token داخل التطبيق أبداً)

# توقيع التراخيص باستخدام Transit Ed25519
path "transit/sign/restoerp-license" {
  capabilities = ["update"]
}

# قراءة المفتاح العام فقط (بدون أي صلاحية لتصدير المفتاح الخاص أو حذفه)
path "transit/keys/restoerp-license" {
  capabilities = ["read"]
}

# مفتاح توقيع السجل التشفيري وجذور Merkle (منفصل تماماً عن مفتاح التراخيص)
path "transit/sign/restoerp-audit" {
  capabilities = ["update"]
}

path "transit/keys/restoerp-audit" {
  capabilities = ["read"]
}

# قراءة الأسرار الثابتة للتطبيق (SECRET_KEY / SUPERDEV_MASTER_PASSCODE / دور الهجرات)
path "secret/data/restoerp/cloud/*" {
  capabilities = ["read"]
}

# استخراج اعتمادات PostgreSQL الديناميكية قصيرة العمر لوقت التشغيل فقط
path "database/creds/resto-runtime" {
  capabilities = ["read"]
}
