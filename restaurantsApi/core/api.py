from datetime import datetime, timedelta
import hmac
import io
import json
import os
from pathlib import Path
import re
import socket
import ssl
import sys
import tempfile
import threading
from typing import List, Optional
import urllib.error
import urllib.parse
import urllib.request
import webbrowser

from django.conf import settings
from django.contrib.auth import get_user_model
from django.core.exceptions import ObjectDoesNotExist
from django.core.management import call_command
from django.db import connection, connections, transaction
from django.utils import timezone
from ninja import File, Router, Schema, UploadedFile
from ninja.errors import HttpError
from ninja_jwt.authentication import JWTAuth
from PIL import Image, UnidentifiedImageError
import psycopg2
from psycopg2 import errors as pg_errors, sql
from psycopg2.extensions import ISOLATION_LEVEL_AUTOCOMMIT

from .models import RestaurantSettings

core_router = Router(tags=["الإعدادات العامة"])
executive_router = Router(tags=["الموجز التنفيذي الذكي"])
license_router = Router(tags=["إدارة التراخيص والتفعيل"])

ALLOWED_LOGO_FORMATS = {"PNG", "JPEG", "WEBP"}
MAX_LOGO_SIZE_BYTES = 2 * 1024 * 1024  # 2 MB
DB_IDENTIFIER_RE = re.compile(r"^[a-zA-Z_][a-zA-Z0-9_]{0,62}$")
RESERVED_PG_DATABASES = {"postgres", "template0", "template1"}
_PG_SETUP_LOCK = threading.Lock()
_MIGRATE_LOCK = threading.Lock()
_UPDATE_DOWNLOAD_LOCK = threading.Lock()
_UPDATE_DOWNLOAD_STATE: dict = {
    "status": "idle",
    "version": None,
    "download_url": None,
    "file_path": None,
    "file_name": None,
    "downloaded_bytes": 0,
    "total_bytes": 0,
    "percent": 0,
    "message": "",
    "error": None,
}
APP_FALLBACK_VERSION = "1.0.0"
GITHUB_REPO = "TeamSoftWare-Developers-Organization/Restaurants11"

ALLOWED_SUPERDEV_USERNAMES = {
    "zafer",
    "ayoub",
    "zafer12",
    "zafer@restoerp.dev",
    "ayoub@restoerp.dev",
    "zafer@admin.com",
    "zaefrali90@gmail.com",
}


# --- دوال مساعدة آمنة للتحقق والصلاحيات ---

def _get_employee_profile(user):
    """جلب ملف الموظف بأمان دون الوقوع في استثناء ObjectDoesNotExist"""
    try:
        return user.employee_profile
    except (AttributeError, ObjectDoesNotExist):
        return None


def _require_manager(request) -> None:
    """التحقق من أن المستخدم مدير أو مشرف عام"""
    user = getattr(request, "auth", None) or getattr(request, "user", None)
    match bool(user and getattr(user, "is_authenticated", False)):
        case False:
            raise HttpError(401, "غير مصرح: يرجى تسجيل الدخول أولاً.")

    emp = _get_employee_profile(user)
    perms = (emp.permissions or {}) if emp else {}
    is_mgr = bool(
        user.is_superuser
        or (emp and (emp.role == "manager" or perms.get("is_superdev") is True))
    )
    match is_mgr:
        case False:
            raise HttpError(403, "غير مصرح: هذه العملية متاحة لإدارة المطعم فقط.")


def is_superdev_user(user) -> bool:
    """التحقق الصارم من صلاحية المطور الفائق"""
    match bool(user and getattr(user, "is_authenticated", False)):
        case False:
            return False

    uname = (user.username or "").strip().lower()
    emp = _get_employee_profile(user)
    has_flag = bool(emp and (emp.permissions or {}).get("is_superdev") is True)
    return uname in ALLOWED_SUPERDEV_USERNAMES or has_flag


def _require_local_dev_mode() -> None:
    """حصر مسارات التجربة وإعداد قاعدة البيانات التلقائي على بيئة التطوير المحلية فقط (RESTO_MODE=local_dev)."""
    resto_mode = (os.environ.get("RESTO_MODE") or "").strip().lower()
    if resto_mode != "local_dev":
        raise HttpError(403, "تم تعطيل هذا المسار خارج بيئة التطوير المحلية (RESTO_MODE=local_dev).")


def _require_superdev_device(request) -> None:
    """حارس موحد للتحقق من حساب المطور وجهازه المعتمد"""
    if getattr(sys, "frozen", False):
        raise HttpError(403, "تم إلغاء بوابة المطور الفائق (SuperDev) في نسخة سطح المكتب.")

    from core.license_service import is_authorized_superdev_device

    user = getattr(request, "auth", None)
    match (is_superdev_user(user), is_authorized_superdev_device(request)):
        case (False, _):
            raise HttpError(403, "الوصول مرفوض: هذه الميزة مخصصة حصرياً للمطورين الفائقين (SuperDev) فقط.")
        case (_, False):
            raise HttpError(403, "الجهاز غير مصرح: صلاحيات SuperDev مقتصرة على الأجهزة المعتمدة فقط.")


def _parse_time_str(time_str: Optional[str], default_val: str):
    """تحويل النص HH:MM إلى كائن datetime.time"""
    raw = (time_str or default_val).strip()
    try:
        return datetime.strptime(raw, "%H:%M").time()
    except ValueError:
        raise HttpError(400, f"صيغة الوقت غير صحيحة ({raw})، الصيغة المطلوبة HH:MM.")


def _validate_logo_image(file: UploadedFile) -> None:
    """التحقق من حجم الصورة وبنيتها الفعلية عبر Pillow لمنع الملفات المزيفة"""
    file_size = getattr(file, "size", None) or 0
    match (file_size > 0, file_size <= MAX_LOGO_SIZE_BYTES):
        case (False, _):
            raise HttpError(400, "الملف المرفوع فارغ.")
        case (_, False):
            raise HttpError(400, "حجم الشعار يتجاوز الحد الأقصى المسموح (2 ميجابايت).")

    try:
        with Image.open(file) as img:
            img_format = (img.format or "").upper()
            img.verify()
    except (UnidentifiedImageError, OSError, SyntaxError):
        raise HttpError(400, "الملف المرفوع ليس صورة صالحة أو أنه تالف.")
    finally:
        file.seek(0)

    match img_format in ALLOWED_LOGO_FORMATS:
        case False:
            raise HttpError(400, "صيغة الصورة غير مدعومة. الصيغ المسموحة: PNG, JPG, WEBP.")


