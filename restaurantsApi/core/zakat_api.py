from collections import defaultdict
from datetime import datetime
from decimal import Decimal, InvalidOperation, ROUND_HALF_UP
from typing import List, Optional

from django.core.exceptions import ObjectDoesNotExist
from django.db import transaction
from django.db.models import DecimalField, ExpressionWrapper, F, Q, Sum
from django.db.models.functions import Coalesce
from django.utils import timezone
from ninja import Router, Schema
from ninja.errors import HttpError
from ninja_jwt.authentication import JWTAuth

from inventory.models import Ingredient, Supplier
from payments.models import Payment, TreasuryTransaction
from .models import ZakatCalculation, ZakatDisbursement

zakat_router = Router(tags=["الزكاة"])

MONEY_PREC = Decimal("0.01")
PCT_PREC = Decimal("0.001")
NISAB_GOLD_GRAMS = Decimal("85")
DEFAULT_GOLD_PRICE = Decimal("380.00")


# --- دوال مساعدة آمنة ---

def _require_manager(request) -> None:
    """التحقق من أن طالب العملية مدير أو مشرف عام"""
    user = getattr(request, "auth", None) or getattr(request, "user", None)
    match bool(user and getattr(user, "is_authenticated", False)):
        case False:
            raise HttpError(401, "غير مصرح: يرجى تسجيل الدخول أولاً.")

    try:
        emp = user.employee_profile
    except (AttributeError, ObjectDoesNotExist):
        emp = None

    perms = (emp.permissions or {}) if emp else {}
    is_mgr = bool(
        user.is_superuser
        or (emp and (emp.role == "manager" or perms.get("is_superdev") is True))
    )
    match is_mgr:
        case False:
            raise HttpError(403, "غير مصرح: قسم حسابات وإخراج الزكاة متاح لإدارة المطعم فقط.")


def _q_money(val) -> Decimal:
    match val:
        case None | "":
            return Decimal("0.00")
        case Decimal() as d:
            return d.quantize(MONEY_PREC, rounding=ROUND_HALF_UP)
        case _:
            try:
                return Decimal(str(val).strip()).quantize(MONEY_PREC, rounding=ROUND_HALF_UP)
            except (InvalidOperation, ValueError):
                return Decimal("0.00")


def _parse_date_or_today(date_str: Optional[str]):
    match date_str:
        case None | "":
            return timezone.localdate()
        case raw:
            try:
                return datetime.strptime(raw.strip(), "%Y-%m-%d").date()
            except ValueError:
                raise HttpError(400, f"صيغة التاريخ غير صحيحة ({raw})، الصيغة المطلوبة YYYY-MM-DD.")


def _format_dt(value, fmt: str) -> str:
    match value:
        case None:
            return ""
        case dt if isinstance(dt, datetime) and timezone.is_aware(dt):
            return timezone.localtime(dt).strftime(fmt)
        case dt:
            return dt.strftime(fmt)


def _resolve_zakat_rate(year_type: str) -> tuple[str, Decimal]:
    """تحديد نوع الحول ونسبة الزكاة الشرعية عبر Switch-Case"""
    match (year_type or "HIJRI").strip().upper():
        case "HIJRI":
            return "HIJRI", Decimal("2.500")
        case "GREGORIAN":
            return "GREGORIAN", Decimal("2.577")
        case invalid:
            raise HttpError(400, f"نوع الحول غير مدعوم ({invalid}). القيم المسموحة: HIJRI أو GREGORIAN.")


def _get_currency() -> str:
    try:
        from core.models import RestaurantSettings
        return RestaurantSettings.load().currency or "د.ل"
    except Exception:
        return "د.ل"


# --- Schemas ---

class LiveSummaryOut(Schema):
    cash_in_hand: float
    cash_in_bank: float
    inventory_value: float
    accounts_receivable: float
    accounts_payable: float
    accrued_expenses: float
    suggested_gold_gram_price: float
    nisab_threshold: float
    total_assets: float
    total_liabilities: float
    net_zakat_base: float
    hijri_zakat_due: float
    gregorian_zakat_due: float
    currency: str


