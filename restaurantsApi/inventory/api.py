# inventory/api.py

from ninja import Router, Schema, Form, File
from ninja.files import UploadedFile
from ninja.errors import HttpError
from collections import defaultdict
from decimal import Decimal, ROUND_HALF_UP
from typing import List, Optional, Any
from datetime import datetime
from django.shortcuts import get_object_or_404
from django.db import IntegrityError, transaction
from django.core.files.storage import default_storage
from django.utils import timezone

from .models import (
    Ingredient,
    RecipeIngredient,
    Supplier,
    PurchaseInvoice,
    PurchaseInvoiceItem,
    PurchaseReturn,
    PurchaseReturnItem,
    Stocktake,
    StocktakeItem
)
from menu.models import MenuItem
from menu.api import MenuItemOut # استيراد مخطط MenuItemOut

# إنشاء موجه (Router) خاص بتطبيق inventory
inventory_router = Router(tags=["المخزون والوصفات"])

# 1. تعريف المخططات (Schemas) لـ Ingredient

class IngredientIn(Schema):
    name: str
    current_stock: float
    unit: str
    cost_per_unit: float = 0.00
    reorder_level: float = 0.00
    barcode: Optional[str] = None

class IngredientOut(Schema):
    id: int
    name: str
    barcode: Optional[str] = None
    current_stock: float
    unit: str
    cost_per_unit: float
    reorder_level: float
    image: Optional[str] = None
    last_updated: datetime


# نقاط نهاية CRUD لـ Ingredient (المكونات)

@inventory_router.get("/ingredients/", response=List[IngredientOut])
def list_ingredients(request):
    """
    جلب قائمة بجميع المكونات في المخزون.
    """
    return Ingredient.objects.all()

@inventory_router.post("/ingredients/", response=IngredientOut)
def create_ingredient(
    request,
    ingredient_data: IngredientIn = Form(...),  # type: ignore
    image: Optional[UploadedFile] = File(None),  # type: ignore
):
    """
    إنشاء مكون جديد في المخزون.
    """
    try:
        data = ingredient_data.dict()
        if image:
            data['image'] = image
        ingredient = Ingredient.objects.create(**data)
        return ingredient
    except IntegrityError:
        return 400, {"message": "المكون موجود بالفعل."}

@inventory_router.put("/ingredients/{ingredient_id}/", response=IngredientOut)
def update_ingredient(
    request,
    ingredient_id: int,
    ingredient_data: IngredientIn = Form(...),  # type: ignore
    image: Optional[UploadedFile] = File(None),  # type: ignore
):
    """
    تحديث بيانات مكون في المخزون.
    """
    ingredient = get_object_or_404(Ingredient, id=ingredient_id)
    for attr, value in ingredient_data.dict().items():
        setattr(ingredient, attr, value)
    if image:
        ingredient.image = image  # type: ignore
    ingredient.save()
    return ingredient

@inventory_router.delete("/ingredients/{ingredient_id}/")
def delete_ingredient(request, ingredient_id: int):
    """
    حذف مكون من المخزون.
    """
    ingredient = get_object_or_404(Ingredient, id=ingredient_id)
    ingredient.delete()
    return {"success": True}

@inventory_router.get("/ingredients/by-barcode/{barcode}/", response={200: IngredientOut, 404: dict})
def get_ingredient_by_barcode(request, barcode: str):
    """
    البحث عن مادة في المخزون بالباركود المباشر.
    """
    item = Ingredient.objects.filter(barcode=barcode.strip()).first()
    if not item:
        return 404, {"message": f"لا توجد مادة في المخزون بهذا الباركود: {barcode}"}
    return item

# 2. تعريف المخططات (Schemas) لـ RecipeIngredient (الوصفات)

class RecipeIngredientIn(Schema):
    ingredient_id: int
    quantity_needed: float

class RecipeIngredientOut(Schema):
    id: int
    menu_item: MenuItemOut
    ingredient: IngredientOut
    quantity_needed: float

# نقاط نهاية للتعامل مع RecipeIngredient (إدارة الوصفات)

@inventory_router.get("/recipes/", response=List[RecipeIngredientOut])
def list_all_recipes(request):
    """
    جلب جميع المكونات المرتبطة بوصفات الأصناف.
    """
    return RecipeIngredient.objects.select_related('menu_item', 'ingredient').all()

@inventory_router.get("/recipes/{menu_item_id}/", response=List[RecipeIngredientOut])
def get_recipe_for_item(request, menu_item_id: int):
    """
    جلب وصفة صنف قائمة محدد.
    """
    menu_item = get_object_or_404(MenuItem, id=menu_item_id)
    return RecipeIngredient.objects.filter(menu_item=menu_item)

@inventory_router.post("/recipes/{menu_item_id}/", response={200: RecipeIngredientOut, 400: dict})
def add_ingredient_to_recipe(request, menu_item_id: int, recipe_data: RecipeIngredientIn):
    """
    إضافة مكون إلى وصفة صنف قائمة.
    """
    if not Ingredient.objects.exists():
        return 400, {"message": "لا توجد مكونات في المخزون لإضافتها إلى الوصفة."}

    menu_item = get_object_or_404(MenuItem, id=menu_item_id)
    ingredient = get_object_or_404(Ingredient, id=recipe_data.ingredient_id)

    # التحقق من عدم وجود السجل مسبقاً (Unique_together)
    try:
        recipe_item = RecipeIngredient.objects.create(
            menu_item=menu_item,
            ingredient=ingredient,
            quantity_needed=Decimal(str(recipe_data.quantity_needed))
        )
        return recipe_item
    except IntegrityError:
        return 400, {"message": "هذا المكون موجود بالفعل في وصفة هذا الصنف. استخدم PUT للتحديث."}