def _write_env_atomic(env_path, updates: dict[str, str]) -> None:
    """تحديث ملف .env بطريقة ذرية آمنة دون علامات اقتباس تكسر المحللات"""
    for k, v in updates.items():
        if "\n" in v or "\r" in v:
            raise ValueError(f"قيمة غير صالحة للمتغير {k}: تحتوي على أسطر جديدة.")

    existing_lines = env_path.read_text(encoding="utf-8").splitlines(keepends=True) if env_path.exists() else []
    new_lines = []
    seen_keys = set()

    for line in existing_lines:
        stripped = line.strip()
        if "=" in stripped and not stripped.startswith("#"):
            key_part = stripped.split("=", 1)[0].strip()
            if key_part in updates:
                new_lines.append(f"{key_part}={updates[key_part]}\n")
                seen_keys.add(key_part)
                continue
        new_lines.append(line)

    for k, v in updates.items():
        if k not in seen_keys:
            new_lines.append(f"{k}={v}\n")

    env_path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", encoding="utf-8", dir=env_path.parent, delete=False) as tmp:
        tmp.writelines(new_lines)
        tmp_path = tmp.name
    os.replace(tmp_path, env_path)


# --- مخططات ومسارات الإعدادات العامة ---

class RestaurantSettingsIn(Schema):
    name: str
    owner_name: Optional[str] = None
    address: Optional[str] = None
    phone: Optional[str] = None
    secondary_phone: Optional[str] = None
    email: Optional[str] = None
    tax_number: Optional[str] = None
    commercial_record: Optional[str] = None
    bio: Optional[str] = None
    website: Optional[str] = None
    currency: str = "د.ل"
    tax_rate: float = 0.0
    invoice_footer_message: Optional[str] = None
    is_delivery_enabled: bool = True
    default_delivery_fee: float = 0.0
    sales_invoice_template: str = "thermal_80mm"
    purchase_invoice_template: str = "classic_clean"
    purchase_return_template: str = "standard_voucher"
    auto_print_on_checkout: bool = False
    show_logo_sales: bool = True
    show_logo_purchases: bool = True
    show_logo_returns: bool = True
    show_qr_code: bool = False
    sales_invoice_terms: Optional[str] = None
    purchase_invoice_terms: Optional[str] = None
    purchase_return_terms: Optional[str] = None
    biometric_device_ip: Optional[str] = "192.168.1.201"
    biometric_device_port: Optional[int] = 4370
    default_work_start_time: Optional[str] = "09:00"
    default_work_end_time: Optional[str] = "17:00"
    default_late_grace_period_minutes: Optional[int] = 15
    default_late_deduction_amount: Optional[float] = 0.0
    default_absence_deduction_amount: Optional[float] = 0.0


class RestaurantSettingsOut(RestaurantSettingsIn):
    logo: Optional[str] = None

    @staticmethod
    def resolve_name(obj):
        return getattr(obj, "name", None) or "مطعمي"

    @staticmethod
    def resolve_currency(obj):
        return getattr(obj, "currency", None) or "د.ل"

    @staticmethod
    def resolve_tax_rate(obj):
        return float(getattr(obj, "tax_rate", 0.0) or 0.0)

    @staticmethod
    def resolve_default_delivery_fee(obj):
        return float(getattr(obj, "default_delivery_fee", 0.0) or 0.0)

    @staticmethod
    def resolve_is_delivery_enabled(obj):
        val = getattr(obj, "is_delivery_enabled", True)
        return True if val is None else bool(val)

    @staticmethod
    def resolve_default_work_start_time(obj):
        val = getattr(obj, "default_work_start_time", None)
        match val:
            case None:
                return "09:00"
            case str():
                return val
            case _:
                return val.strftime("%H:%M")

    @staticmethod
    def resolve_default_work_end_time(obj):
        val = getattr(obj, "default_work_end_time", None)
        match val:
            case None:
                return "17:00"
            case str():
                return val
            case _:
                return val.strftime("%H:%M")

    @staticmethod
    def resolve_default_late_deduction_amount(obj):
        return float(getattr(obj, "default_late_deduction_amount", 0.0) or 0.0)

    @staticmethod
    def resolve_default_absence_deduction_amount(obj):
        return float(getattr(obj, "default_absence_deduction_amount", 0.0) or 0.0)

    @staticmethod
    def resolve_logo(obj):
        match bool(obj.logo and hasattr(obj.logo, "url")):
            case True:
                return obj.logo.url
            case False:
                return None


@core_router.get("/", response=RestaurantSettingsOut)
def get_settings(request):
    return RestaurantSettings.load()


@core_router.put("/", response={200: RestaurantSettingsOut, 400: dict, 403: dict}, auth=JWTAuth())
def update_settings(request, data: RestaurantSettingsIn):
    _require_manager(request)

    port = 4370 if data.biometric_device_port is None else data.biometric_device_port
    match (bool((data.name or "").strip()), 0 <= data.tax_rate <= 100, data.default_delivery_fee >= 0, 1 <= port <= 65535):
        case (False, _, _, _):
            return 400, {"message": "اسم المطعم لا يمكن أن يكون فارغاً."}
        case (_, False, _, _):
            return 400, {"message": "نسبة الضريبة يجب أن تكون بين 0% و 100%."}
        case (_, _, False, _):
            return 400, {"message": "رسوم التوصيل لا يمكن أن تكون قيمة سالبة."}
        case (_, _, _, False):
            return 400, {"message": "رقم منفذ جهاز البصمة غير صالح (1 - 65535)."}

    payload = data.dict(exclude_unset=True)
    if "default_work_start_time" in payload:
        payload["default_work_start_time"] = _parse_time_str(payload["default_work_start_time"], "09:00")
    if "default_work_end_time" in payload:
        payload["default_work_end_time"] = _parse_time_str(payload["default_work_end_time"], "17:00")

    with transaction.atomic():
        obj = RestaurantSettings.load()
        for attr, value in payload.items():
            setattr(obj, attr, value)
        if payload:
            obj.save(update_fields=list(payload.keys()))
    return obj


@core_router.post("/logo/", response={200: RestaurantSettingsOut, 400: dict, 403: dict}, auth=JWTAuth())
def upload_logo(request, file: UploadedFile = File(...)):
    _require_manager(request)
    _validate_logo_image(file)

    with transaction.atomic():
        obj = RestaurantSettings.load()
        old_storage = obj.logo.storage if obj.logo else None
        old_name = obj.logo.name if obj.logo else None

        obj.logo = file
        obj.save(update_fields=["logo"])
        new_name = obj.logo.name

        if old_storage and old_name and old_name != new_name:
            transaction.on_commit(lambda: old_storage.delete(old_name))

    return obj