class ZakatCalculationIn(Schema):
    title: str
    date_calculated: Optional[str] = None
    year_type: str = "HIJRI"
    gold_gram_price: float
    cash_in_hand: float
    cash_in_bank: float = 0.0
    inventory_value: float
    accounts_receivable: float = 0.0
    other_zakatable_assets: float = 0.0
    accounts_payable: float
    accrued_expenses: float = 0.0
    other_liabilities: float = 0.0
    notes: Optional[str] = None


class ZakatDisbursementIn(Schema):
    zakat_calc_id: int
    amount: float
    recipient_category: str = "الفقراء والمساكين"
    recipient_name: Optional[str] = None
    disbursed_at: Optional[str] = None
    payment_method: str = "نقداً من الخزينة"
    notes: Optional[str] = None
    record_in_treasury: bool = True


class DisbursementOut(Schema):
    id: int
    amount: float
    recipient_category: str
    recipient_name: Optional[str] = None
    disbursed_at: str
    payment_method: str
    notes: Optional[str] = None
    created_at: str


class ZakatCalculationOut(Schema):
    id: int
    title: str
    date_calculated: str
    year_type: str
    gold_gram_price: float
    nisab_threshold: float
    is_nisab_reached: bool
    cash_in_hand: float
    cash_in_bank: float
    inventory_value: float
    accounts_receivable: float
    other_zakatable_assets: float
    total_assets: float
    accounts_payable: float
    accrued_expenses: float
    other_liabilities: float
    total_liabilities: float
    net_zakat_base: float
    zakat_percentage: float
    zakat_due: float
    zakat_paid: float
    remaining_due: float
    status: str
    notes: Optional[str] = None
    created_at: str
    disbursements: List[DisbursementOut]


# --- Endpoints ---

@zakat_router.get("/live-summary/", response={200: LiveSummaryOut, 401: dict, 403: dict}, auth=JWTAuth())
def get_live_zakat_summary(request):
    """سحب البيانات المالية اللحظية عبر تجميع SQL مباشر بدون حلقات في الذاكرة"""
    _require_manager(request)

    # 1. السيولة في الخزينة باستعلام واحد مجمّع
    treasury_agg = TreasuryTransaction.objects.aggregate(
        total_in=Coalesce(Sum("amount", filter=Q(transaction_type="in")), Decimal("0.00")),
        total_out=Coalesce(Sum("amount", filter=Q(transaction_type="out")), Decimal("0.00")),
    )
    cash_in_hand = _q_money(max(Decimal("0.00"), treasury_agg["total_in"] - treasury_agg["total_out"]))

    # 2. تقييم المخزون الحالي مباشرة في قاعدة البيانات بدون حلقة for
    inv_agg = Ingredient.objects.filter(
        current_stock__gt=0,
        cost_per_unit__gt=0,
    ).aggregate(
        total_val=Coalesce(
            Sum(
                ExpressionWrapper(
                    F("current_stock") * F("cost_per_unit"),
                    output_field=DecimalField(max_digits=18, decimal_places=4),
                )
            ),
            Decimal("0.00"),
        )
    )
    inventory_val = _q_money(inv_agg["total_val"])

    # 3. مستحقات الموردين
    supplier_debts = Supplier.objects.aggregate(
        total=Coalesce(Sum("balance", filter=Q(balance__gt=0)), Decimal("0.00"))
    )["total"]
    accounts_payable = _q_money(supplier_debts)

    # 4. ديون العملاء المرجوة السداد
    debt_payments = Payment.objects.filter(payment_method="debt").aggregate(
        total=Coalesce(Sum("amount"), Decimal("0.00"))
    )["total"]
    accounts_receivable = _q_money(max(Decimal("0.00"), debt_payments))

    accrued_expenses = Decimal("0.00")
    gold_price = DEFAULT_GOLD_PRICE
    nisab = _q_money(NISAB_GOLD_GRAMS * gold_price)

    total_assets = _q_money(cash_in_hand + inventory_val + accounts_receivable)
    total_liabilities = _q_money(accounts_payable + accrued_expenses)
    net_base = _q_money(max(Decimal("0.00"), total_assets - total_liabilities))

    hijri_due = _q_money(net_base * Decimal("0.025"))
    gregorian_due = _q_money(net_base * Decimal("0.02577"))

    return {
        "cash_in_hand": float(cash_in_hand),
        "cash_in_bank": 0.0,
        "inventory_value": float(inventory_val),
        "accounts_receivable": float(accounts_receivable),
        "accounts_payable": float(accounts_payable),
        "accrued_expenses": float(accrued_expenses),
        "suggested_gold_gram_price": float(gold_price),
        "nisab_threshold": float(nisab),
        "total_assets": float(total_assets),
        "total_liabilities": float(total_liabilities),
        "net_zakat_base": float(net_base),
        "hijri_zakat_due": float(hijri_due),
        "gregorian_zakat_due": float(gregorian_due),
        "currency": _get_currency(),
    }