@inventory_router.put("/recipe_items/{recipe_ingredient_id}/", response=RecipeIngredientOut)
def update_recipe_ingredient(request, recipe_ingredient_id: int, recipe_data: RecipeIngredientIn):
    """
    تحديث كمية مكون في وصفة موجودة.
    """
    recipe_item = get_object_or_404(RecipeIngredient, id=recipe_ingredient_id)
    
    # يمكن السماح بتغيير المكون نفسه أو الكمية فقط
    recipe_item.quantity_needed = Decimal(str(recipe_data.quantity_needed))
    
    # إذا تم تمرير ingredient_id، نقوم بتحديث المكون المرتبط
    if recipe_data.ingredient_id is not None:
        recipe_item.ingredient = get_object_or_404(Ingredient, id=recipe_data.ingredient_id)
        
    recipe_item.save()
    return recipe_item

@inventory_router.delete("/recipe_items/{recipe_ingredient_id}/")
def delete_recipe_item(request, recipe_ingredient_id: int):
    """
    حذف مكون من وصفة صنف.
    """
    recipe_item = get_object_or_404(RecipeIngredient, id=recipe_ingredient_id)
    recipe_item.delete()
    return {"success": True}


# ==========================================
# الموردين وفواتير الشراء والترحيل للمخزن
# ==========================================

class SupplierIn(Schema):
    name: str
    company_name: Optional[str] = None
    phone: str
    tax_number: Optional[str] = None

class ItemIn(Schema):
    ingredient_id: int
    quantity: float
    unit_price: float

class PurchaseInvoiceIn(Schema):
    supplier_id: int
    invoice_number: str
    items: List[ItemIn]
    paid_amount: float = 0.0

class ReturnItemIn(Schema):
    ingredient_id: int
    quantity: float
    unit_price: float
    reason: Optional[str] = None

class PurchaseReturnIn(Schema):
    supplier_id: int
    invoice_id: Optional[int] = None
    return_number: Optional[str] = None
    refund_method: str = "SUPPLIER_BALANCE"
    reason: Optional[str] = None
    return_date: Optional[str] = None
    items: List[ReturnItemIn]

class AutoPOItemIn(Schema):
    ingredient_id: int
    quantity: float
    unit_price: Optional[float] = None

class AutoPOGenerateIn(Schema):
    supplier_id: Optional[int] = None
    items: Optional[List[AutoPOItemIn]] = None



def handle_create_supplier(payload: SupplierIn):
    supplier = Supplier.objects.create(**payload.dict(exclude_unset=True))
    return {
        "id": supplier.id,
        "name": supplier.name,
        "company_name": supplier.company_name or "",
        "phone": supplier.phone,
        "tax_number": supplier.tax_number or "",
        "balance": float(supplier.balance),
    }

def handle_list_suppliers():
    return list(Supplier.objects.values())

def handle_create_purchase_invoice(payload: PurchaseInvoiceIn):
    with transaction.atomic():
        supplier = get_object_or_404(Supplier, id=payload.supplier_id)
        
        invoice = PurchaseInvoice.objects.create(
            invoice_number=payload.invoice_number,
            supplier=supplier,
            paid_amount=Decimal(str(round(payload.paid_amount, 2))),
            status='RECEIVED'
        )

        total_invoice_sum = 0.0

        for item_data in payload.items:
            ingredient = get_object_or_404(Ingredient, id=item_data.ingredient_id)
            item_total = float(item_data.quantity) * float(item_data.unit_price)
            total_invoice_sum += item_total

            # 1. إنشاء عنصر الفاتورة
            PurchaseInvoiceItem.objects.create(
                invoice=invoice,
                ingredient=ingredient,
                quantity=item_data.quantity,
                unit_price=Decimal(str(round(item_data.unit_price, 2))),
                total_price=Decimal(str(round(item_total, 2)))
            )

            # 2. ربط المخزن: تحديث متوسط التكلفة وإضافة الكمية للمخزون آلياً دون تدخل بشري
            old_stock = float(ingredient.current_stock)
            old_cost = float(ingredient.cost_per_unit)
            
            # المعادلة الحسابية المرجحة:
            if old_stock > 0 and old_cost > 0:
                current_total_value = old_stock * old_cost
                new_stock = old_stock + float(item_data.quantity)
                new_cost_per_unit = (current_total_value + item_total) / new_stock if new_stock > 0 else float(item_data.unit_price)
            else:
                # إذا كان الرصيد السابق صفراً أو سالباً، تصبح تكلفة الوحدة هي سعر الشراء الجديد مباشرة
                new_stock = old_stock + float(item_data.quantity)
                new_cost_per_unit = float(item_data.unit_price)

            ingredient.current_stock = round(new_stock, 3)
            ingredient.cost_per_unit = Decimal(str(round(new_cost_per_unit, 2)))
            ingredient.save()

        # 3. تحديث مبالغ الفاتورة ومستحقات المورد
        invoice.total_amount = Decimal(str(round(total_invoice_sum, 2)))
        invoice.save()

        unpaid_amount = total_invoice_sum - float(payload.paid_amount)
        if unpaid_amount > 0:
            supplier.balance = Decimal(str(round(float(supplier.balance) + unpaid_amount, 2)))
            supplier.save()

    return {"status": "success", "invoice_id": invoice.id, "total": total_invoice_sum}