@core_router.delete("/logo/", response={200: RestaurantSettingsOut, 403: dict}, auth=JWTAuth())
def delete_logo(request):
    _require_manager(request)

    with transaction.atomic():
        obj = RestaurantSettings.load()
        if obj.logo:
            old_storage = obj.logo.storage
            old_name = obj.logo.name
            obj.logo = None
            obj.save(update_fields=["logo"])
            if old_storage and old_name:
                transaction.on_commit(lambda: old_storage.delete(old_name))

    return obj


# --- الموجز التنفيذي الذكي ---

@executive_router.get("/ai/executive-brief/", auth=JWTAuth())
@core_router.get("/ai/executive-brief/", auth=JWTAuth())
def get_executive_brief(request):
    from core.executive_ai import ExecutiveOperationsDigestService
    return ExecutiveOperationsDigestService.generate_digest()


# --- نظام التراخيص وتفعيل مفتاح المنتج ---

class LicenseStatusOut(Schema):
    machine_id: str
    installed_at: str
    trial_days: int
    trial_hours: float = 360.0
    trial_duration_seconds: int = 1296000
    is_activated: bool
    license_type: str
    product_key: Optional[str] = None
    activated_at: Optional[str] = None
    is_trial_active: bool
    remaining_trial_days: int
    remaining_trial_seconds: int = 0
    remaining_trial_minutes: int = 0
    remaining_trial_formatted: str = ""
    is_valid: bool
    is_cloud: bool = False
    lock_reason: Optional[str] = None


class LicenseActivateIn(Schema):
    product_key: str


class LicenseActivateOut(Schema):
    success: bool
    message: str
    license_status: Optional[LicenseStatusOut] = None


@license_router.get("/status/", response=LicenseStatusOut)
def get_license_status(request):
    from core.license_service import LicenseService
    return LicenseService.get_license_status()


@license_router.post("/activate/", response={200: LicenseActivateOut, 400: dict})
def activate_product_key(request, data: LicenseActivateIn):
    clean_key = (data.product_key or "").strip()
    match 4 <= len(clean_key) <= 128:
        case False:
            return 400, {"message": "صيغة مفتاح التفعيل غير صالحة."}

    from core.license_service import LicenseService
    success, message, lic = LicenseService.verify_and_activate(clean_key)
    return {
        "success": success,
        "message": message,
        "license_status": LicenseService.get_license_status() if lic else None,
    }


@license_router.post("/trial/start-15days/", response={200: LicenseStatusOut, 403: dict}, auth=JWTAuth())
def start_fifteen_days_trial(request):
    _require_local_dev_mode()
    _require_superdev_device(request)
    from core.license_service import LicenseService

    lic = LicenseService.get_or_initialize_license()
    lic.is_activated = False
    lic.license_type = "TRIAL"
    lic.trial_hours = 360.0
    lic.trial_days = 15
    lic.installed_at = timezone.now()
    lic.product_key = None
    lic.activated_at = None
    lic.save()
    return LicenseService.get_license_status()


# توافقية مع المسار القديم
@license_router.post("/trial/start-1hour/", response={200: LicenseStatusOut, 403: dict}, auth=JWTAuth())
def start_one_hour_trial(request):
    return start_fifteen_days_trial(request)


@license_router.post("/trial/expire-now/", response={200: LicenseStatusOut, 403: dict}, auth=JWTAuth())
def expire_trial_now(request):
    _require_local_dev_mode()
    _require_superdev_device(request)
    from core.license_service import LicenseService

    lic = LicenseService.get_or_initialize_license()
    lic.is_activated = False
    lic.license_type = "TRIAL"
    lic.trial_hours = 360.0
    lic.trial_days = 15
    lic.installed_at = timezone.now() - timedelta(days=16)
    lic.save()
    return LicenseService.get_license_status()


@license_router.post("/trial/reactivate-lifetime/", response={200: LicenseStatusOut, 403: dict}, auth=JWTAuth())
def reactivate_lifetime(request):
    _require_local_dev_mode()
    _require_superdev_device(request)
    from core.license_service import LicenseService, generate_valid_product_key

    lic = LicenseService.get_or_initialize_license()
    lic.is_activated = True
    lic.license_type = "LIFETIME"
    lic.product_key = generate_valid_product_key(lic.machine_id)
    lic.activated_at = timezone.now()
    lic.save()
    return LicenseService.get_license_status()


@license_router.post("/cloud/activate/", response={200: LicenseStatusOut, 403: dict}, auth=JWTAuth())
def activate_cloud_mode(request):
    _require_superdev_device(request)
    from core.license_service import LicenseService

    LicenseService.activate_cloud_license()
    return LicenseService.get_license_status()


# --- وحدة المطور الفائق (SuperDev) ---

class SuperDevCheckOut(Schema):
    is_superdev: bool
    developer_name: Optional[str] = None


class SuperDevGenerateKeyIn(Schema):
    machine_id: str
    client_name: Optional[str] = None
    notes: Optional[str] = None


class SuperDevGenerateKeyOut(Schema):
    success: bool
    machine_id: str
    product_key: str
    generated_by: str
    message: str


class SuperDevAuthorizeDeviceIn(Schema):
    passcode: str
    developer_name: Optional[str] = None


class SuperDevAuthorizeDeviceOut(Schema):
    success: bool
    device_token: str
    message: str


@license_router.get("/superdev/check/", response={200: SuperDevCheckOut, 403: dict}, auth=JWTAuth())
def check_superdev_access(request):
    _require_superdev_device(request)
    dev_name = request.auth.first_name or request.auth.username
    return {"is_superdev": True, "developer_name": dev_name}


