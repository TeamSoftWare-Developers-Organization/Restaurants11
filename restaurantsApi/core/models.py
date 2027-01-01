from datetime import time
from decimal import Decimal, ROUND_HALF_UP

from django.core.exceptions import ValidationError
from django.core.validators import MaxValueValidator, MinValueValidator
from django.db import IntegrityError, models, transaction
from django.db.models import Sum
from django.utils import timezone


class RestaurantSettings(models.Model):
    name = models.CharField(max_length=255, default="RestoSystem", verbose_name="اسم المطعم أو النظام")
    owner_name = models.CharField(max_length=255, null=True, blank=True, verbose_name="اسم صاحب المطعم / المدير")
    logo = models.ImageField(upload_to="restaurant/", null=True, blank=True, verbose_name="شعار المطعم")
    address = models.TextField(null=True, blank=True, verbose_name="العنوان بالكامل")
    phone = models.CharField(max_length=20, null=True, blank=True, verbose_name="رقم الهاتف الأساسي")
    secondary_phone = models.CharField(max_length=20, null=True, blank=True, verbose_name="رقم هاتف إضافي / شكاوى")
    email = models.EmailField(max_length=255, null=True, blank=True, verbose_name="البريد الإلكتروني")
    tax_number = models.CharField(max_length=100, null=True, blank=True, verbose_name="الرقم الضريبي")
    commercial_record = models.CharField(max_length=100, null=True, blank=True, verbose_name="السجل التجاري")
    bio = models.TextField(
        null=True,
        blank=True,
        default="نظام رستو تك • تطوير فريق TechTwo",
        verbose_name="نبذة عن المطعم أو الشعار الترويجي",
    )
    website = models.CharField(max_length=255, null=True, blank=True, verbose_name="الموقع الإلكتروني أو صفحة التواصل")

    # Financials
    currency = models.CharField(max_length=10, default="د.ل", verbose_name="العملة الافتراضية")
    tax_rate = models.DecimalField(
        max_digits=5,
        decimal_places=2,
        default=Decimal("0.00"),
        validators=[MinValueValidator(Decimal("0.00")), MaxValueValidator(Decimal("100.00"))],
        verbose_name="نسبة الضريبة",
    )

    # Operational
    invoice_footer_message = models.TextField(null=True, blank=True, default="شكراً لزيارتكم!")
    is_delivery_enabled = models.BooleanField(default=True)
    default_delivery_fee = models.DecimalField(
        max_digits=10,
        decimal_places=2,
        default=Decimal("0.00"),
        validators=[MinValueValidator(Decimal("0.00"))],
    )

    # Invoice & Printing Templates
    sales_invoice_template = models.CharField(max_length=50, default="thermal_80mm", verbose_name="قالب فاتورة المبيعات")
    purchase_invoice_template = models.CharField(max_length=50, default="classic_clean", verbose_name="قالب فاتورة المشتريات")
    purchase_return_template = models.CharField(max_length=50, default="standard_voucher", verbose_name="قالب سند مرتجع الشراء")
    auto_print_on_checkout = models.BooleanField(default=False, verbose_name="طباعة تلقائية فور الدفع")
    show_logo_sales = models.BooleanField(default=True, verbose_name="إظهار الشعار في فواتير المبيعات")
    show_logo_purchases = models.BooleanField(default=True, verbose_name="إظهار الشعار في فواتير المشتريات")
    show_logo_returns = models.BooleanField(default=True, verbose_name="إظهار الشعار في سندات المرتجع")
    show_qr_code = models.BooleanField(default=False, verbose_name="إظهار رمز الاستجابة السريعة QR Code")
    sales_invoice_terms = models.TextField(
        null=True,
        blank=True,
        default="الأسعار تشمل ضريبة القيمة المضافة إن وجدت • البضاعة المباعة تستبدل خلال 24 ساعة",
        verbose_name="شروط وسياسة فاتورة المبيعات",
    )
    purchase_invoice_terms = models.TextField(
        null=True,
        blank=True,
        default="تم فحص واستلام البضاعة بحالة جيدة ومطابقتها لأمر الشراء",
        verbose_name="ملاحظات وشروط فاتورة الشراء",
    )
    purchase_return_terms = models.TextField(
        null=True,
        blank=True,
        default="يعتبر هذا السند إشعار خصم رسمي معتمد لتسوية حساب المورد",
        verbose_name="شروط سند مرتجع المشتريات",
    )

    # Biometric Attendance Device
    biometric_device_ip = models.CharField(max_length=100, default="192.168.1.201", verbose_name="عنوان IP لجهاز البصمة الشبكي")
    biometric_device_port = models.IntegerField(
        default=4370,
        validators=[MinValueValidator(1), MaxValueValidator(65535)],
        verbose_name="منفذ جهاز البصمة الشبكي",
    )

    # سياسة مواعيد العمل والخصومات المعتمدة من الأدمن
    default_work_start_time = models.TimeField(
        null=True,
        blank=True,
        default=time(9, 0),
        verbose_name="موعد الحضور الافتراضي المجدول",
    )
    default_work_end_time = models.TimeField(
        null=True,
        blank=True,
        default=time(17, 0),
        verbose_name="موعد الانصراف الافتراضي المجدول",
    )
    default_late_grace_period_minutes = models.IntegerField(
        default=15,
        validators=[MinValueValidator(0)],
        verbose_name="فترة السماح الافتراضية بالتأخير (بالدقائق)",
    )
    default_late_deduction_amount = models.DecimalField(
        max_digits=10,
        decimal_places=2,
        default=Decimal("0.00"),
        validators=[MinValueValidator(Decimal("0.00"))],
        verbose_name="قيمة خصم التأخير الافتراضية المحددة من Admin (د.ل)",
    )
    default_absence_deduction_amount = models.DecimalField(
        max_digits=10,
        decimal_places=2,
        default=Decimal("0.00"),
        validators=[MinValueValidator(Decimal("0.00"))],
        verbose_name="قيمة خصم الغياب الافتراضية لليوم المحددة من Admin (د.ل)",
    )

    def save(self, *args, **kwargs):
        # فرض سجل وحيد دائماً (Singleton) لمنع إنشاء سجلات مكررة
        self.pk = 1
        return super().save(*args, **kwargs)

    @classmethod
    def load(cls):
        try:
            with transaction.atomic():
                obj, _ = cls.objects.get_or_create(pk=1)
                return obj
        except IntegrityError:
            return cls.objects.get(pk=1)

    def __str__(self):
        return self.name or "RestoSystem"

    class Meta:
        verbose_name = "إعدادات المطعم"
        verbose_name_plural = "إعدادات المطعم"