QTY_PREC = Decimal("0.001")
MONEY_PREC = Decimal("0.01")


def _quantize_qty(val) -> Decimal:
    return Decimal(str(val or 0)).quantize(QTY_PREC, rounding=ROUND_HALF_UP)


def _quantize_money(val: Decimal) -> Decimal:
    return val.quantize(MONEY_PREC, rounding=ROUND_HALF_UP)


def _format_dt(value, fmt: str) -> str:
    """تنسيق التاريخ وتحويله للتوقيت المحلي بأمان"""
    match value:
        case None:
            return ""
        case dt if isinstance(dt, datetime) and timezone.is_aware(dt):
            return timezone.localtime(dt).strftime(fmt)
        case dt:
            return dt.strftime(fmt)


def _resolve_status(status: str, total: float, paid: float, status_map: dict) -> tuple[str, float]:
    """معالجة تعدد حالات الفاتورة وحساب المتبقي عبر Switch-Case"""
    match status:
        case "PAID":
            return status_map.get(status, "مدفوعة بالكامل"), 0.0
        case "PARTIAL":
            return status_map.get(status, "مدفوعة جزئياً"), round(total - paid, 2)
        case "PENDING" | "UNPAID":
            return status_map.get(status, "غير مدفوعة"), round(total - paid, 2)
        case "CANCELLED":
            return status_map.get(status, "ملغاة"), 0.0
        case _:
            return status_map.get(status, status or ""), round(total - paid, 2)


def handle_list_purchase_invoices(limit: int = 100, offset: int = 0):
    status_map = dict(getattr(PurchaseInvoice, "STATUS_CHOICES", []))
    unit_map = dict(getattr(Ingredient, "UNIT_CHOICES", []))

    invoices_rows = list(
        PurchaseInvoice.objects
        .order_by("-id")
        .values(
            "id", "invoice_number", "supplier_id",
            "supplier__name", "supplier__company_name", "supplier__phone", "supplier__tax_number",
            "total_amount", "paid_amount", "status", "invoice_date", "created_at"
        )[offset : offset + limit]
    )

    # الخروج المبكر في حال عدم وجود فواتير
    match invoices_rows:
        case []:
            return []

    invoice_ids = [row["id"] for row in invoices_rows]
    items_by_invoice = defaultdict(list)

    items_rows = PurchaseInvoiceItem.objects.filter(invoice_id__in=invoice_ids).values(
        "id", "invoice_id", "ingredient_id",
        "ingredient__name", "ingredient__unit",
        "quantity", "unit_price", "total_price"
    )

    for item in items_rows:
        unit_code = item["ingredient__unit"] or ""
        items_by_invoice[item["invoice_id"]].append({
            "id": item["id"],
            "ingredient_id": item["ingredient_id"],
            "ingredient_name": item["ingredient__name"] or "مادة محذوفة",
            "unit": unit_code,
            "unit_display": unit_map.get(unit_code, unit_code),
            "quantity": float(item["quantity"] or 0),
            "unit_price": float(item["unit_price"] or 0),
            "total_price": float(item["total_price"] or 0),
        })

    result = []
    for inv in invoices_rows:
        inv_id = inv["id"]
        inv_items = items_by_invoice[inv_id]
        total_amount = float(inv["total_amount"] or 0)
        paid_amount = float(inv["paid_amount"] or 0)
        status_display, remaining_amount = _resolve_status(
            inv["status"], total_amount, paid_amount, status_map
        )

        result.append({
            "id": inv_id,
            "invoice_number": inv["invoice_number"] or "",
            "supplier_id": inv["supplier_id"],
            "supplier_name": inv["supplier__name"] or "مورد غير محدد",
            "supplier_company": inv["supplier__company_name"] or "",
            "supplier_phone": inv["supplier__phone"] or "",
            "supplier_tax_number": inv["supplier__tax_number"] or "",
            "total_amount": total_amount,
            "paid_amount": paid_amount,
            "remaining_amount": remaining_amount,
            "status": inv["status"],
            "status_display": status_display,
            "invoice_date": _format_dt(inv["invoice_date"], "%Y-%m-%d"),
            "created_at": _format_dt(inv["created_at"], "%Y-%m-%d %H:%M"),
            "items_count": len(inv_items),
            "items": inv_items,
        })

    return result


def _normalize_refund_method(method: str | None) -> str:
    match (method or "").upper():
        case "CASH" | "CASH_TREASURY":
            return "CASH"
        case _:
            return "DEBT_REDUCTION"


def _parse_return_date(date_str: str | None):
    match date_str:
        case None | "":
            return timezone.now().date()
        case raw:
            try:
                return datetime.strptime(raw.strip(), "%Y-%m-%d").date()
            except ValueError:
                raise HttpError(400, "صيغة تاريخ المرتجع غير صحيحة، الصيغة المطلوبة YYYY-MM-DD.")


def _settle_return_amount(supplier, return_obj, total_amount: Decimal, method: str) -> None:
    """تسوية أثر المرتجع مالياً عبر Switch-Case دون ابتلاع أخطاء قاعدة البيانات"""
    match method:
        case "DEBT_REDUCTION":
            current_balance = Decimal(str(supplier.balance or 0))
            supplier.balance = _quantize_money(current_balance - total_amount)
            supplier.save(update_fields=["balance"])

        case "CASH":
            try:
                from payments.models import TreasuryTransaction
            except ImportError:
                return

            TreasuryTransaction.objects.create(
                amount=total_amount,
                transaction_type="in",
                reference_type="refund",
                reference_id=return_obj.id,
                description=f"استرداد نقدي لمرتجع مشتريات #{return_obj.return_number} من المورد {supplier.name}",
            )