@license_router.post("/superdev/authorize-device/", response={200: SuperDevAuthorizeDeviceOut, 403: dict}, auth=JWTAuth())
def authorize_superdev_device(request, data: SuperDevAuthorizeDeviceIn):
    if getattr(sys, "frozen", False):
        return 403, {"message": "تم إلغاء بوابة المطور الفائق (SuperDev) في نسخة سطح المكتب."}

    match is_superdev_user(request.auth):
        case False:
            return 403, {"message": "الوصول مرفوض: غير مصرح لك بهذا الإجراء."}

    from core.license_service import SUPERDEV_MASTER_PASSCODE, generate_superdev_device_token

    master_code = (SUPERDEV_MASTER_PASSCODE or "").strip()
    provided_code = (data.passcode or "").strip()
    is_valid = bool(master_code) and hmac.compare_digest(
        provided_code.encode("utf-8"),
        master_code.encode("utf-8"),
    )

    match is_valid:
        case False:
            return 403, {"message": "رمز المرور السري الخاص بالمطور غير صحيح."}

    dev_name = (request.auth.username or data.developer_name or "superdev").strip().lower()
    token = generate_superdev_device_token(dev_name)
    return {
        "success": True,
        "device_token": token,
        "message": f"تم اعتماد هذا الجهاز رسمياً كجهاز مطور فائق (SuperDev) خاص بـ {dev_name} بنجاح!",
    }


@license_router.post("/superdev/generate-key/", response={200: SuperDevGenerateKeyOut, 403: dict, 400: dict}, auth=JWTAuth())
def superdev_generate_product_key(request, data: SuperDevGenerateKeyIn):
    _require_superdev_device(request)

    machine_id = (data.machine_id or "").strip()
    match bool(machine_id):
        case False:
            return 400, {"message": "يرجى إدخال معرّف الجهاز (Machine ID)."}

    from core.license_service import generate_valid_product_key

    key = generate_valid_product_key(machine_id)
    dev_name = request.auth.get_full_name() or request.auth.username
    return {
        "success": True,
        "machine_id": machine_id.upper(),
        "product_key": key,
        "generated_by": dev_name,
        "message": f"تم استخراج كود التفعيل بنجاح لجهاز العميل ({data.client_name or machine_id})!",
    }


# --- فحص وتهيئة قاعدة بيانات PostgreSQL ---

class DatabaseStatusOut(Schema):
    engine: str
    is_postgres: bool
    db_name: str
    db_host: str
    db_port: str
    db_user: str
    port_open: bool
    status: str
    message: str


@license_router.get("/db-status/", response=DatabaseStatusOut, auth=JWTAuth())
def get_database_status(request):
    _require_manager(request)

    db_cfg = connection.settings_dict
    engine = db_cfg.get("ENGINE", "")
    is_postgres = "postgresql" in engine
    db_name = str(db_cfg.get("NAME", ""))
    db_host = db_cfg.get("HOST") or "127.0.0.1"
    db_port = str(db_cfg.get("PORT") or "5432")
    db_user = db_cfg.get("USER") or "postgres"

    port_open = False
    try:
        port_num = int(db_port)
        if 1 <= port_num <= 65535:
            with socket.create_connection((db_host, port_num), timeout=1.0):
                port_open = True
    except (ValueError, TypeError, OSError):
        port_open = False

    match (is_postgres, port_open):
        case (True, _):
            status = "connected_postgres"
            message = "متصل بنجاح بقاعدة بيانات PostgreSQL الرسمية."
        case (False, True):
            status = "postgres_port_detected"
            message = "تم اكتشاف منفذ خادم PostgreSQL (5432) نشطاً! تأكد من إنشاء قاعدة البيانات وتطبيق migrations."
        case (False, False):
            status = "sqlite_fallback"
            message = "يعمل النظام حالياً على قاعدة البيانات المحلية SQLite3 الاحتياطية."

    return {
        "engine": "PostgreSQL" if is_postgres else "SQLite3",
        "is_postgres": is_postgres,
        "db_name": db_name,
        "db_host": db_host,
        "db_port": db_port,
        "db_user": db_user,
        "port_open": port_open,
        "status": status,
        "message": message,
    }


class AutoSetupPostgresIn(Schema):
    db_name: Optional[str] = "restaurant_db"
    db_user: Optional[str] = "postgres"
    db_password: str
    db_host: Optional[str] = "127.0.0.1"
    db_port: Optional[str] = "5432"
    admin_password: Optional[str] = None


class AutoSetupPostgresOut(Schema):
    success: bool
    db_created: bool
    db_name: str
    message: str
    details: Optional[str] = None
    engine: str


@license_router.post(
    "/superdev/auto-setup-postgres/",
    response={200: AutoSetupPostgresOut, 400: dict, 403: dict, 409: dict, 500: dict},
    auth=JWTAuth(),
)
def auto_setup_postgres(request, data: AutoSetupPostgresIn):
    _require_local_dev_mode()
    _require_superdev_device(request)

    db_name = (data.db_name or "restaurant_db").strip()
    db_user = (data.db_user or "postgres").strip()
    db_password = data.db_password
    db_host = (data.db_host or "127.0.0.1").strip()
    db_port = str(data.db_port or "5432").strip()

    # 1. التحقق المسبق من جميع المدخلات قبل لمس الخادم أو ملف .env
    if not DB_IDENTIFIER_RE.match(db_name) or db_name.lower() in RESERVED_PG_DATABASES:
        return 400, {"message": f"اسم قاعدة البيانات '{db_name}' غير صالح أو محجوز."}

    if not DB_IDENTIFIER_RE.match(db_user):
        return 400, {"message": f"اسم مستخدم قاعدة البيانات '{db_user}' غير صالح."}

    if data.admin_password is not None and len(data.admin_password) < 8:
        return 400, {"message": "كلمة مرور المدير الافتراضية يجب أن تكون 8 أحرف على الأقل."}

    try:
        port_num = int(db_port)
        if not (1 <= port_num <= 65535):
            raise ValueError
    except ValueError:
        return 400, {"message": "رقم منفذ PostgreSQL غير صالح."}

    # 2. منع التنفيذ المتزامن للتهيئة والهجرات
    if not _PG_SETUP_LOCK.acquire(blocking=False):
        return 409, {"message": "عملية تهيئة قاعدة البيانات قيد التنفيذ حالياً، يرجى الانتظار."}

    try:
        try:
            conn = psycopg2.connect(
                dbname="postgres",
                user=db_user,
                password=db_password,
                host=db_host,
                port=port_num,
                connect_timeout=5,
            )
            conn.set_isolation_level(ISOLATION_LEVEL_AUTOCOMMIT)
        except Exception as e:
            return 400, {"message": f"تعذر الاتصال بخادم PostgreSQL ({db_host}:{port_num}). الخطأ: {e}"}

        db_created = False
        try:
            with conn.cursor() as cur:
                cur.execute("SELECT 1 FROM pg_database WHERE datname = %s", (db_name,))
                if not cur.fetchone():
                    try:
                        cur.execute(
                            sql.SQL("CREATE DATABASE {} WITH OWNER {} ENCODING 'UTF8';").format(
                                sql.Identifier(db_name),
                                sql.Identifier(db_user),
                            )
                        )
                        db_created = True
                    except pg_errors.DuplicateDatabase:
                        db_created = False
        except Exception as e:
            return 500, {"message": f"فشل في إنشاء قاعدة البيانات '{db_name}'. الخطأ: {e}"}
        finally:
            conn.close()

        env_path = getattr(settings, "ENV_FILE", settings.BASE_DIR / ".env")
        try:
            _write_env_atomic(
                env_path,
                {
                    "USE_POSTGRES": "True",
                    "DB_NAME": db_name,
                    "DB_USER": db_user,
                    "DB_PASSWORD": db_password,
                    "DB_HOST": db_host,
                    "DB_PORT": str(port_num),
                },
            )
        except (OSError, ValueError) as e:
            return 500, {"message": f"تم إنشاء قاعدة البيانات ولكن فشل حفظ ملف الإعدادات .env: {e}"}

        new_db_cfg = {
            **settings.DATABASES["default"],
            "ENGINE": "django.db.backends.postgresql",
            "NAME": db_name,
            "USER": db_user,
            "PASSWORD": db_password,
            "HOST": db_host,
            "PORT": str(port_num),
        }
        settings.DATABASES["default"] = new_db_cfg
        connections.databases["default"] = new_db_cfg
        connections.close_all()

        out = io.StringIO()
        try:
            call_command("migrate", interactive=False, stdout=out)
            migration_output = out.getvalue()
        except Exception as e:
            return 500, {"message": f"حدث خطأ أثناء تطبيق الهجرات (Migrations): {e}", "details": str(e)}

        if data.admin_password:
            User = get_user_model()
            if not User.objects.filter(is_superuser=True).exists():
                User.objects.create_superuser("admin", "admin@restoerp.dev", data.admin_password)

        msg = (
            f"تم إنشاء وتجهيز قاعدة بيانات PostgreSQL ('{db_name}') وتطبيق كافة جداول النظام بنجاح تام!"
            if db_created
            else f"تم التحقق من قاعدة البيانات '{db_name}' وتحديث وتطبيق كافة الجداول بنجاح!"
        )

        return {
            "success": True,
            "db_created": db_created,
            "db_name": db_name,
            "message": msg,
            "details": migration_output,
            "engine": "PostgreSQL",
        }
    finally:
        _PG_SETUP_LOCK.release()


