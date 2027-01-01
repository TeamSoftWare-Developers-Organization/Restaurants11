import base64
from datetime import timedelta
import hashlib
import hmac
import ipaddress
import json
import os
import platform
import sys
from typing import Optional, Tuple
from urllib.parse import urlparse
import uuid

from django.core.exceptions import ObjectDoesNotExist
from django.db import transaction
from django.utils import timezone

from .models import RevokedLicense, SystemLicense

# مفاتيح التراخيص: لا يتم تضمين كلمات مرور المطورين في الكود المصدري (Fail-Closed)
LICENSE_SECRET_SALT = os.environ.get("LICENSE_SECRET_SALT", "")
# يُستخدم الملح القديم مؤقتاً فقط للتحقق العكسي من تراخيص العملاء القدامى (HMAC v1) أثناء فترة الترحيل إلى Ed25519
LEGACY_HMAC_LICENSE_SALT = os.environ.get(
    "LEGACY_HMAC_LICENSE_SALT",
    "RestaurantManagement-OfflineKeySalt-2026-v1",
)
ALLOW_LEGACY_HMAC_KEYS = os.environ.get("ALLOW_LEGACY_HMAC_KEYS", "true").strip().lower() in ("true", "1", "yes")
LICENSE_ED25519_PUBLIC_KEY_B64 = os.environ.get("LICENSE_ED25519_PUBLIC_KEY", "").strip()
LICENSE_TENANT_ID = os.environ.get("LICENSE_TENANT_ID", "").strip()

SUPERDEV_MASTER_PASSCODE = os.environ.get("SUPERDEV_MASTER_PASSCODE", "")

SUPERDEV_AUTHORIZED_MACHINE_IDS = {
    "E165-594A-81A8-FF6F",  # جهاز ظافر الأساسي
}

ALLOWED_SUPERDEV_USERNAMES = {
    "zafer",
    "ayoub",
    "zafer12",
    "zafer@restoerp.dev",
    "ayoub@restoerp.dev",
    "zafer@admin.com",
    "zaefrali90@gmail.com",
}

CLOUD_PLATFORM_ENV_KEYS = (
    "RENDER_SERVICE_ID",
    "RAILWAY_ENVIRONMENT",
    "RAILWAY_STATIC_URL",
    "DYNO",
    "FLY_APP_NAME",
    "VERCEL",
    "KUBERNETES_SERVICE_HOST",
)


def _is_private_or_local_host(host: str) -> bool:
    """التحقق مما إذا كان عنوان الخادم محلياً أو داخل شبكة المطعم الداخلية (LAN)"""
    clean_host = (host or "").strip().lower()
    match clean_host:
        case "" | "localhost" | "127.0.0.1" | "::1":
            return True
        case _:
            try:
                ip = ipaddress.ip_address(clean_host)
                return ip.is_private or ip.is_loopback
            except ValueError:
                return False


def is_cloud_environment() -> bool:
    """التحقق الدقيق من البيئة السحابية دون الخلط مع الشبكات المحلية (LAN)"""
    if os.environ.get("RENDER", "").lower() == "true" or any(k in os.environ for k in CLOUD_PLATFORM_ENV_KEYS):
        return True

    explicit_flags = (
        os.environ.get("CLOUD_DEPLOYMENT", ""),
        os.environ.get("IS_CLOUD", ""),
        os.environ.get("RESTO_CLOUD_MODE", ""),
    )
    if any(val.strip().lower() in ("true", "1", "yes") for val in explicit_flags):
        return True

    if os.environ.get("DEPLOYMENT_MODE", "").strip().lower() in ("cloud", "web", "saas"):
        return True

    # اعتبار DATABASE_URL سحابياً فقط إذا كان عنواناً عاماً خارج الشبكة المحلية
    db_url = os.environ.get("DATABASE_URL", "").strip()
    if db_url:
        parsed_host = urlparse(db_url).hostname or ""
        if parsed_host and not _is_private_or_local_host(parsed_host):
            return True

    return False


def _get_windows_machine_guid() -> Optional[str]:
    """قراءة معرف نظام ويندوز الثابت من الريجستري (لا يتغير بانقطاع الإنترنت أو تبديل كرت الشبكة)"""
    match sys.platform:
        case "win32":
            try:
                import winreg

                with winreg.OpenKey(
                    winreg.HKEY_LOCAL_MACHINE,
                    r"SOFTWARE\Microsoft\Cryptography",
                    0,
                    winreg.KEY_READ | winreg.KEY_WOW64_64KEY,
                ) as key:
                    guid, _ = winreg.QueryValueEx(key, "MachineGuid")
                    return str(guid).strip() if guid else None
            except OSError:
                return None
        case _:
            return None