def handle_create_purchase_return(payload: PurchaseReturnIn):
    # 1. التحقق المسبق من المدخلات قبل فتح معاملة قاعدة البيانات
    match payload.items:
        case []:
            raise HttpError(400, "لا يمكن إنشاء فاتورة مرتجع فارغة بدون أصناف.")

    ingredient_ids = [item.ingredient_id for item in payload.items]
    match len(ingredient_ids) == len(set(ingredient_ids)):
        case False:
            raise HttpError(400, "يوجد تكرار في أحد الأصناف داخل فاتورة المرتجع.")

    ret_date = _parse_return_date(payload.return_date)
    norm_refund_method = _normalize_refund_method(payload.refund_method)

    with transaction.atomic():
        # 2. قفل سجل المورد لمنع تضارب الرصيد
        supplier = Supplier.objects.select_for_update().filter(id=payload.supplier_id).first()
        match supplier:
            case None:
                raise HttpError(404, "المورد المحدد غير موجود.")

        # 3. التحقق من الفاتورة الأصلية وتبعيتها لنفس المورد
        invoice = None
        match payload.invoice_id:
            case None:
                pass
            case inv_id:
                invoice = PurchaseInvoice.objects.filter(id=inv_id, supplier_id=supplier.id).first()
                match invoice:
                    case None:
                        raise HttpError(400, "فاتورة الشراء المحددة غير موجودة أو لا تتبع لهذا المورد.")

        # 4. جلب وقفل جميع المواد الخام باستعلام واحد
        ingredients_map = Ingredient.objects.select_for_update().in_bulk(ingredient_ids)
        missing_ids = set(ingredient_ids) - set(ingredients_map.keys())
        match bool(missing_ids):
            case True:
                raise HttpError(404, f"الأصناف التالية غير موجودة في المخزن: {sorted(missing_ids)}")

        now = timezone.now()
        raw_ret_num = (payload.return_number or "").strip()
        ret_num = raw_ret_num or f"RET-{now.strftime('%Y%m%d%H%M%S')}"

        return_obj = PurchaseReturn.objects.create(
            return_number=ret_num,
            supplier=supplier,
            invoice=invoice,
            refund_method=norm_refund_method,
            reason=payload.reason or "تالف أو غير مطابق للمواصفات",
            return_date=ret_date,
            status="COMPLETED",
        )

        total_return_sum = Decimal("0.00")
        items_to_create = []
        ingredients_to_update = []

        # 5. التحقق من الرصيد وتجهيز القوائم في الذاكرة دون استعلامات داخل الحلقة
        for item_data in payload.items:
            ingredient = ingredients_map[item_data.ingredient_id]
            qty = _quantize_qty(item_data.quantity)
            unit_price = _quantize_money(Decimal(str(item_data.unit_price or 0)))

            match qty > 0:
                case False:
                    raise HttpError(400, f"كمية المرتجع للصنف ({ingredient.name}) يجب أن تكون أكبر من صفر.")

            current_stock = _quantize_qty(ingredient.current_stock)
            match current_stock >= qty:
                case False:
                    raise HttpError(
                        400,
                        f"الرصيد الحالي للصنف ({ingredient.name}) هو {current_stock} ولا يكفي لإرجاع {qty}.",
                    )

            line_total = _quantize_money(qty * unit_price)
            total_return_sum += line_total

            items_to_create.append(
                PurchaseReturnItem(
                    purchase_return=return_obj,
                    ingredient=ingredient,
                    quantity=qty,
                    unit_price=unit_price,
                    total_price=line_total,
                    reason=item_data.reason or "",
                )
            )

            ingredient.current_stock = _quantize_qty(current_stock - qty)
            ingredients_to_update.append(ingredient)

        # 6. الحفظ المجمّع والتسوية المالية
        PurchaseReturnItem.objects.bulk_create(items_to_create)
        Ingredient.objects.bulk_update(ingredients_to_update, ["current_stock"])

        return_obj.total_amount = total_return_sum
        return_obj.save(update_fields=["total_amount"])

        _settle_return_amount(supplier, return_obj, total_return_sum, norm_refund_method)

        return {
            "status": "success",
            "return_id": return_obj.id,
            "return_number": return_obj.return_number,
            "total": float(total_return_sum),
        }