# --- مركز التحديثات والصيانة (Updates Center) ---

class ChangelogEntryOut(Schema):
    version: str
    date: str
    title: str
    highlights: List[str]


class UpdateCheckOut(Schema):
    current_version: str
    latest_version: str
    update_available: bool
    status: str  # "up_to_date" | "update_available" | "offline"
    github_connected: bool
    github_repo: str
    latest_commit_sha: Optional[str] = None
    latest_commit_message: Optional[str] = None
    latest_build_url: Optional[str] = None
    error_detail: Optional[str] = None
    channel: str
    environment: str  # "desktop" | "web"
    database_engine: str
    release_name: str
    release_notes: str
    published_at: Optional[str] = None
    download_url: str
    actions_url: str
    checked_at: str
    message: str
    changelog: List[ChangelogEntryOut]


class ApplyMigrationsOut(Schema):
    success: bool
    message: str
    details: Optional[str] = None
    database_engine: str


class OpenExternalUrlIn(Schema):
    url: str


class OpenExternalUrlOut(Schema):
    success: bool
    message: str


class StartUpdateDownloadIn(Schema):
    download_url: str
    version: Optional[str] = None


class UpdateDownloadStatusOut(Schema):
    status: str  # idle | downloading | completed | error
    version: Optional[str] = None
    download_url: Optional[str] = None
    file_path: Optional[str] = None
    file_name: Optional[str] = None
    downloaded_bytes: int = 0
    total_bytes: int = 0
    percent: int = 0
    message: str = ""
    error: Optional[str] = None


class LaunchInstallerIn(Schema):
    file_path: Optional[str] = None


class LaunchInstallerOut(Schema):
    success: bool
    message: str
    file_path: Optional[str] = None


SYSTEM_CHANGELOG = [
    {
        "version": "1.0.0",
        "date": "2026-12",
        "title": "الإصدار الرسمي المتكامل لنظام RestoSystem للمطاعم والمقاهي",
        "highlights": [
            "نقطة بيع سريعة (POS) بدعم الدفع النقدي والبطاقة والآجل والطلبات المعلقة والباركود.",
            "شاشة المطبخ المتزامنة (KDS) مع الجدولة الذكية لنزول الأطباق ومسارات الصالة والسفري والتوصيل.",
            "إدارة المخزون والوصفات والجرد الفعلي وأوامر الشراء التلقائية مع متوسط التكلفة المرجح.",
            "كشف هامش الربح (COGS)، تسوية الورديات، وحدة حساب وإخراج الزكاة، وفوترة ZATCA QR 80mm.",
            "التحويل التلقائي للقاعدة المحلية SQLite3 عند عدم توفر PostgreSQL على جهاز العميل.",
            "تطبيق سطح مكتب مستقل لنظام Windows عبر Tauri مع إخفاء أدوات المطورين (SuperDev).",
        ],
    },
]


def _get_current_app_version() -> str:
    env_ver = (os.environ.get("RESTOSYSTEM_VERSION") or "").strip()
    if env_ver:
        return env_ver.lstrip("vV")

    meipass = Path(getattr(sys, "_MEIPASS", settings.BASE_DIR))
    exe_dir = Path(sys.executable).parent if getattr(sys, "frozen", False) else Path(settings.BASE_DIR)
    root_dir = Path(settings.BASE_DIR).parent
    for cfg_path in [
        Path(settings.BASE_DIR) / "build_version.json",
        meipass / "restaurantsApi" / "build_version.json",
        exe_dir / "build_version.json",
        root_dir / "restaurant-frontend" / "src-tauri" / "tauri.conf.json",
        root_dir / "package.json",
    ]:
        try:
            if cfg_path.exists():
                parsed = json.loads(cfg_path.read_text(encoding="utf-8"))
                ver = str(parsed.get("version") or "").strip()
                if ver:
                    return ver.lstrip("vV")
        except Exception:
            continue
    return APP_FALLBACK_VERSION


def _parse_semver(version_str: str) -> tuple[int, ...]:
    nums = re.findall(r"\d+", version_str or "")
    if not nums:
        return (0, 0, 0)
    parts = [int(n) for n in nums[:3]]
    while len(parts) < 3:
        parts.append(0)
    return tuple(parts)