class ZakatCalculation(models.Model):
    YEAR_TYPE_CHOICES = [
        ("HIJRI", "حول هجري (2.5%)"),
        ("GREGORIAN", "حول شمسي / ميلادي (2.577%)"),
    ]
    STATUS_CHOICES = [
        ("PENDING", "مستحقة لم تدفع"),
        ("PARTIALLY_PAID", "مدفوعة جزئياً"),
        ("PAID", "مدفوعة بالكامل"),
    ]

    title = models.CharField(max_length=150, verbose_name="عنوان الحسبة / السنة المالية")
    date_calculated = models.DateField(default=timezone.localdate, verbose_name="تاريخ الحسبة")
    year_type = models.CharField(max_length=15, choices=YEAR_TYPE_CHOICES, default="HIJRI", verbose_name="نوع الحول")

    # Gold Nisab Benchmark
    gold_gram_price = models.DecimalField(max_digits=10, decimal_places=2, default=Decimal("0.00"), verbose_name="سعر جرام الذهب عيار 24 (د.ل)")
    nisab_threshold = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="قيمة النصاب (85 جرام ذهب)")
    is_nisab_reached = models.BooleanField(default=True, verbose_name="هل بلغ النصاب")

    # Assets (الأصول الزكوية)
    cash_in_hand = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="النقدية بالخزينة والصناديق")
    cash_in_bank = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="الأرصدة المصرفية")
    inventory_value = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="قيمة البضاعة والمخزون المعد للبيع والتشغيل")
    accounts_receivable = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="ديون وذمم مرجوة السداد")
    other_zakatable_assets = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="أصول أخرى خاضعة للزكاة")
    total_assets = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="إجمالي الأصول الزكوية")

    # Liabilities (الخصوم والالتزامات الواجب خصمها)
    accounts_payable = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="مستحقات الموردين والديون العاجلة")
    accrued_expenses = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="مصروفات ورواتب مستحقة")
    other_liabilities = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="خصوم والتزامات أخرى عاجلة")
    total_liabilities = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="إجمالي الخصوم الواجب خصمها")

    # Net Base & Due
    net_zakat_base = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="صافي الوعاء الزكوي")
    zakat_percentage = models.DecimalField(max_digits=6, decimal_places=3, default=Decimal("2.500"), verbose_name="نسبة الزكاة المطبقة (%)")
    zakat_due = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="مقدار الزكاة الواجب إخراجها")
    zakat_paid = models.DecimalField(max_digits=12, decimal_places=2, default=Decimal("0.00"), verbose_name="الزكاة المدفوعة فعلياً")
    status = models.CharField(max_length=20, choices=STATUS_CHOICES, default="PENDING", verbose_name="حالة السداد")
    notes = models.TextField(blank=True, null=True, verbose_name="ملاحظات")
    created_at = models.DateTimeField(auto_now_add=True)

    class Meta:
        verbose_name = "حسبة زكاة"
        verbose_name_plural = "سجل حسابات الزكاة"
        ordering = ["-created_at"]

    def recalculate_totals(self) -> None:
        """توحيد الحسابات الشرعية والمحاسبية للزكاة قبل الحفظ"""
        precision = Decimal("0.01")
        self.total_assets = (
            (self.cash_in_hand or Decimal("0.00"))
            + (self.cash_in_bank or Decimal("0.00"))
            + (self.inventory_value or Decimal("0.00"))
            + (self.accounts_receivable or Decimal("0.00"))
            + (self.other_zakatable_assets or Decimal("0.00"))
        ).quantize(precision, rounding=ROUND_HALF_UP)

        self.total_liabilities = (
            (self.accounts_payable or Decimal("0.00"))
            + (self.accrued_expenses or Decimal("0.00"))
            + (self.other_liabilities or Decimal("0.00"))
        ).quantize(precision, rounding=ROUND_HALF_UP)

        self.net_zakat_base = max(Decimal("0.00"), self.total_assets - self.total_liabilities).quantize(
            precision, rounding=ROUND_HALF_UP
        )

        gold_price = self.gold_gram_price or Decimal("0.00")
        if gold_price > 0:
            self.nisab_threshold = (gold_price * Decimal("85")).quantize(precision, rounding=ROUND_HALF_UP)

        self.is_nisab_reached = self.net_zakat_base >= (self.nisab_threshold or Decimal("0.00"))

        match self.year_type:
            case "GREGORIAN":
                if not self.zakat_percentage or self.zakat_percentage == Decimal("2.500"):
                    self.zakat_percentage = Decimal("2.577")
            case _:
                if not self.zakat_percentage:
                    self.zakat_percentage = Decimal("2.500")

        match self.is_nisab_reached:
            case True:
                self.zakat_due = (self.net_zakat_base * (self.zakat_percentage / Decimal("100"))).quantize(
                    precision, rounding=ROUND_HALF_UP
                )
            case False:
                self.zakat_due = Decimal("0.00")

        paid = self.zakat_paid or Decimal("0.00")
        match (self.zakat_due <= Decimal("0.00"), paid >= self.zakat_due, paid > Decimal("0.00")):
            case (True, _, _) | (_, True, _):
                self.status = "PAID"
            case (_, False, True):
                self.status = "PARTIALLY_PAID"
            case _:
                self.status = "PENDING"

    def save(self, *args, **kwargs):
        self.recalculate_totals()
        return super().save(*args, **kwargs)

    def __str__(self):
        return f"{self.title} - {self.zakat_due} د.ل"