def handle_list_purchase_returns(limit: int = 100, offset: int = 0):
    # 1. تحضير القواميس مرة واحدة خارج الحلقات
    refund_map = dict(getattr(PurchaseReturn, "REFUND_METHOD_CHOICES", []))
    status_map = dict(getattr(PurchaseReturn, "STATUS_CHOICES", []))
    unit_map = dict(getattr(Ingredient, "UNIT_CHOICES", []))

    # 2. استعلام مسطح لفواتير المرتجعات مع التصفح
    returns_rows = list(
        PurchaseReturn.objects
        .order_by("-id")
        .values(
            "id", "return_number", "supplier_id",
            "supplier__name", "supplier__company_name", "supplier__phone",
            "invoice_id", "invoice__invoice_number",
            "total_amount", "refund_method", "reason",
            "status", "return_date", "created_at"
        )[offset : offset + limit]
    )

    match returns_rows:
        case []:
            return []

    return_ids = [row["id"] for row in returns_rows]
    items_by_return = defaultdict(list)

    # 3. استعلام مسطح لبنود المرتجع المرتبطة
    items_rows = (
        PurchaseReturnItem.objects
        .filter(purchase_return_id__in=return_ids)
        .order_by("id")
        .values(
            "id", "purchase_return_id", "ingredient_id",
            "ingredient__name", "ingredient__unit",
            "quantity", "unit_price", "total_price", "reason"
        )
    )

    for item in items_rows:
        unit_code = item["ingredient__unit"] or ""
        items_by_return[item["purchase_return_id"]].append({
            "id": item["id"],
            "ingredient_id": item["ingredient_id"],
            "ingredient_name": item["ingredient__name"] or "مادة محذوفة",
            "unit": unit_code,
            "unit_display": unit_map.get(unit_code, unit_code),
            "quantity": round(float(item["quantity"] or 0), 3),
            "unit_price": round(float(item["unit_price"] or 0), 2),
            "total_price": round(float(item["total_price"] or 0), 2),
            "reason": item["reason"] or "",
        })

    # 4. تجميع النتيجة النهائية بحلقة خطية واحدة
    result = []
    for ret in returns_rows:
        ret_items = items_by_return[ret["id"]]
        result.append({
            "id": ret["id"],
            "return_number": ret["return_number"] or "",
            "supplier_id": ret["supplier_id"],
            "supplier_name": ret["supplier__name"] or "مورد غير محدد",
            "supplier_company": ret["supplier__company_name"] or "",
            "supplier_phone": ret["supplier__phone"] or "",
            "invoice_id": ret["invoice_id"],
            "invoice_number": ret["invoice__invoice_number"] or "",
            "total_amount": round(float(ret["total_amount"] or 0), 2),
            "refund_method": ret["refund_method"],
            "refund_method_display": refund_map.get(ret["refund_method"], ret["refund_method"] or ""),
            "reason": ret["reason"] or "",
            "status": ret["status"],
            "status_display": status_map.get(ret["status"], ret["status"] or ""),
            "return_date": _format_dt(ret["return_date"], "%Y-%m-%d"),
            "created_at": _format_dt(ret["created_at"], "%Y-%m-%d %H:%M"),
            "items_count": len(ret_items),
            "items": ret_items,
        })

    return result


def handle_auto_po_preview():
    from ml_services.auto_purchaser import AutoPurchaseOrderService
    return AutoPurchaseOrderService.get_depleted_items_preview()

def handle_auto_po_generate(payload: Optional[AutoPOGenerateIn] = None):
    from ml_services.auto_purchaser import AutoPurchaseOrderService
    supplier_id = payload.supplier_id if payload else None
    items_override = [it.dict() for it in payload.items] if (payload and payload.items) else None
    return AutoPurchaseOrderService.generate_draft_po(supplier_id=supplier_id, items_override=items_override)

def handle_receive_purchase_invoice(invoice_id: int):
    from ml_services.auto_purchaser import AutoPurchaseOrderService
    return AutoPurchaseOrderService.receive_and_post_invoice(invoice_id)


purchases_router = Router(tags=["الموردين والمشتريات"])

@purchases_router.post("/suppliers/")
def create_supplier(request, payload: SupplierIn):
    return handle_create_supplier(payload)

@purchases_router.get("/suppliers/")
def list_suppliers(request):
    return handle_list_suppliers()

@purchases_router.post("/purchases/create-and-receive/")
def create_purchase_invoice(request, payload: PurchaseInvoiceIn):
    return handle_create_purchase_invoice(payload)

@purchases_router.get("/purchases/")
def list_purchase_invoices(request):
    return handle_list_purchase_invoices()

@purchases_router.get("/purchases/auto-generate/preview/")
def auto_po_preview(request):
    return handle_auto_po_preview()

@purchases_router.post("/purchases/auto-generate/")
def auto_po_generate(request, payload: Optional[AutoPOGenerateIn] = None):
    return handle_auto_po_generate(payload)

@purchases_router.post("/purchases/{invoice_id}/receive/")
def receive_purchase_invoice(request, invoice_id: int):
    return handle_receive_purchase_invoice(invoice_id)

@purchases_router.post("/purchases/returns/")
def create_purchase_return(request, payload: PurchaseReturnIn):
    return handle_create_purchase_return(payload)

@purchases_router.get("/purchases/returns/")
def list_purchase_returns(request):
    return handle_list_purchase_returns()

# دعم استدعاء نفس المسارات تحت /inventory أيضاً
@inventory_router.post("/suppliers/")
def inv_create_supplier(request, payload: SupplierIn):
    return handle_create_supplier(payload)

@inventory_router.get("/suppliers/")
def inv_list_suppliers(request):
    return handle_list_suppliers()

@inventory_router.post("/purchases/create-and-receive/")
def inv_create_purchase_invoice(request, payload: PurchaseInvoiceIn):
    return handle_create_purchase_invoice(payload)

@inventory_router.get("/purchases/")
def inv_list_purchase_invoices(request):
    return handle_list_purchase_invoices()

@inventory_router.get("/purchases/auto-generate/preview/")
def inv_auto_po_preview(request):
    return handle_auto_po_preview()

@inventory_router.post("/purchases/auto-generate/")
def inv_auto_po_generate(request, payload: Optional[AutoPOGenerateIn] = None):
    return handle_auto_po_generate(payload)

@inventory_router.post("/purchases/{invoice_id}/receive/")
def inv_receive_purchase_invoice(request, invoice_id: int):
    return handle_receive_purchase_invoice(invoice_id)

@inventory_router.post("/purchases/returns/")
def inv_create_purchase_return(request, payload: PurchaseReturnIn):
    return handle_create_purchase_return(payload)