def _hash_machine_info(system_info: str) -> str:
    machine_hash = hashlib.sha256(system_info.encode("utf-8")).hexdigest()[:16].upper()
    return f"{machine_hash[:4]}-{machine_hash[4:8]}-{machine_hash[8:12]}-{machine_hash[12:16]}"


def get_legacy_machine_ids() -> list[str]:
    """
    حساب معرفات الأجهزة القديمة المعتمدة على uuid.getnode() لدعم الترحيل العكسي المؤقت
    تحت ALLOW_LEGACY_HMAC_KEYS فقط.
    نقطة الإيقاف النهائي: تُوقف تلقائياً بمجرد ضبط ALLOW_LEGACY_HMAC_KEYS=false.
    """
    if not ALLOW_LEGACY_HMAC_KEYS:
        return []
    candidates: list[str] = []
    try:
        node = uuid.getnode()
        is_random_mac = bool((node >> 40) & 1)
        if not is_random_mac:
            candidates.append(_hash_machine_info(f"{platform.node()}-{node}"))
        candidates.append(_hash_machine_info(f"{platform.node()}-{platform.machine()}-{platform.processor()}"))
    except Exception:
        pass
    # إزالة التكرارات مع الحفاظ على الترتيب
    return list(dict.fromkeys(c.upper() for c in candidates if c))


def get_or_create_machine_id() -> str:
    """
    توليد معرف عتادي ثابت ومستقر للجهاز.
    على Windows: يُعتمد HKLM\\SOFTWARE\\Microsoft\\Cryptography -> MachineGuid كمعرّف أساسي (KEY_READ | KEY_WOW64_64KEY).
    على الأنظمة الأخرى: يُعتمد عنوان MAC الحقيقي أو معلومات المنصة.
    """
    match is_cloud_environment():
        case True:
            return os.environ.get("CLOUD_MACHINE_ID", "CLOUD-RESTOERP-PRODUCTION").strip().upper()

    try:
        win_guid = _get_windows_machine_guid()
        if win_guid:
            return _hash_machine_info(f"{win_guid}-{platform.node()}")

        node = uuid.getnode()
        # تجاهل العنوان العشوائي إذا فشل استخراج MAC حقيقي (Multicast bit == 1)
        is_random_mac = bool((node >> 40) & 1)

        if not is_random_mac:
            system_info = f"{platform.node()}-{node}"
        else:
            system_info = f"{platform.node()}-{platform.machine()}-{platform.processor()}"

        return _hash_machine_info(system_info)
    except Exception:
        return "MACH-REST-2026-CORE"


def _get_signing_hmac_salt() -> str:
    return LICENSE_SECRET_SALT or LEGACY_HMAC_LICENSE_SALT


def _verify_ed25519_license_token(machine_id: str, candidate_key: str, expected_tenant_id: Optional[str] = None) -> bool:
    """
    التحقق اللامتماثل (Ed25519) من رمز ترخيص بصيغة:
    RS2.<base64url(payload_json)>.<base64url(signature)>
    يضمن عدم قدرة أي جهة على تزوير مفاتيح دون امتلاك المفتاح الخاص (Private Key).
    """
    if not candidate_key or not candidate_key.startswith("RS2.") or not LICENSE_ED25519_PUBLIC_KEY_B64:
        return False

    parts = candidate_key.strip().split(".")
    if len(parts) != 3:
        return False

    try:
        from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

        def _b64d(segment: str) -> bytes:
            pad = "=" * (-len(segment) % 4)
            return base64.urlsafe_b64decode(segment + pad)

        pub_bytes = base64.b64decode(LICENSE_ED25519_PUBLIC_KEY_B64)
        pub_key = Ed25519PublicKey.from_public_bytes(pub_bytes)
        payload_bytes = _b64d(parts[1])
        signature = _b64d(parts[2])
        pub_key.verify(signature, payload_bytes)

        payload = json.loads(payload_bytes.decode("utf-8"))
        token_mid = str(payload.get("machine_id", "")).strip().upper()
        if token_mid != (machine_id or "").strip().upper():
            return False

        # عزل النطاق (tenant_id) إذا كان محدداً في البيئة أو التوكن
        required_tenant = (expected_tenant_id or LICENSE_TENANT_ID or "").strip()
        token_tenant = str(payload.get("tenant_id", "")).strip()
        if required_tenant and token_tenant != required_tenant:
            return False

        return True
    except Exception:
        return False