class ZakatDisbursement(models.Model):
    zakat_calc = models.ForeignKey(
        ZakatCalculation,
        on_delete=models.CASCADE,
        related_name="disbursements",
        verbose_name="حسبة الزكاة المرجعية",
    )
    amount = models.DecimalField(
        max_digits=10,
        decimal_places=2,
        validators=[MinValueValidator(Decimal("0.01"))],
        verbose_name="المبلغ المدفوع (د.ل)",
    )
    recipient_category = models.CharField(max_length=100, default="الفقراء والمساكين", verbose_name="مصرف الزكاة (الجهة المستفيدة)")
    recipient_name = models.CharField(max_length=150, blank=True, null=True, verbose_name="اسم المستفيد أو الجمعية")
    disbursed_at = models.DateField(default=timezone.localdate, verbose_name="تاريخ الإخراج")
    payment_method = models.CharField(max_length=50, default="نقداً من الخزينة", verbose_name="طريقة الدفع")
    notes = models.CharField(max_length=255, blank=True, null=True, verbose_name="ملاحظات وسند الصرف")
    created_at = models.DateTimeField(auto_now_add=True)

    class Meta:
        verbose_name = "دفعة زكاة"
        verbose_name_plural = "دفعات إخراج الزكاة"
        ordering = ["-disbursed_at"]

    def _sync_parent_paid_amount(self) -> None:
        total_paid = self.zakat_calc.disbursements.aggregate(total=Sum("amount"))["total"] or Decimal("0.00")
        self.zakat_calc.zakat_paid = total_paid
        self.zakat_calc.save()

    def save(self, *args, **kwargs):
        with transaction.atomic():
            res = super().save(*args, **kwargs)
            self._sync_parent_paid_amount()
            return res

    def delete(self, *args, **kwargs):
        with transaction.atomic():
            parent = self.zakat_calc
            res = super().delete(*args, **kwargs)
            total_paid = parent.disbursements.aggregate(total=Sum("amount"))["total"] or Decimal("0.00")
            parent.zakat_paid = total_paid
            parent.save()
            return res

    def __str__(self):
        return f"صرف زكاة: {self.amount} د.ل إلى {self.recipient_category}"