def _build_ssl_context() -> ssl.SSLContext:
    """بناء سياق SSL يدعم شهادات certifi المجمّعة داخل PyInstaller وشهادات النظام."""
    try:
        import certifi
        ca_bundle = certifi.where()
        if ca_bundle and os.path.exists(ca_bundle):
            return ssl.create_default_context(cafile=ca_bundle)
    except Exception:
        pass
    return ssl.create_default_context()


def _fetch_github_json(url: str, timeout: float = 8.0) -> tuple[int, Optional[dict], Optional[str]]:
    headers = {
        "Accept": "application/vnd.github+json",
        "User-Agent": "RestoSystem-UpdateCenter/1.0",
    }
    gh_token = (os.environ.get("GITHUB_TOKEN") or os.environ.get("RESTOSYSTEM_GITHUB_TOKEN") or "").strip()
    if gh_token:
        headers["Authorization"] = f"Bearer {gh_token}"

    # 1. محاولة عبر مكتبة requests (مع شهادات certifi / النظام)
    try:
        import requests as _requests
        verify_ca: object = True
        try:
            import certifi
            ca_path = certifi.where()
            if ca_path and os.path.exists(ca_path):
                verify_ca = ca_path
        except Exception:
            verify_ca = True

        resp = _requests.get(url, headers=headers, timeout=timeout, verify=verify_ca)
        if resp.status_code == 200:
            return 200, resp.json(), None
        return resp.status_code, None, f"HTTP {resp.status_code}"
    except Exception as req_err:
        last_err = str(req_err)

    # 2. بديل عبر urllib وسياق SSL الموحد
    req = urllib.request.Request(url, headers=headers)
    try:
        ctx = _build_ssl_context()
        with urllib.request.urlopen(req, timeout=timeout, context=ctx) as resp:
            return resp.status, json.loads(resp.read().decode("utf-8")), None
    except urllib.error.HTTPError as http_err:
        return http_err.code, None, f"HTTP {http_err.code}"
    except Exception as url_err:
        return 0, None, str(url_err) or last_err


@core_router.get("/updates/check/", response=UpdateCheckOut, auth=JWTAuth())
def check_system_updates(request):
    """فحص توفر إصدارات وتحديثات جديدة للنظام عبر GitHub Releases مع دعم العمل بدون إنترنت."""
    _require_manager(request)

    current_version = _get_current_app_version()
    engine = connection.settings_dict.get("ENGINE", "")
    db_engine = "PostgreSQL" if "postgresql" in engine else "SQLite3"
    environment = "desktop" if getattr(sys, "frozen", False) else "web"
    releases_page = f"https://github.com/{GITHUB_REPO}/releases"
    actions_page = f"https://github.com/{GITHUB_REPO}/actions"
    checked_at = timezone.now().isoformat()

    latest_version = current_version
    update_available = False
    status_code_str = "up_to_date"
    github_connected = False
    latest_commit_sha: Optional[str] = None
    latest_commit_message: Optional[str] = None
    latest_build_url: Optional[str] = None
    error_detail: Optional[str] = None
    release_name = f"RestoSystem v{current_version}"
    release_notes = "أنت تستخدم أحدث إصدار مستقر من نظام RestoSystem لإدارة المطاعم والمقاهي."
    published_at: Optional[str] = None
    download_url = releases_page
    message = "النظام محدّث ويعمل على أحدث إصدار متاح."

    http_status, release_data, rel_err = _fetch_github_json(
        f"https://api.github.com/repos/{GITHUB_REPO}/releases/latest"
    )

    if http_status == 200 and isinstance(release_data, dict):
        github_connected = True
        tag = str(release_data.get("tag_name") or current_version).strip()
        latest_version = tag.lstrip("vV") or current_version
        release_name = str(release_data.get("name") or f"RestoSystem v{latest_version}")
        release_notes = str(release_data.get("body") or "").strip() or release_notes
        published_at = release_data.get("published_at")
        download_url = str(release_data.get("html_url") or releases_page)

        for asset in release_data.get("assets") or []:
            asset_name = str(asset.get("name") or "").lower()
            if asset_name.endswith(".exe") and asset.get("browser_download_url"):
                download_url = str(asset["browser_download_url"])
                break

        if _parse_semver(latest_version) > _parse_semver(current_version):
            update_available = True
            status_code_str = "update_available"
            message = f"تم الاتصال بـ GitHub: يتوفر إصدار جديد (v{latest_version}) جاهز للتحميل والتثبيت."
        else:
            status_code_str = "up_to_date"
            message = f"تم الاتصال بـ GitHub بنجاح. النظام محدّث بالكامل على الإصدار الأخير (v{current_version})."
    elif http_status == 404:
        # لا توجد إصدارات رسمية منشورة (Releases) بعد — نتحقق من آخر تحديث في الفرع الرئيسي وآخر بناء ناجح
        commit_status, commit_data, commit_err = _fetch_github_json(
            f"https://api.github.com/repos/{GITHUB_REPO}/commits/main"
        )
        if commit_status == 200 and isinstance(commit_data, dict):
            github_connected = True
            latest_commit_sha = str(commit_data.get("sha") or "")[:7] or None
            commit_info = commit_data.get("commit") or {}
            commit_date = (commit_info.get("committer") or {}).get("date")
            commit_msg = str(commit_info.get("message") or "").splitlines()[0]
            latest_commit_message = commit_msg or None
            published_at = commit_date
            if commit_msg:
                release_notes = f"آخر تحديث على GitHub ({latest_commit_sha}): {commit_msg}"
            status_code_str = "up_to_date"
            message = f"متصل بخادم GitHub بنجاح. النظام يعمل على الإصدار الحالي (v{current_version})."
        else:
            status_code_str = "offline"
            error_detail = commit_err or rel_err
            message = "تعذر الوصول إلى خادم GitHub حالياً. يعمل النظام بشكل طبيعي في الوضع المحلي."
    else:
        status_code_str = "offline"
        error_detail = rel_err
        message = "تعذر الاتصال بخادم GitHub (تحقق من الاتصال بالإنترنت). يعمل النظام بكفاءة في الوضع المحلي."

    # جلب رابط آخر بناء Windows ناجح من GitHub Actions عند توفر الاتصال
    if github_connected:
        runs_status, runs_data, _ = _fetch_github_json(
            f"https://api.github.com/repos/{GITHUB_REPO}/actions/runs?status=success&per_page=3",
            timeout=5.0,
        )
        if runs_status == 200 and isinstance(runs_data, dict):
            for run in runs_data.get("workflow_runs") or []:
                if "windows" in str(run.get("name") or "").lower() or run.get("html_url"):
                    latest_build_url = str(run.get("html_url") or actions_page)
                    break

    return {
        "current_version": current_version,
        "latest_version": latest_version,
        "update_available": update_available,
        "status": status_code_str,
        "github_connected": github_connected,
        "github_repo": GITHUB_REPO,
        "latest_commit_sha": latest_commit_sha,
        "latest_commit_message": latest_commit_message,
        "latest_build_url": latest_build_url or actions_page,
        "error_detail": error_detail,
        "channel": "stable",
        "environment": environment,
        "database_engine": db_engine,
        "release_name": release_name,
        "release_notes": release_notes,
        "published_at": published_at,
        "download_url": download_url,
        "actions_url": actions_page,
        "checked_at": checked_at,
        "message": message,
        "changelog": SYSTEM_CHANGELOG,
    }