@zakat_router.get("/calculations/", response={200: List[ZakatCalculationOut], 401: dict, 403: dict}, auth=JWTAuth())
def list_zakat_calculations(request, limit: int = 50, offset: int = 0):
    """عرض قائمة حسابات الزكاة المسجلة باستعلامين مسطحين دون كائنات ORM ثقيلة"""
    _require_manager(request)

    calcs_rows = list(
        ZakatCalculation.objects
        .order_by("-id")
        .values(
            "id", "title", "date_calculated", "year_type",
            "gold_gram_price", "nisab_threshold", "is_nisab_reached",
            "cash_in_hand", "cash_in_bank", "inventory_value",
            "accounts_receivable", "other_zakatable_assets", "total_assets",
            "accounts_payable", "accrued_expenses", "other_liabilities",
            "total_liabilities", "net_zakat_base", "zakat_percentage",
            "zakat_due", "zakat_paid", "status", "notes", "created_at"
        )[offset : offset + limit]
    )

    match calcs_rows:
        case []:
            return []

    calc_ids = [row["id"] for row in calcs_rows]
    disbs_by_calc = defaultdict(list)

    disbs_rows = (
        ZakatDisbursement.objects
        .filter(zakat_calc_id__in=calc_ids)
        .order_by("-disbursed_at", "-id")
        .values(
            "id", "zakat_calc_id", "amount", "recipient_category",
            "recipient_name", "disbursed_at", "payment_method",
            "notes", "created_at"
        )
    )

    for d in disbs_rows:
        disbs_by_calc[d["zakat_calc_id"]].append({
            "id": d["id"],
            "amount": float(_q_money(d["amount"])),
            "recipient_category": d["recipient_category"] or "",
            "recipient_name": d["recipient_name"] or "",
            "disbursed_at": _format_dt(d["disbursed_at"], "%Y-%m-%d"),
            "payment_method": d["payment_method"] or "",
            "notes": d["notes"] or "",
            "created_at": _format_dt(d["created_at"], "%Y-%m-%d %H:%M"),
        })

    results = []
    for c in calcs_rows:
        due_dec = _q_money(c["zakat_due"])
        paid_dec = _q_money(c["zakat_paid"])
        remaining_dec = _q_money(max(Decimal("0.00"), due_dec - paid_dec))

        results.append({
            "id": c["id"],
            "title": c["title"] or "",
            "date_calculated": _format_dt(c["date_calculated"], "%Y-%m-%d"),
            "year_type": c["year_type"],
            "gold_gram_price": float(_q_money(c["gold_gram_price"])),
            "nisab_threshold": float(_q_money(c["nisab_threshold"])),
            "is_nisab_reached": bool(c["is_nisab_reached"]),
            "cash_in_hand": float(_q_money(c["cash_in_hand"])),
            "cash_in_bank": float(_q_money(c["cash_in_bank"])),
            "inventory_value": float(_q_money(c["inventory_value"])),
            "accounts_receivable": float(_q_money(c["accounts_receivable"])),
            "other_zakatable_assets": float(_q_money(c["other_zakatable_assets"])),
            "total_assets": float(_q_money(c["total_assets"])),
            "accounts_payable": float(_q_money(c["accounts_payable"])),
            "accrued_expenses": float(_q_money(c["accrued_expenses"])),
            "other_liabilities": float(_q_money(c["other_liabilities"])),
            "total_liabilities": float(_q_money(c["total_liabilities"])),
            "net_zakat_base": float(_q_money(c["net_zakat_base"])),
            "zakat_percentage": float(Decimal(str(c["zakat_percentage"] or 0)).quantize(PCT_PREC)),
            "zakat_due": float(due_dec),
            "zakat_paid": float(paid_dec),
            "remaining_due": float(remaining_dec),
            "status": c["status"],
            "notes": c["notes"] or "",
            "created_at": _format_dt(c["created_at"], "%Y-%m-%d %H:%M"),
            "disbursements": disbs_by_calc[c["id"]],
        })

    return results


