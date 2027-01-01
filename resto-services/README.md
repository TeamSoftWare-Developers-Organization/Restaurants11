# خدمات التحليل والدفعات المساندة `resto-services` (المهمة #17)

تقتصر هذه الخدمات على 3 وظائف مساندة فقط دون تكرار أي API من نواة Rust (`resto-cloud/`):
1. **`scala-domain` (Scala 3.3.4):**
   - `ZakatCalculator`: حساب الزكاة بـ `BigDecimal` فقط مع معلمات قابلة للضبط وتوثيق الافتراضات.
   - `BcgMatrixClassifier`: تصنيف أصناف القائمة (`STAR` / `PLOWHORSE` / `PUZZLE` / `DOG`) وفق Kasavana & Smith.
   - `LedgerCrypto`: مطابق حرفياً لـ `resto-cloud/crates/resto-core/src/ledger.rs` (المهمة #14).
2. **Spring Batch 5.x + OpenTimestamps + R2:**
   - استخدام `ProcessBuilder` بمصفوفة معاملات مباشرة فقط (بدون shell interpolation).
   - دورة الحالة متوافقة مع قيد `CHECK` في هجرة `0004`: تبقى `PENDING` مع حفظ `ots_r2_key` بعد `ots stamp`، ولا تتحول إلى `ANCHORED` إلا بعد نجاح `ots upgrade/verify`.
3. **Spring AI (`ollama` / `openai` / `gemini`):**
   - المزوّد الافتراضي `ollama` محلياً بدون مفاتيح مدفوعة، مع Fail-Closed للمزودات السحابية وحارس تقليص البيانات (Data Minimization).

## البناء والاختبار
يتطلب **Java 21+** و**Maven 3.9+**:
```bash
cd resto-services
mvn test
```

## الأمان
- الخادم مقيّد افتراضياً على `127.0.0.1:8090` للاستخدام الداخلي خلف Headscale VPN.
- جميع مسارات `/internal/**` محمية بفلتر `JWT` (`JWT_SECRET >= 32` بايت)، ومسارات `/internal/batch/**` محصورة بـ `is_superdev`.
- Actuator يقتصر على `/actuator/health/liveness` و`/actuator/health/readiness` مع `show-details: never`.