@inventory_router.get("/purchases/returns/")
def inv_list_purchase_returns(request):
    return handle_list_purchase_returns()


# ==========================================
# جرد المنتجات والمخزون والتسوية (Stocktaking)
# ==========================================

class StocktakeItemInput(Schema):
    ingredient_id: int
    actual_stock: float
    notes: Optional[str] = None


class CreateStocktakeInput(Schema):
    reference_number: Optional[str] = None
    performed_by: Optional[str] = "المدير"
    notes: Optional[str] = None
    items: List[StocktakeItemInput]
    auto_reconcile: bool = True  # تسوية رصيد المخزون فورياً مع الجرد الفعلي


def _resolve_base_url(request) -> str:
    """استخراج رابط الأساس مرة واحدة خارج الحلقة"""
    match request:
        case None:
            return ""
        case _:
            return request.build_absolute_uri("/").rstrip("/")


def _resolve_image_url(image_path: str | None, base_url: str) -> str | None:
    """بناء رابط الصورة عبر Switch-Case دون شروط متداخلة"""
    match image_path:
        case None | "":
            return None
        case url if url.startswith(("http://", "https://")):
            return url
        case path:
            try:
                storage_url = default_storage.url(path)
            except ValueError:
                return None

            match storage_url.startswith(("http://", "https://")):
                case True:
                    return storage_url
                case False:
                    return f"{base_url}/{storage_url.lstrip('/')}"


def handle_get_items_for_stocktaking(request=None):
    unit_map = dict(getattr(Ingredient, "UNIT_CHOICES", []))
    base_url = _resolve_base_url(request)

    queryset = Ingredient.objects.order_by("name")
    # تصفية الأصناف النشطة فقط إذا كان النموذج يدعم الحذف الناعم (is_active)
    match hasattr(Ingredient, "is_active"):
        case True:
            queryset = queryset.filter(is_active=True)

    ingredients_rows = queryset.values(
        "id", "name", "current_stock", "unit",
        "cost_per_unit", "reorder_level", "image", "last_updated"
    )

    result = []
    for ing in ingredients_rows:
        raw_cost = float(ing["cost_per_unit"] or 0)
        raw_stock = float(ing["current_stock"] or 0)
        unit_code = ing["unit"] or ""

        result.append({
            "id": ing["id"],
            "name": ing["name"] or "",
            "current_stock": round(raw_stock, 3),
            "unit": unit_code,
            "unit_display": unit_map.get(unit_code, unit_code),
            "cost_per_unit": round(raw_cost, 2),
            "total_value": round(raw_stock * raw_cost, 2),
            "reorder_level": round(float(ing["reorder_level"] or 0), 3),
            "image": _resolve_image_url(ing["image"], base_url),
            "last_updated": _format_dt(ing["last_updated"], "%Y-%m-%d %H:%M"),
        })

    return result


def _classify_variance(diff: Decimal) -> tuple[str, int, int, int]:
    """تصنيف حالة الجرد عبر Switch-Case وإرجاع عدادات المطابقة/العجز/الزيادة"""
    match diff:
        case d if abs(d) < Decimal("0.0001"):
            return "MATCHED", 1, 0, 0
        case d if d < 0:
            return "SHORTAGE", 0, 1, 0
        case _:
            return "SURPLUS", 0, 0, 1


def _resolve_stocktake_meta(auto_reconcile: bool, now) -> tuple[str, object, str]:
    """تحديد حالة الجرد ووقت الاعتماد ورسالة الاستجابة"""
    match auto_reconcile:
        case True:
            return "APPLIED", now, "تم اعتماد وتسوية الجرد وتحديث أرصدة المخزون بنجاح!"
        case False:
            return "DRAFT", None, "تم حفظ مسودة الجرد بنجاح!"