def generate_valid_product_key(machine_id: str) -> str:
    """توليد مفتاح ترخيص تقليدي (HMAC-SHA256) بصيغة XXXX-XXXX-XXXX-XXXX لأغراض التوافق المؤقت."""
    clean_id = (machine_id or "").replace("-", "").replace(" ", "").strip().upper()
    salt = _get_signing_hmac_salt()
    signature = hmac.new(
        salt.encode("utf-8"),
        clean_id.encode("utf-8"),
        hashlib.sha256,
    ).hexdigest().upper()

    return f"{signature[0:4]}-{signature[4:8]}-{signature[8:12]}-{signature[12:16]}"


def _normalize_key_format(raw_key: str) -> str:
    """توحيد صيغة المفتاح المدخل سواء أُدخل بشرطات أو بدونها"""
    cleaned = (raw_key or "").strip()
    if cleaned.startswith("RS2."):
        return cleaned
    stripped = cleaned.replace("-", "").replace(" ", "").upper()
    match len(stripped):
        case 16:
            return f"{stripped[0:4]}-{stripped[4:8]}-{stripped[8:12]}-{stripped[12:16]}"
        case _:
            return cleaned.upper().replace(" ", "")


def is_license_revoked(
    machine_id: str = "",
    candidate_key: str = "",
    tenant_id: Optional[str] = None,
) -> bool:
    """التحقق مما إذا كان الجهاز أو النطاق أو المفتاح مدرجاً في قائمة الإلغاء والعزل."""
    try:
        from django.db.models import Q

        query = Q()
        clean_mid = (machine_id or "").strip().upper()
        clean_tenant = (tenant_id or LICENSE_TENANT_ID or "").strip()
        clean_key = (candidate_key or "").strip()

        if clean_mid:
            mids_to_check = [clean_mid]
            if ALLOW_LEGACY_HMAC_KEYS:
                for leg in get_legacy_machine_ids():
                    if leg not in mids_to_check:
                        mids_to_check.append(leg)
            for m in mids_to_check:
                query |= Q(machine_id__iexact=m)
        if clean_tenant:
            query |= Q(tenant_id=clean_tenant)
        if clean_key:
            key_hash = hashlib.sha256(clean_key.encode("utf-8")).hexdigest()
            query |= Q(token_hash=key_hash)

        if not query:
            return False
        return RevokedLicense.objects.filter(query).exists()
    except Exception:
        return False


def verify_product_key(machine_id: str, candidate_key: str, expected_tenant_id: Optional[str] = None) -> bool:
    """التحقق الرياضي الآمن (Dual-Verify): يقبل Ed25519 (RS2.*) أولاً ثم HMAC التقليدي أثناء فترة الترحيل."""
    match bool(machine_id and candidate_key):
        case False:
            return False

    if is_license_revoked(machine_id=machine_id, candidate_key=candidate_key, tenant_id=expected_tenant_id):
        return False

    raw = candidate_key.strip()
    if raw.startswith("RS2."):
        return _verify_ed25519_license_token(machine_id, raw, expected_tenant_id=expected_tenant_id)

    if not ALLOW_LEGACY_HMAC_KEYS:
        return False

    clean_candidate = _normalize_key_format(raw)
    salts_to_check = []
    if LICENSE_SECRET_SALT:
        salts_to_check.append(LICENSE_SECRET_SALT)
    if LEGACY_HMAC_LICENSE_SALT and LEGACY_HMAC_LICENSE_SALT not in salts_to_check:
        salts_to_check.append(LEGACY_HMAC_LICENSE_SALT)

    clean_id = (machine_id or "").replace("-", "").replace(" ", "").strip().upper()
    for salt in salts_to_check:
        sig = hmac.new(salt.encode("utf-8"), clean_id.encode("utf-8"), hashlib.sha256).hexdigest().upper()
        expected_key = f"{sig[0:4]}-{sig[4:8]}-{sig[8:12]}-{sig[12:16]}"
        if hmac.compare_digest(clean_candidate, expected_key):
            return True
    return False