@core_router.post("/updates/apply-migrations/", response={200: ApplyMigrationsOut, 409: dict, 500: dict}, auth=JWTAuth())
def apply_system_migrations(request):
    """فحص وتطبيق أي تحديثات معلّقة على جداول قاعدة البيانات بأمان."""
    _require_manager(request)

    if not _MIGRATE_LOCK.acquire(blocking=False):
        return 409, {"message": "عملية تحديث قاعدة البيانات قيد التنفيذ حالياً، يرجى الانتظار."}

    engine = connection.settings_dict.get("ENGINE", "")
    db_engine = "PostgreSQL" if "postgresql" in engine else "SQLite3"

    try:
        out = io.StringIO()
        call_command("migrate", interactive=False, no_color=True, stdout=out)
        output_text = out.getvalue().strip()
        has_no_changes = "No migrations to apply" in output_text
        msg = (
            "قاعدة البيانات محدثة بالكامل ولا توجد جداول جديدة للتطبيق."
            if has_no_changes
            else "تم تحديث بنية جداول قاعدة البيانات وتطبيق التحديثات بنجاح!"
        )
        return {
            "success": True,
            "message": msg,
            "details": output_text or "OK",
            "database_engine": db_engine,
        }
    except Exception as e:
        return 500, {"message": f"حدث خطأ أثناء تحديث قاعدة البيانات: {e}"}
    finally:
        _MIGRATE_LOCK.release()


def _is_trusted_update_url(url: str) -> bool:
    try:
        parsed = urllib.parse.urlparse((url or "").strip())
    except Exception:
        return False
    if parsed.scheme != "https":
        return False
    host = (parsed.hostname or "").lower()
    if host == "github.com":
        return parsed.path.lower().startswith(f"/{GITHUB_REPO.lower()}")
    if host in {"objects.githubusercontent.com", "release-assets.githubusercontent.com"}:
        return True
    return False


def _get_updates_download_dir() -> Path:
    candidates = [
        Path.home() / "Downloads",
        Path(tempfile.gettempdir()) / "RestoSystem_Updates",
    ]
    for folder in candidates:
        try:
            folder.mkdir(parents=True, exist_ok=True)
            test_file = folder / ".restosystem_write_test"
            test_file.write_text("ok", encoding="utf-8")
            test_file.unlink(missing_ok=True)
            return folder
        except Exception:
            continue
    fallback = Path(tempfile.gettempdir())
    fallback.mkdir(parents=True, exist_ok=True)
    return fallback


def _open_url_in_os_browser(url: str) -> None:
    if sys.platform == "win32":
        os.startfile(url)  # type: ignore[attr-defined]
    else:
        webbrowser.open(url, new=2)


def _download_update_worker(download_url: str, version_label: str, dest_path: Path) -> None:
    tmp_path = dest_path.with_suffix(dest_path.suffix + ".part")
    headers = {
        "User-Agent": "RestoSystem-UpdateCenter/1.0",
        "Accept": "application/octet-stream, */*",
    }
    try:
        try:
            import requests as _requests
            verify_ca: object = True
            try:
                import certifi
                ca_path = certifi.where()
                if ca_path and os.path.exists(ca_path):
                    verify_ca = ca_path
            except Exception:
                verify_ca = True

            with _requests.get(
                download_url,
                headers=headers,
                stream=True,
                timeout=(15, 60),
                allow_redirects=True,
                verify=verify_ca,
            ) as resp:
                resp.raise_for_status()
                total_bytes = int(resp.headers.get("Content-Length") or 0)
                downloaded = 0
                with _UPDATE_DOWNLOAD_LOCK:
                    _UPDATE_DOWNLOAD_STATE["total_bytes"] = total_bytes
                    _UPDATE_DOWNLOAD_STATE["message"] = f"جاري تحميل الإصدار v{version_label}..."

                with open(tmp_path, "wb") as f:
                    for chunk in resp.iter_content(chunk_size=131072):
                        if not chunk:
                            continue
                        f.write(chunk)
                        downloaded += len(chunk)
                        pct = int((downloaded * 100) / total_bytes) if total_bytes > 0 else 0
                        with _UPDATE_DOWNLOAD_LOCK:
                            _UPDATE_DOWNLOAD_STATE["downloaded_bytes"] = downloaded
                            _UPDATE_DOWNLOAD_STATE["percent"] = min(pct, 99)
        except ImportError:
            req = urllib.request.Request(download_url, headers=headers)
            ctx = _build_ssl_context()
            with urllib.request.urlopen(req, timeout=60, context=ctx) as resp:
                total_bytes = int(resp.headers.get("Content-Length") or 0)
                downloaded = 0
                with _UPDATE_DOWNLOAD_LOCK:
                    _UPDATE_DOWNLOAD_STATE["total_bytes"] = total_bytes
                with open(tmp_path, "wb") as f:
                    while True:
                        chunk = resp.read(131072)
                        if not chunk:
                            break
                        f.write(chunk)
                        downloaded += len(chunk)
                        pct = int((downloaded * 100) / total_bytes) if total_bytes > 0 else 0
                        with _UPDATE_DOWNLOAD_LOCK:
                            _UPDATE_DOWNLOAD_STATE["downloaded_bytes"] = downloaded
                            _UPDATE_DOWNLOAD_STATE["percent"] = min(pct, 99)

        if not tmp_path.exists() or tmp_path.stat().st_size < 1024 * 100:
            raise RuntimeError("الملف الذي تم تحميله غير مكتمل أو غير صالح.")

        if dest_path.exists():
            try:
                dest_path.unlink()
            except Exception:
                pass
        tmp_path.replace(dest_path)
        final_size = dest_path.stat().st_size

        with _UPDATE_DOWNLOAD_LOCK:
            _UPDATE_DOWNLOAD_STATE.update(
                {
                    "status": "completed",
                    "file_path": str(dest_path),
                    "file_name": dest_path.name,
                    "downloaded_bytes": final_size,
                    "total_bytes": final_size,
                    "percent": 100,
                    "message": f"تم تحميل الإصدار v{version_label} بنجاح! اضغط على «تثبيت التحديث الآن» للبدء.",
                    "error": None,
                }
            )
    except Exception as exc:
        try:
            tmp_path.unlink(missing_ok=True)
        except Exception:
            pass
        with _UPDATE_DOWNLOAD_LOCK:
            _UPDATE_DOWNLOAD_STATE.update(
                {
                    "status": "error",
                    "error": str(exc),
                    "message": "تعذر إكمال تحميل ملف التحديث. يمكنك إعادة المحاولة أو التحميل عبر المتصفح.",
                }
            )