def handle_create_stocktake(payload: CreateStocktakeInput):
    # 1. التحقق المسبق من وجود أصناف وعدم تكرارها
    match payload.items:
        case []:
            raise HttpError(400, "لا يمكن إنشاء جرد فارغ بدون أصناف.")

    ingredient_ids = [item.ingredient_id for item in payload.items]
    match len(ingredient_ids) == len(set(ingredient_ids)):
        case False:
            raise HttpError(400, "يوجد تكرار في أحد الأصناف داخل قائمة الجرد.")

    with transaction.atomic():
        now = timezone.now()
        raw_ref = (payload.reference_number or "").strip()
        ref_num = raw_ref or f"STK-{now.strftime('%Y%m%d%H%M%S')}"
        status_val, applied_at_val, success_msg = _resolve_stocktake_meta(payload.auto_reconcile, now)

        # 2. جلب وقفل جميع المواد المطلوبة باستعلام واحد لمنع تضارب المبيعات الحية
        ingredients_map = (
            Ingredient.objects
            .select_for_update()
            .in_bulk(ingredient_ids)
        )

        missing_ids = set(ingredient_ids) - set(ingredients_map.keys())
        match bool(missing_ids):
            case True:
                raise HttpError(404, f"الأصناف التالية غير موجودة في المخزن: {sorted(missing_ids)}")

        stocktake = Stocktake.objects.create(
            reference_number=ref_num,
            performed_by=payload.performed_by or "المدير",
            status=status_val,
            applied_at=applied_at_val,
            notes=payload.notes or "",
        )

        total_sys_val = Decimal("0.00")
        total_act_val = Decimal("0.00")
        total_var_val = Decimal("0.00")
        items_matched = 0
        items_shortage = 0
        items_surplus = 0

        stocktake_items_to_create = []
        ingredients_to_update = []

        # 3. المعالجة الحسابية في الذاكرة بدون أي استعلام SQL داخل الحلقة
        for item_data in payload.items:
            ingredient = ingredients_map[item_data.ingredient_id]

            sys_qty = _quantize_qty(ingredient.current_stock)
            act_qty = _quantize_qty(item_data.actual_stock)
            diff = _quantize_qty(act_qty - sys_qty)
            unit_cost = Decimal(str(ingredient.cost_per_unit or 0))

            sys_line_val = _quantize_money(sys_qty * unit_cost)
            act_line_val = _quantize_money(act_qty * unit_cost)
            var_val = _quantize_money(diff * unit_cost)

            item_status, m_inc, sh_inc, su_inc = _classify_variance(diff)
            items_matched += m_inc
            items_shortage += sh_inc
            items_surplus += su_inc

            total_sys_val += sys_line_val
            total_act_val += act_line_val
            total_var_val += var_val

            stocktake_items_to_create.append(
                StocktakeItem(
                    stocktake=stocktake,
                    ingredient=ingredient,
                    system_stock=sys_qty,
                    actual_stock=act_qty,
                    difference=diff,
                    unit_cost=unit_cost,
                    variance_value=var_val,
                    status=item_status,
                    notes=item_data.notes or "",
                )
            )

            match payload.auto_reconcile:
                case True:
                    ingredient.current_stock = act_qty
                    ingredients_to_update.append(ingredient)

        # 4. الحفظ المجمّع (استعلام واحد للإدراج واستعلام واحد للتحديث)
        StocktakeItem.objects.bulk_create(stocktake_items_to_create)

        match bool(ingredients_to_update):
            case True:
                Ingredient.objects.bulk_update(ingredients_to_update, ["current_stock"])

        stocktake.total_system_value = total_sys_val
        stocktake.total_actual_value = total_act_val
        stocktake.net_variance_value = total_var_val
        stocktake.total_items_counted = len(stocktake_items_to_create)
        stocktake.items_matched = items_matched
        stocktake.items_with_shortage = items_shortage
        stocktake.items_with_surplus = items_surplus
        stocktake.save()

        return {
            "status": "success",
            "stocktake_id": stocktake.id,
            "reference_number": stocktake.reference_number,
            "total_items_counted": stocktake.total_items_counted,
            "items_matched": stocktake.items_matched,
            "items_with_shortage": stocktake.items_with_shortage,
            "items_with_surplus": stocktake.items_with_surplus,
            "net_variance_value": float(stocktake.net_variance_value),
            "total_system_value": float(stocktake.total_system_value),
            "total_actual_value": float(stocktake.total_actual_value),
            "reconciled": payload.auto_reconcile,
            "message": success_msg,
        }


def _resolve_item_status(status: str, status_map: dict) -> str:
    """تحديد اسم حالة بند الجرد عبر Switch-Case"""
    match status:
        case "MATCHED":
            return status_map.get(status, "مطابق")
        case "SHORTAGE":
            return status_map.get(status, "عجز")
        case "SURPLUS":
            return status_map.get(status, "زيادة")
        case _:
            return status_map.get(status, status or "")


def _resolve_stocktake_status(status: str, status_map: dict) -> str:
    """تحديد اسم حالة محضر الجرد عبر Switch-Case"""
    match status:
        case "APPLIED":
            return status_map.get(status, "معتمد ومُسوّى")
        case "DRAFT":
            return status_map.get(status, "مسودة")
        case "CANCELLED":
            return status_map.get(status, "ملغى")
        case _:
            return status_map.get(status, status or "")


def handle_list_stocktakes(limit: int = 50, offset: int = 0):
    # 1. استخراج القواميس الثابتة مرة واحدة خارج الحلقات
    stocktake_status_map = dict(getattr(Stocktake, "STATUS_CHOICES", []))
    item_status_map = dict(getattr(StocktakeItem, "STATUS_CHOICES", []))
    unit_map = dict(getattr(Ingredient, "UNIT_CHOICES", []))

    # 2. جلب محاضر الجرد كقواميس خفيفة مع التصفح (Pagination)
    stocktakes_rows = list(
        Stocktake.objects
        .order_by("-id")
        .values(
            "id", "reference_number", "performed_by", "status",
            "created_at", "applied_at", "notes",
            "total_system_value", "total_actual_value", "net_variance_value",
            "total_items_counted", "items_with_shortage",
            "items_with_surplus", "items_matched"
        )[offset : offset + limit]
    )

    # خروج مبكر عبر Switch-Case في حال عدم وجود سجلات
    match stocktakes_rows:
        case []:
            return []

    stocktake_ids = [row["id"] for row in stocktakes_rows]
    items_by_stocktake = defaultdict(list)

    # 3. جلب جميع البنود باستعلام واحد مرتب دون بناء كائنات ORM
    items_rows = (
        StocktakeItem.objects
        .filter(stocktake_id__in=stocktake_ids)
        .order_by("id")
        .values(
            "id", "stocktake_id", "ingredient_id",
            "ingredient__name", "ingredient__unit",
            "system_stock", "actual_stock", "difference",
            "unit_cost", "variance_value", "status", "notes"
        )
    )

    for it in items_rows:
        unit_code = it["ingredient__unit"] or ""
        items_by_stocktake[it["stocktake_id"]].append({
            "id": it["id"],
            "ingredient_id": it["ingredient_id"],
            "ingredient_name": it["ingredient__name"] or "مادة محذوفة",
            "unit": unit_code,
            "unit_display": unit_map.get(unit_code, unit_code),
            "system_stock": round(float(it["system_stock"] or 0), 3),
            "actual_stock": round(float(it["actual_stock"] or 0), 3),
            "difference": round(float(it["difference"] or 0), 3),
            "unit_cost": round(float(it["unit_cost"] or 0), 2),
            "variance_value": round(float(it["variance_value"] or 0), 2),
            "status": it["status"],
            "status_display": _resolve_item_status(it["status"], item_status_map),
            "notes": it["notes"] or "",
        })

    # 4. تجميع النتيجة النهائية بحلقة واحدة
    result = []
    for st in stocktakes_rows:
        st_items = items_by_stocktake[st["id"]]
        result.append({
            "id": st["id"],
            "reference_number": st["reference_number"] or "",
            "performed_by": st["performed_by"] or "",
            "status": st["status"],
            "status_display": _resolve_stocktake_status(st["status"], stocktake_status_map),
            "created_at": _format_dt(st["created_at"], "%Y-%m-%d %H:%M"),
            "applied_at": _format_dt(st["applied_at"], "%Y-%m-%d %H:%M"),
            "notes": st["notes"] or "",
            "total_system_value": round(float(st["total_system_value"] or 0), 2),
            "total_actual_value": round(float(st["total_actual_value"] or 0), 2),
            "net_variance_value": round(float(st["net_variance_value"] or 0), 2),
            "total_items_counted": st["total_items_counted"] or len(st_items),
            "items_with_shortage": st["items_with_shortage"] or 0,
            "items_with_surplus": st["items_with_surplus"] or 0,
            "items_matched": st["items_matched"] or 0,
            "items": st_items,
        })

    return result