@zakat_router.post("/calculations/", response={200: ZakatCalculationOut, 400: dict, 401: dict, 403: dict}, auth=JWTAuth())
def create_zakat_calculation(request, payload: ZakatCalculationIn):
    """حفظ وتثبيت حسبة زكاة جديدة بدقة Decimal كاملة"""
    _require_manager(request)

    clean_title = (payload.title or "").strip()
    match bool(clean_title):
        case False:
            return 400, {"message": "يرجى إدخال عنوان لحسبة الزكاة."}

    year_type, pct = _resolve_zakat_rate(payload.year_type)
    calc_date = _parse_date_or_today(payload.date_calculated)

    gold_price = _q_money(payload.gold_gram_price)
    cash_hand = _q_money(payload.cash_in_hand)
    cash_bank = _q_money(payload.cash_in_bank)
    inv_val = _q_money(payload.inventory_value)
    receivables = _q_money(payload.accounts_receivable)
    other_assets = _q_money(payload.other_zakatable_assets)
    payables = _q_money(payload.accounts_payable)
    accrued = _q_money(payload.accrued_expenses)
    other_liab = _q_money(payload.other_liabilities)

    monetary_fields = (
        gold_price, cash_hand, cash_bank, inv_val,
        receivables, other_assets, payables, accrued, other_liab
    )
    match any(val < Decimal("0.00") for val in monetary_fields):
        case True:
            return 400, {"message": "القيم المالية وسعر الذهب لا يمكن أن تكون قيماً سالبة."}

    total_assets = _q_money(cash_hand + cash_bank + inv_val + receivables + other_assets)
    total_liabilities = _q_money(payables + accrued + other_liab)
    net_base = _q_money(max(Decimal("0.00"), total_assets - total_liabilities))
    nisab = _q_money(NISAB_GOLD_GRAMS * gold_price)
    is_nisab = net_base >= nisab if nisab > Decimal("0.00") else True
    due = _q_money(net_base * (pct / Decimal("100"))) if is_nisab else Decimal("0.00")

    with transaction.atomic():
        calc = ZakatCalculation.objects.create(
            title=clean_title,
            date_calculated=calc_date,
            year_type=year_type,
            gold_gram_price=gold_price,
            nisab_threshold=nisab,
            is_nisab_reached=is_nisab,
            cash_in_hand=cash_hand,
            cash_in_bank=cash_bank,
            inventory_value=inv_val,
            accounts_receivable=receivables,
            other_zakatable_assets=other_assets,
            total_assets=total_assets,
            accounts_payable=payables,
            accrued_expenses=accrued,
            other_liabilities=other_liab,
            total_liabilities=total_liabilities,
            net_zakat_base=net_base,
            zakat_percentage=pct,
            zakat_due=due,
            zakat_paid=Decimal("0.00"),
            status="PAID" if due == Decimal("0.00") else "PENDING",
            notes=(payload.notes or "").strip(),
        )

    return {
        "id": calc.id,
        "title": calc.title,
        "date_calculated": _format_dt(calc.date_calculated, "%Y-%m-%d"),
        "year_type": calc.year_type,
        "gold_gram_price": float(calc.gold_gram_price),
        "nisab_threshold": float(calc.nisab_threshold),
        "is_nisab_reached": calc.is_nisab_reached,
        "cash_in_hand": float(calc.cash_in_hand),
        "cash_in_bank": float(calc.cash_in_bank),
        "inventory_value": float(calc.inventory_value),
        "accounts_receivable": float(calc.accounts_receivable),
        "other_zakatable_assets": float(calc.other_zakatable_assets),
        "total_assets": float(calc.total_assets),
        "accounts_payable": float(calc.accounts_payable),
        "accrued_expenses": float(calc.accrued_expenses),
        "other_liabilities": float(calc.other_liabilities),
        "total_liabilities": float(calc.total_liabilities),
        "net_zakat_base": float(calc.net_zakat_base),
        "zakat_percentage": float(calc.zakat_percentage),
        "zakat_due": float(calc.zakat_due),
        "zakat_paid": 0.0,
        "remaining_due": float(calc.zakat_due),
        "status": calc.status,
        "notes": calc.notes or "",
        "created_at": _format_dt(calc.created_at, "%Y-%m-%d %H:%M"),
        "disbursements": [],
    }


