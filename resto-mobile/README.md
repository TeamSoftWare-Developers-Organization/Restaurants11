# RestoERP Mobile (`resto-mobile/`)

تطبيقات Flutter لنظام **RestoERP** مبنية على حزمة مشتركة لإعادة الاستخدام بين:
- **`packages/resto_core_client`**: عميل GraphQL مشترك مع:
  - تمرير رابط الخادم عبر `--dart-define=API_BASE_URL=https://...` (مع رفض `http://` خارج وضع التطوير).
  - تخزين التوكنات حصراً داخل `flutter_secure_storage` (Android Keystore / iOS Keychain).
  - تدوير `refreshToken` بنمط **Single-Flight**.
  - تنسيق المبالغ المالية بالوحدات الصغرى (`int`) فقط دون `double`.
  - تحقق محلي من بنية `RQR1.*` (5 أجزاء + debounce) لحماية محاولات القفل الخمس على الخادم.
  - مُسجِّل آمن يحجب التوكنات ورمز QR وأرقام الهواتف.
- **`apps/driver_app`**: تطبيق المناديب (واجهة عربية RTL، دور `DRIVER` فقط) — المهمة **#26**:
  - **المتاحة**: بطاقات مُختزلة (`RedactedDispatch`) مع زر قبول ذري (`claimDeliveryOrder(orderId)` بدون `driverId`) ومعالجة `409 Conflict`.
  - **النشطة**: تكشف تدريجي للخصوصية (`LOCKED` بدون خريطة/عنوان ← مسح `RQR1.*` ← `OUT_FOR_DELIVERY` مع زر الخرائط ← `تم التسليم` مع مسح بيانات الزبون من الذاكرة فوراً).
  - **العهدة والتسويات**: عرض للقراءة فقط (`driverCustodyItems` و`driverSettlements`).

## التشغيل والاختبار محلياً
```bash
cd resto-mobile/packages/resto_core_client
flutter pub get && flutter analyze && flutter test

cd ../../apps/driver_app
flutter pub get && flutter analyze && flutter test
flutter run --dart-define=API_BASE_URL=https://api.example.com
```

> **ملاحظة أمنية:** لا تُضِف ملف `google-services.json` الحقيقي أو أي مفاتيح API إلى Git؛ يتم ربط Firebase FCM محلياً أو عبر أسرار بيئة البناء (CI/CD).