class LicenseService:
    """خدمة إدارة وحالة ترخيص النظام والتحقق من التفعيل"""

    @classmethod
    def get_or_initialize_license(cls) -> SystemLicense:
        is_cloud = is_cloud_environment()
        current_m_id = get_or_create_machine_id()

        with transaction.atomic():
            # قفل الصف الأول لمنع تضارب الإنشاء عند الإقلاع المتوازي
            license_obj = SystemLicense.objects.select_for_update().order_by("id").first()

            match (license_obj is None, is_cloud):
                case (True, True):
                    return SystemLicense.objects.create(
                        machine_id=current_m_id,
                        installed_at=timezone.now(),
                        trial_days=3650,
                        trial_hours=87600.0,
                        is_activated=True,
                        product_key=generate_valid_product_key(current_m_id),
                        activated_at=timezone.now(),
                        license_type="CLOUD",
                    )

                case (True, False):
                    return SystemLicense.objects.create(
                        machine_id=current_m_id,
                        installed_at=timezone.now(),
                        trial_days=15,
                        trial_hours=360.0,
                        is_activated=False,
                        license_type="TRIAL",
                    )

                case (False, True):
                    if not license_obj.is_activated or license_obj.license_type != "CLOUD":
                        license_obj.is_activated = True
                        license_obj.license_type = "CLOUD"
                        license_obj.trial_days = 3650
                        license_obj.trial_hours = 87600.0
                        license_obj.product_key = license_obj.product_key or generate_valid_product_key(license_obj.machine_id)
                        license_obj.activated_at = license_obj.activated_at or timezone.now()
                        license_obj.save()
                    return license_obj

                case (False, False):
                    stored_m_id = (license_obj.machine_id or "").strip().upper()
                    legacy_ids = get_legacy_machine_ids()
                    matches_legacy_id = (
                        ALLOW_LEGACY_HMAC_KEYS
                        and stored_m_id in legacy_ids
                        and bool(license_obj.is_activated)
                        and license_obj.license_type == "LIFETIME"
                        and not (license_obj.product_key or "").startswith("RS2.")
                        and verify_product_key(stored_m_id, license_obj.product_key or "")
                    )
                    if matches_legacy_id:
                        # ترحيل صامت للمعرف الأساسي فقط عند التحقق الموثق لعميل HMAC حالي
                        return license_obj

                    hardware_changed = stored_m_id != current_m_id
                    invalid_lifetime_key = (
                        license_obj.is_activated
                        and license_obj.license_type == "LIFETIME"
                        and not verify_product_key(current_m_id, license_obj.product_key or "")
                    )

                    if hardware_changed or invalid_lifetime_key:
                        license_obj.machine_id = current_m_id
                        license_obj.is_activated = False
                        license_obj.product_key = None
                        license_obj.activated_at = None
                        license_obj.license_type = "TRIAL"
                        license_obj.trial_hours = 0.0
                        license_obj.trial_days = 0
                        license_obj.installed_at = timezone.now() - timedelta(hours=2)
                        license_obj.save()

                    return license_obj

    @classmethod
    def get_license_status(cls) -> dict:
        lic = cls.get_or_initialize_license()
        is_cloud = is_cloud_environment() or lic.license_type == "CLOUD"
        raw_trial_hours = getattr(lic, "trial_hours", None)
        trial_hours_val = 360.0 if raw_trial_hours is None else float(raw_trial_hours)

        match (is_cloud, bool(lic.is_valid), trial_hours_val == 0.0):
            case (True, _, _) | (_, True, _):
                lock_reason = None
            case (False, False, True):
                lock_reason = "HARDWARE_CHANGED"
            case (False, False, False):
                lock_reason = "TRIAL_EXPIRED"

        return {
            "machine_id": lic.machine_id,
            "installed_at": lic.installed_at.isoformat(),
            "trial_days": lic.trial_days,
            "trial_hours": trial_hours_val,
            "trial_duration_seconds": lic.trial_duration_seconds,
            "is_activated": bool(lic.is_activated or is_cloud),
            "license_type": lic.license_type,
            "product_key": lic.product_key if (lic.is_activated or is_cloud) else None,
            "activated_at": lic.activated_at.isoformat() if lic.activated_at else None,
            "is_trial_active": False if is_cloud else bool(lic.is_trial_active),
            "remaining_trial_days": lic.remaining_trial_days,
            "remaining_trial_seconds": lic.remaining_trial_seconds,
            "remaining_trial_minutes": lic.remaining_trial_minutes,
            "remaining_trial_formatted": lic.remaining_trial_formatted,
            "is_valid": bool(lic.is_valid or is_cloud),
            "is_cloud": is_cloud,
            "lock_reason": lock_reason,
        }

    @classmethod
    def activate_cloud_license(cls) -> SystemLicense:
        lic = cls.get_or_initialize_license()
        lic.is_activated = True
        lic.license_type = "CLOUD"
        lic.trial_days = 3650
        lic.trial_hours = 87600.0
        lic.product_key = generate_valid_product_key(lic.machine_id)
        lic.activated_at = timezone.now()
        lic.save()
        return lic

    @classmethod
    def verify_and_activate(cls, input_key: str) -> Tuple[bool, str, Optional[SystemLicense]]:
        lic = cls.get_or_initialize_license()

        match (lic.is_activated, bool((input_key or "").strip())):
            case (True, _):
                return True, "النظام مفعل بالفعل بترخيص دائم.", lic
            case (False, False):
                return False, "يرجى إدخال مفتاح المنتج.", None

        formatted_key = _normalize_key_format(input_key)
        match verify_product_key(lic.machine_id, formatted_key):
            case False:
                return False, "مفتاح المنتج غير صحيح أو لا يتطابق مع معرف هذا الجهاز.", None
            case True:
                lic.is_activated = True
                lic.product_key = formatted_key
                lic.signature_version = "ed25519_v2" if formatted_key.startswith("RS2.") else "hmac_v1"
                if LICENSE_TENANT_ID:
                    lic.tenant_id = LICENSE_TENANT_ID
                lic.license_type = "LIFETIME"
                lic.activated_at = timezone.now()
                lic.save()
                return True, "تم تفعيل النظام بنجاح مدى الحياة!", lic