@zakat_router.post("/disbursements/", response={200: dict, 400: dict, 401: dict, 403: dict, 404: dict}, auth=JWTAuth())
def record_zakat_disbursement(request, payload: ZakatDisbursementIn):
    """تسجيل دفعة إخراج زكاة مع قفل السجل وتوثيق حركة الخزينة بذرية كاملة"""
    _require_manager(request)

    amount_dec = _q_money(payload.amount)
    match amount_dec > Decimal("0.00"):
        case False:
            return 400, {"message": "مبلغ دفعة الزكاة يجب أن يكون أكبر من صفر."}

    disb_date = _parse_date_or_today(payload.disbursed_at)

    with transaction.atomic():
        calc = ZakatCalculation.objects.select_for_update().filter(id=payload.zakat_calc_id).first()
        match calc:
            case None:
                return 404, {"message": "حسبة الزكاة المحددة غير موجودة."}

        remaining_dec = _q_money(max(Decimal("0.00"), calc.zakat_due - calc.zakat_paid))
        match amount_dec <= remaining_dec:
            case False:
                return 400, {
                    "message": f"المبلغ المدخل ({amount_dec}) يتجاوز الزكاة المتبقية المستحقة ({remaining_dec})."
                }

        disbursement = ZakatDisbursement.objects.create(
            zakat_calc=calc,
            amount=amount_dec,
            recipient_category=(payload.recipient_category or "الفقراء والمساكين").strip(),
            recipient_name=(payload.recipient_name or "").strip(),
            disbursed_at=disb_date,
            payment_method=(payload.payment_method or "نقداً من الخزينة").strip(),
            notes=(payload.notes or "").strip(),
        )

        # ضمان تحديث إجمالي المدفوع وحالة الحسبة
        total_paid = _q_money(
            calc.disbursements.aggregate(total=Coalesce(Sum("amount"), Decimal("0.00")))["total"]
        )
        calc.zakat_paid = total_paid
        calc.save()

        # قيد الصرف في الخزينة بدون ابتلاع أخطاء قاعدة البيانات
        match payload.record_in_treasury:
            case True:
                TreasuryTransaction.objects.create(
                    amount=amount_dec,
                    transaction_type="out",
                    reference_type="general_expense",
                    reference_id=disbursement.id,
                    description=f"إخراج زكاة مال ({disbursement.recipient_category}) - حسبة {calc.title}",
                )

        new_remaining = _q_money(max(Decimal("0.00"), calc.zakat_due - calc.zakat_paid))
        return {
            "status": "success",
            "disbursement_id": disbursement.id,
            "total_paid": float(calc.zakat_paid),
            "remaining": float(new_remaining),
            "calc_status": calc.status,
        }


@zakat_router.delete("/calculations/{calc_id}/", response={200: dict, 400: dict, 401: dict, 403: dict, 404: dict}, auth=JWTAuth())
def delete_zakat_calculation(request, calc_id: int):
    """حذف حسبة زكاة مع حماية السجلات التي تحتوي على دفعات مصروفة"""
    _require_manager(request)

    with transaction.atomic():
        calc = ZakatCalculation.objects.select_for_update().filter(id=calc_id).first()
        match calc:
            case None:
                return 404, {"message": "حسبة الزكاة غير موجودة."}

        match calc.disbursements.exists():
            case True:
                return 400, {
                    "message": "لا يمكن حذف حسبة زكاة مرتبطة بدفعات إخراج مسجلة للحفاظ على مطابقة قيود الخزينة."
                }

        calc.delete()
        return {"status": "success"}
