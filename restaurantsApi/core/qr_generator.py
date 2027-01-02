import base64
from datetime import datetime, timezone as dt_timezone
from decimal import Decimal, InvalidOperation, ROUND_HALF_UP
import io
from typing import Any, Dict, Union
from django.utils import timezone

MONEY_PREC = Decimal("0.01")


def _to_decimal(value: Union[str, float, int, Decimal, None]) -> Decimal:
    """تحويل آمن للأرقام إلى Decimal دون انهيار عند القيم الفارغة"""
    match value:
        case None | "":
            return Decimal("0.00")
        case Decimal() as d:
            return d
        case _:
            try:
                return Decimal(str(value).strip())
            except (InvalidOperation, ValueError):
                return Decimal("0.00")


def _truncate_utf8_bytes(text: str, max_bytes: int = 255) -> bytes:
    """قص النص عند حد 255 بايت دون كسر الحروف العربية متعددة البايت"""
    raw_bytes = text.encode("utf-8")
    match len(raw_bytes) <= max_bytes:
        case True:
            return raw_bytes
        case False:
            return raw_bytes[:max_bytes].decode("utf-8", errors="ignore").encode("utf-8")


def encode_tlv(tag: int, value: Union[str, float, int, Decimal]) -> bytes:
    """
    تحويل الحقل إلى صيغة Tag-Length-Value المتوافقة مع معيار ZATCA:
    - Tag: 1 byte (0..255)
    - Length: 1 byte (0..255)
    - Value: UTF-8 encoded bytes
    """
    match 0 <= tag <= 255:
        case False:
            raise ValueError(f"رقم الوسم TLV غير صالح ({tag})، يجب أن يكون بين 0 و 255.")

    val_bytes = _truncate_utf8_bytes(str(value), max_bytes=255)
    return bytes([tag, len(val_bytes)]) + val_bytes


def _format_zatca_timestamp(invoice_date: Union[datetime, str, None]) -> str:
    """تنسيق التاريخ بصيغة ISO 8601 UTC صحيحة متوافقة مع ZATCA"""
    match invoice_date:
        case None | "":
            return timezone.now().astimezone(dt_timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        case datetime() as dt:
            aware_dt = dt if timezone.is_aware(dt) else timezone.make_aware(dt, timezone.get_current_timezone())
            return aware_dt.astimezone(dt_timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        case raw:
            return str(raw).strip()


def generate_zatca_tlv_base64(
    seller_name: str,
    tax_number: str,
    invoice_date: Union[datetime, str],
    total_amount: Union[float, Decimal, str],
    tax_amount: Union[float, Decimal, str],
) -> str:
    """
    توليد نص التشفير TLV Base64 للفاتورة الإلكترونية:
    Tag 1: اسم المنشأة | Tag 2: الرقم الضريبي | Tag 3: التاريخ (UTC) | Tag 4: الإجمالي | Tag 5: الضريبة
    """
    seller_str = (seller_name or "My Restaurant").strip()
    tax_no_str = (tax_number or "300000000000003").strip()
    date_str = _format_zatca_timestamp(invoice_date)

    tot_dec = _to_decimal(total_amount).quantize(MONEY_PREC, rounding=ROUND_HALF_UP)
    tax_dec = _to_decimal(tax_amount).quantize(MONEY_PREC, rounding=ROUND_HALF_UP)

    tlv_data = b"".join([
        encode_tlv(1, seller_str),
        encode_tlv(2, tax_no_str),
        encode_tlv(3, date_str),
        encode_tlv(4, f"{tot_dec:.2f}"),
        encode_tlv(5, f"{tax_dec:.2f}"),
    ])

    return base64.b64encode(tlv_data).decode("ascii")


def generate_qr_image_data_url(data_text: str, box_size: int = 4, border: int = 1) -> str:
    """توليد صورة QR Code بصيغة Data URL (PNG Base64)"""
    match bool((data_text or "").strip()):
        case False:
            return ""

    try:
        import qrcode

        qr = qrcode.QRCode(
            version=None,
            error_correction=qrcode.constants.ERROR_CORRECT_M,
            box_size=box_size,
            border=border,
        )
        qr.add_data(data_text)
        qr.make(fit=True)

        img = qr.make_image(fill_color="black", back_color="white")
        with io.BytesIO() as buffered:
            img.save(buffered, format="PNG")
            img_str = base64.b64encode(buffered.getvalue()).decode("ascii")
            return f"data:image/png;base64,{img_str}"
    except Exception:
        return ""


def get_order_qr_data(order, settings=None) -> Dict[str, Any]:
    """استخراج بيانات رمز الاستجابة السريعة (QR Code) لطلب محدد بدقة محاسبية"""
    match settings:
        case None:
            try:
                from core.models import RestaurantSettings
                settings = RestaurantSettings.load()
            except Exception:
                settings = None

    seller_name = (getattr(settings, "name", None) or "My Restaurant").strip()
    tax_number = (getattr(settings, "tax_number", None) or "").strip()
    tax_rate = _to_decimal(getattr(settings, "tax_rate", 0))

    raw_total = getattr(order, "total_amount", 0) if order is not None else 0
    total_dec = _to_decimal(raw_total).quantize(MONEY_PREC, rounding=ROUND_HALF_UP)

    # استخراج مبلغ الضريبة بدقة Decimal من الإجمالي الشامل
    match tax_rate > Decimal("0"):
        case True:
            tax_dec = (total_dec * (tax_rate / (Decimal("100") + tax_rate))).quantize(
                MONEY_PREC, rounding=ROUND_HALF_UP
            )
        case False:
            tax_dec = Decimal("0.00")

    date_val = (
        getattr(order, "order_date_time", None)
        or getattr(order, "created_at", None)
        or timezone.now()
    )

    tlv_base64 = generate_zatca_tlv_base64(
        seller_name=seller_name,
        tax_number=tax_number,
        invoice_date=date_val,
        total_amount=total_dec,
        tax_amount=tax_dec,
    )

    return {
        "tlv_base64": tlv_base64,
        "qr_image_url": generate_qr_image_data_url(tlv_base64),
        "seller_name": seller_name,
        "tax_number": tax_number,
        "total_amount": float(total_dec),
        "tax_amount": float(tax_dec),
        "tax_rate": float(tax_rate),
        "invoice_date": date_val.isoformat() if hasattr(date_val, "isoformat") else str(date_val),
    }