@core_router.post("/updates/open-url/", response={200: OpenExternalUrlOut, 400: dict, 500: dict}, auth=JWTAuth())
def open_update_external_url(request, payload: OpenExternalUrlIn):
    """فتح رابط GitHub أو رابط تحميل التحديث مباشرة في المتصفح الافتراضي للنظام."""
    _require_manager(request)
    url = (payload.url or "").strip()
    if not _is_trusted_update_url(url):
        return 400, {"message": "الرابط غير مسموح به. يُسمح فقط بروابط مستودع RestoSystem الرسمية على GitHub."}
    try:
        _open_url_in_os_browser(url)
        return {"success": True, "message": "تم فتح الرابط في المتصفح الافتراضي بنجاح."}
    except Exception as exc:
        return 500, {"message": f"تعذر فتح الرابط تلقائياً: {exc}"}


@core_router.post("/updates/download/", response={200: UpdateDownloadStatusOut, 400: dict}, auth=JWTAuth())
def start_system_update_download(request, payload: StartUpdateDownloadIn):
    """بدء تحميل ملف مثبّت التحديث (.exe) من GitHub في الخلفية مع تتبع التقدم."""
    _require_manager(request)
    download_url = (payload.download_url or "").strip()
    if not _is_trusted_update_url(download_url):
        return 400, {"message": "رابط تحميل التحديث غير موثوق."}

    clean_version = re.sub(r"[^0-9A-Za-z._-]", "", (payload.version or "latest").lstrip("vV")) or "latest"
    file_name = f"RestoSystem_v{clean_version}_x64-setup.exe"
    dest_dir = _get_updates_download_dir()
    dest_path = dest_dir / file_name

    with _UPDATE_DOWNLOAD_LOCK:
        if _UPDATE_DOWNLOAD_STATE.get("status") == "downloading":
            return dict(_UPDATE_DOWNLOAD_STATE)

        if dest_path.exists() and dest_path.stat().st_size > 1024 * 1024:
            size_bytes = dest_path.stat().st_size
            _UPDATE_DOWNLOAD_STATE.update(
                {
                    "status": "completed",
                    "version": clean_version,
                    "download_url": download_url,
                    "file_path": str(dest_path),
                    "file_name": dest_path.name,
                    "downloaded_bytes": size_bytes,
                    "total_bytes": size_bytes,
                    "percent": 100,
                    "message": f"ملف التحديث v{clean_version} محمّل مسبقاً وجاهز للتثبيت الآن.",
                    "error": None,
                }
            )
            return dict(_UPDATE_DOWNLOAD_STATE)

        _UPDATE_DOWNLOAD_STATE.update(
            {
                "status": "downloading",
                "version": clean_version,
                "download_url": download_url,
                "file_path": str(dest_path),
                "file_name": dest_path.name,
                "downloaded_bytes": 0,
                "total_bytes": 0,
                "percent": 0,
                "message": f"جاري الاتصال بخادم GitHub لتحميل الإصدار v{clean_version}...",
                "error": None,
            }
        )
        snapshot = dict(_UPDATE_DOWNLOAD_STATE)

    worker = threading.Thread(
        target=_download_update_worker,
        args=(download_url, clean_version, dest_path),
        daemon=True,
    )
    worker.start()
    return snapshot


@core_router.get("/updates/download-status/", response=UpdateDownloadStatusOut, auth=JWTAuth())
def get_system_update_download_status(request):
    """إرجاع حالة وتقدم تحميل التحديث الحالي."""
    _require_manager(request)
    with _UPDATE_DOWNLOAD_LOCK:
        return dict(_UPDATE_DOWNLOAD_STATE)


@core_router.post("/updates/launch-installer/", response={200: LaunchInstallerOut, 400: dict, 404: dict, 500: dict}, auth=JWTAuth())
def launch_system_update_installer(request, payload: LaunchInstallerIn):
    """تشغيل ملف مثبّت التحديث المحمّل على نظام Windows عبر ShellExecute لدعم صلاحيات UAC."""
    _require_manager(request)
    with _UPDATE_DOWNLOAD_LOCK:
        candidate = (payload.file_path or _UPDATE_DOWNLOAD_STATE.get("file_path") or "").strip()

    if not candidate:
        return 400, {"message": "لم يتم تحميل ملف تحديث بعد."}

    target_path = Path(candidate).resolve()
    if not target_path.exists() or not target_path.is_file():
        return 404, {"message": "لم يتم العثور على ملف المثبّت. يرجى إعادة التحميل."}

    if target_path.suffix.lower() != ".exe" or not target_path.name.startswith("RestoSystem_"):
        return 400, {"message": "الملف المحدد ليس مثبّتاً رسمياً لنظام RestoSystem."}

    try:
        if sys.platform == "win32":
            os.startfile(str(target_path))  # type: ignore[attr-defined]
            return {
                "success": True,
                "message": "تم تشغيل معالج تثبيت التحديث! يرجى الموافقة على نافذة Windows (UAC) وإكمال التثبيت.",
                "file_path": str(target_path),
            }
        return {
            "success": True,
            "message": f"تم حفظ ملف التحديث في: {target_path}",
            "file_path": str(target_path),
        }
    except Exception as exc:
        return 500, {"message": f"تعذر تشغيل المثبّت تلقائياً ({exc}). يمكنك تشغيله يدوياً من مجلد التنزيلات: {target_path}"}