def handle_get_single_stocktake(stocktake_id: int):
    st = get_object_or_404(Stocktake, id=stocktake_id)
    items = []
    for it in st.items.select_related('ingredient').all():
        items.append({
            "id": it.id,
            "ingredient_id": it.ingredient_id,
            "ingredient_name": it.ingredient.name,
            "unit": it.ingredient.unit,
            "unit_display": it.ingredient.get_unit_display() if hasattr(it.ingredient, 'get_unit_display') else it.ingredient.unit,
            "system_stock": round(float(it.system_stock or 0), 3),
            "actual_stock": round(float(it.actual_stock or 0), 3),
            "difference": round(float(it.difference or 0), 3),
            "unit_cost": round(float(it.unit_cost or 0), 2),
            "variance_value": round(float(it.variance_value or 0), 2),
            "status": it.status,
            "status_display": dict(StocktakeItem.STATUS_CHOICES).get(it.status, it.status),
            "notes": it.notes or "",
        })
    return {
        "id": st.id,
        "reference_number": st.reference_number,
        "performed_by": st.performed_by,
        "status": st.status,
        "status_display": dict(Stocktake.STATUS_CHOICES).get(st.status, st.status),
        "created_at": _format_dt(st.created_at, "%Y-%m-%d %H:%M"),
        "applied_at": _format_dt(st.applied_at, "%Y-%m-%d %H:%M") if st.applied_at else "",
        "notes": st.notes or "",
        "total_system_value": round(float(st.total_system_value or 0), 2),
        "total_actual_value": round(float(st.total_actual_value or 0), 2),
        "net_variance_value": round(float(st.net_variance_value or 0), 2),
        "total_items_counted": st.total_items_counted,
        "items_with_shortage": st.items_with_shortage,
        "items_with_surplus": st.items_with_surplus,
        "items_matched": st.items_matched,
        "items": items,
    }


# نقاط نهاية الجرد والتسوية في موجه المخزون
@inventory_router.get("/stocktaking/items/")
def get_stocktaking_items(request):
    """
    جلب كافة الأصناف والمواد في المخزون لبدء الجرد الفعلي.
    """
    return handle_get_items_for_stocktaking(request)


@inventory_router.post("/stocktaking/reconcile/")
def reconcile_stocktaking(request, payload: CreateStocktakeInput):
    """
    اعتماد جلسة الجرد، وحساب الفروقات والعجز، وتسوية أرصدة المخزون في النظام فورياً.
    """
    return handle_create_stocktake(payload)


@inventory_router.get("/stocktaking/history/")
def get_stocktaking_history(request):
    """
    جلب سجل وأرشيف جلسات الجرد السابقة مع الفروقات والإحصائيات.
    """
    return handle_list_stocktakes()


@inventory_router.get("/stocktaking/history/{stocktake_id}/")
def get_stocktaking_detail(request, stocktake_id: int):
    """
    جلب تفاصيل إذن جرد محدد ببنوده وتفاصيل الفروقات.
    """
    return handle_get_single_stocktake(stocktake_id)


# ==========================================
# محرك التنبؤ بالمخزون (AI Stock Forecasting)
# ==========================================

class StockForecastOut(Schema):
    ingredient_id: int
    name: str
    unit: str
    current_stock: float
    daily_burn_rate: float
    days_left: Optional[float] = None
    risk_level: str
    suggested_reorder_qty: float
    cost_per_unit: float


@inventory_router.get("/ai/stock-forecast/", response=List[StockForecastOut])
def get_inventory_forecast(request):
    """
    تحليل المخزون بالذكاء الاصطناعي وإرجاع توقعات النفاد والكميات المقترحة
    """
    from ml_services.stock_forecaster import StockForecastingService
    return StockForecastingService.analyze_stock_runway(lookback_days=7)