class SystemLicense(models.Model):
    """
    نموذج الترخيص وإدارة مفتاح المنتج والفترة التجريبية للنظام
    """
    LICENSE_TYPE_CHOICES = [
        ("TRIAL", "فترة تجريبية (15 يوماً)"),
        ("LIFETIME", "ترخيص دائم مدى الحياة"),
        ("CLOUD", "ترخيص سحابي غير محدود (Cloud Unlimited)"),
    ]

    tenant_id = models.CharField(
        max_length=64,
        default="default",
        db_index=True,
        verbose_name="معرف المستأجر/النطاق (Tenant ID)",
    )
    machine_id = models.CharField(max_length=64, unique=True, verbose_name="معرف الجهاز الفريد (Machine ID)")
    installed_at = models.DateTimeField(default=timezone.now, verbose_name="تاريخ أول تثبيت وتشغيل")
    trial_days = models.PositiveIntegerField(default=15, verbose_name="عدد الأيام التجريبية")
    trial_hours = models.FloatField(default=360.0, verbose_name="مدة الفترة التجريبية بالساعات")
    is_activated = models.BooleanField(default=False, verbose_name="هل النظام مفعل بصفة دائمة")
    product_key = models.CharField(max_length=512, blank=True, null=True, verbose_name="مفتاح أو رمز الترخيص المسجل")
    signature_version = models.CharField(
        max_length=16,
        default="hmac_v1",
        verbose_name="إصدار التوقيع (hmac_v1 / ed25519_v2)",
    )
    activated_at = models.DateTimeField(blank=True, null=True, verbose_name="تاريخ ووقت التفعيل")
    license_type = models.CharField(max_length=20, choices=LICENSE_TYPE_CHOICES, default="TRIAL", verbose_name="نوع الترخيص")

    class Meta:
        verbose_name = "ترخيص النظام"
        verbose_name_plural = "تراخيص النظام"

    def __str__(self):
        match (self.license_type, bool(self.is_activated)):
            case ("CLOUD", _):
                return f"ترخيص الجهاز [{self.machine_id}] - ترخيص سحابي غير محدود ☁️"
            case (_, True):
                return f"ترخيص الجهاز [{self.machine_id}] - مفعل"
            case _:
                return f"ترخيص الجهاز [{self.machine_id}] - تجريبي ({self.remaining_trial_formatted} متبقية)"

    @property
    def trial_duration_seconds(self) -> int:
        if self.license_type == "CLOUD" or (self.license_type == "LIFETIME" and self.is_activated):
            return 86400 * 3650
        raw_hours = getattr(self, "trial_hours", None)
        hours = 360.0 if raw_hours is None else max(0.0, float(raw_hours))
        return int(hours * 3600)

    @property
    def elapsed_seconds(self) -> int:
        if self.license_type == "CLOUD" or (self.license_type == "LIFETIME" and self.is_activated):
            return 0
        if not self.installed_at:
            return self.trial_duration_seconds + 1
        now = timezone.now()
        if now < self.installed_at:
            return self.trial_duration_seconds + 1
        return max(0, int((now - self.installed_at).total_seconds()))

    @property
    def remaining_trial_seconds(self) -> int:
        if self.license_type == "CLOUD" or (self.license_type == "LIFETIME" and self.is_activated):
            return 86400 * 3650
        return max(0, self.trial_duration_seconds - self.elapsed_seconds)

    @property
    def is_trial_active(self) -> bool:
        if self.license_type == "CLOUD" or (self.license_type == "LIFETIME" and self.is_activated):
            return False
        return self.remaining_trial_seconds > 0

    @property
    def remaining_trial_minutes(self) -> int:
        return self.remaining_trial_seconds // 60

    @property
    def remaining_trial_days(self) -> int:
        return self.remaining_trial_seconds // 86400

    @property
    def remaining_trial_formatted(self) -> str:
        match (self.license_type, bool(self.is_activated)):
            case ("CLOUD", _):
                return "ترخيص سحابي غير محدود ☁️"
            case ("LIFETIME", True):
                return "مفعل دائماً"

        secs = self.remaining_trial_seconds
        if secs <= 0:
            return "انتهت التجربة"

        days = secs // 86400
        rem_day_secs = secs % 86400
        hours = rem_day_secs // 3600
        mins = (rem_day_secs % 3600) // 60
        rem_secs = rem_day_secs % 60

        match (days > 0, hours > 0, mins > 0):
            case (True, _, _):
                return f"{days} يوم و {hours} ساعة و {mins} دقيقة"
            case (False, True, _):
                return f"{hours} ساعة و {mins} دقيقة و {rem_secs} ثانية"
            case (False, False, True):
                return f"{mins} دقيقة و {rem_secs} ثانية"
            case (False, False, False):
                return f"{rem_secs} ثانية"

    @property
    def is_valid(self) -> bool:
        match self.license_type:
            case "CLOUD":
                return True
            case "LIFETIME":
                return bool(self.is_activated and (self.product_key or "").strip())
            case _:
                return bool(self.is_activated or self.is_trial_active)


class RevokedLicense(models.Model):
    """
    قائمة الإلغاء والعزل للتراخيص أو التجارب المسروقة/المتضررة.
    تسمح بعزل tenant_id أو machine_id أو بصمة مفتاح دون التأثير على بقية العملاء.
    """
    tenant_id = models.CharField(max_length=64, blank=True, default="", db_index=True, verbose_name="معرف المستأجر")
    machine_id = models.CharField(max_length=64, blank=True, default="", db_index=True, verbose_name="معرف الجهاز")
    token_hash = models.CharField(max_length=64, blank=True, default="", db_index=True, verbose_name="بصمة SHA-256 للمفتاح/الرمز")
    reason = models.CharField(max_length=255, blank=True, default="", verbose_name="سبب الإلغاء أو العزل")
    revoked_at = models.DateTimeField(default=timezone.now, verbose_name="تاريخ الإلغاء")

    class Meta:
        verbose_name = "ترخيص ملغى / معزول"
        verbose_name_plural = "التراخيص الملغاة / المعزولة"

    def __str__(self):
        target = self.machine_id or self.tenant_id or self.token_hash[:12]
        return f"ملغى: {target} ({self.reason or 'بدون سبب'})"