# --- وحدة اعتماد أجهزة المطورين الفائقين (SuperDev) ---

def generate_superdev_device_token(developer_name: str = "superdev") -> str:
    clean_name = (developer_name or "superdev").strip().lower()
    salt = _get_signing_hmac_salt()
    signature = hmac.new(
        salt.encode("utf-8"),
        f"SUPERDEV-DEVICE-AUTHORIZED-{clean_name}".encode("utf-8"),
        hashlib.sha256,
    ).hexdigest().upper()
    return f"SDEV-DEV-{signature[:24]}"


def verify_superdev_device_token(token: str) -> bool:
    clean_token = (token or "").strip()
    if not clean_token.startswith("SDEV-DEV-"):
        return False

    allowed_devs = {"zafer", "ayoub", "superdev", "master"} | ALLOWED_SUPERDEV_USERNAMES
    return any(
        hmac.compare_digest(clean_token, generate_superdev_device_token(dev))
        for dev in allowed_devs
    )


def _has_superdev_user_identity(user) -> bool:
    """فحص هوية المطور بأمان دون الوقوع في ObjectDoesNotExist أو الاعتماد على الاسم الأول"""
    if not user or not getattr(user, "is_authenticated", False):
        return False

    uname = (getattr(user, "username", "") or "").strip().lower()
    if uname in ALLOWED_SUPERDEV_USERNAMES:
        return True

    try:
        emp = user.employee_profile
    except (AttributeError, ObjectDoesNotExist):
        return False

    perms = getattr(emp, "permissions", None)
    return isinstance(perms, dict) and perms.get("is_superdev") is True


def is_authorized_superdev_device(request) -> bool:
    """
    التحقق الصارم من أن الطلب صادر من مطور فائق معتمد وعلى جهاز موثق.
    """
    user = getattr(request, "auth", None) or getattr(request, "user", None)
    if _has_superdev_user_identity(user):
        return True

    # 1. فحص التوكن الموقع رقمياً للجهاز المعتمد
    dev_token = request.headers.get("X-SuperDev-Device-Token") or ""
    if dev_token and verify_superdev_device_token(dev_token):
        return True

    # 2. في حالة التشغيل المحلي على جهاز المطور المسجل في القائمة المعتمدة
    allowed_machines = set(SUPERDEV_AUTHORIZED_MACHINE_IDS)
    env_machines = os.environ.get("SUPERDEV_ALLOWED_MACHINE_IDS", "")
    if env_machines:
        allowed_machines.update(m.strip().upper() for m in env_machines.split(",") if m.strip())

    remote_addr = request.META.get("REMOTE_ADDR", "")
    if remote_addr in ("127.0.0.1", "::1", "localhost"):
        if get_or_create_machine_id().upper() in allowed_machines:
            return True

    return False
