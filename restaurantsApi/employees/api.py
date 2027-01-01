# employees/api.py

from ninja import Router, Schema, File, UploadedFile
from ninja.errors import HttpError
from ninja_jwt.authentication import JWTAuth
from typing import List, Optional
from .models import Employee
from .services.fingerprint_ml import extract_fingerprint_embedding
from django.contrib.auth.models import User
from django.core.exceptions import ObjectDoesNotExist
from django.shortcuts import get_object_or_404
from django.db import transaction
from django.utils import timezone

# إنشاء موجه (Router) خاص بتطبيق employees
employee_router = Router(tags=["الموظفون"])


def _require_manager(request) -> None:
    """التحقق الصارم من صلاحية المدير أو المطور الفائق (401 دون توكن، 403 لغير المدير)."""
    user = getattr(request, "auth", None) or getattr(request, "user", None)
    if not user or not getattr(user, "is_authenticated", False) or not getattr(user, "is_active", False):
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
    if not is_mgr:
        raise HttpError(403, "غير مصرح: إدارة الموظفين متاحة للمديرين فقط.")

# 1. تعريف المخططات (Schemas) لمدخلات ومخرجات البيانات
# Schema لإدخال بيانات موظف جديد (لا يشمل id، وتوقع كلمة مرور نصية)
class EmployeeIn(Schema):
    first_name: str
    last_name: str
    role: str # يمكنك إضافة تحقق هنا لضمان أنها من الخيارات المتاحة
    phone_number: Optional[str] = None # Optional تعني أنه يمكن أن يكون فارغاً
    username: str
    password: Optional[str] = None # ستتم معالجتها لتشفيرها قبل الحفظ
    permissions: Optional[dict] = None
    basic_salary: Optional[float] = 0.0
    work_start_time: Optional[str] = "09:00"
    work_end_time: Optional[str] = "17:00"
    late_grace_period_minutes: Optional[int] = 15
    late_deduction_amount: Optional[float] = 0.0
    absence_deduction_amount: Optional[float] = 0.0

class EmployeePermissionsIn(Schema):
    permissions: dict

# Schema لإخراج بيانات الموظف (يشمل id، ولا يعرض كلمة المرور)
class EmployeeOut(Schema):
    id: int # Django يضيف حقل 'id' تلقائياً كمفتاح أساسي
    first_name: str
    last_name: str
    role: str
    phone_number: Optional[str] = None
    hire_date: str # يمكن تحويله إلى str لسهولة العرض في API
    username: str
    email: Optional[str] = None
    permissions: Optional[dict] = None
    basic_salary: Optional[float] = 0.0
    has_fingerprint: bool = False
    work_start_time: Optional[str] = "09:00"
    work_end_time: Optional[str] = "17:00"
    late_grace_period_minutes: int = 15
    late_deduction_amount: float = 0.0
    absence_deduction_amount: float = 0.0

    @staticmethod
    def resolve_work_start_time(obj):
        if getattr(obj, 'work_start_time', None):
            return obj.work_start_time.strftime('%H:%M')
        return "09:00"

    @staticmethod
    def resolve_work_end_time(obj):
        if getattr(obj, 'work_end_time', None):
            return obj.work_end_time.strftime('%H:%M')
        return "17:00"

    @staticmethod
    def resolve_late_deduction_amount(obj):
        return float(getattr(obj, 'late_deduction_amount', 0.0) or 0.0)

    @staticmethod
    def resolve_absence_deduction_amount(obj):
        return float(getattr(obj, 'absence_deduction_amount', 0.0) or 0.0)

    @staticmethod
    def resolve_email(obj):
        if not obj.user: return ""
        return obj.user.email or ""

    @staticmethod
    def resolve_first_name(obj):
        if not obj.user: return ""
        return obj.user.first_name

    @staticmethod
    def resolve_last_name(obj):
        if not obj.user: return ""
        return obj.user.last_name

    @staticmethod
    def resolve_username(obj):
        if not obj.user: return ""
        return obj.user.username

    @staticmethod
    def resolve_permissions(obj):
        return obj.get_effective_permissions()

    @staticmethod
    def resolve_basic_salary(obj):
        return float(getattr(obj, 'basic_salary', 0.0) or 0.0)

    @staticmethod
    def resolve_has_fingerprint(obj):
        return bool(obj.fingerprint_vector)

    @staticmethod
    def resolve_hire_date(obj):
        """Convert date object to ISO format string"""
        if obj.hire_date:
            return obj.hire_date.isoformat()  # Returns "YYYY-MM-DD" format
        return None

# 2. تعريف نقاط نهاية API

@employee_router.get("/", response=List[EmployeeOut], auth=JWTAuth())
def list_employees(request):
    """
    جلب قائمة بجميع الموظفين (محمي بصلاحيات المدير).
    """
    _require_manager(request)
    employees = Employee.objects.all()
    return employees

@employee_router.post("/", response={200: EmployeeOut, 400: dict, 401: dict, 403: dict}, auth=JWTAuth())
def create_employee(request, employee_data: EmployeeIn):
    """
    إنشاء موظف جديد (محمي بصلاحيات المدير).
    """
    _require_manager(request)
    try:
        with transaction.atomic():
            if User.objects.filter(username=employee_data.username).exists():
                return 400, {"message": "اسم المستخدم مستخدم بالفعل"}

            # 1. Create User
            user = User.objects.create_user(
                username=employee_data.username,
                password=employee_data.password,
                first_name=employee_data.first_name,
                last_name=employee_data.last_name
            )

            # 2. Create Employee Profile
            employee = Employee.objects.create(
                user=user,
                role=employee_data.role,
                phone_number=employee_data.phone_number,
                basic_salary=employee_data.basic_salary or 0.0,
                permissions=employee_data.permissions or {},
                work_start_time=employee_data.work_start_time or "09:00",
                work_end_time=employee_data.work_end_time or "17:00",
                late_grace_period_minutes=employee_data.late_grace_period_minutes if employee_data.late_grace_period_minutes is not None else 15,
                late_deduction_amount=employee_data.late_deduction_amount or 0.0,
                absence_deduction_amount=employee_data.absence_deduction_amount or 0.0
            )
            return 200, employee
            
    except Exception as e:
        return 400, {"message": str(e)}

@employee_router.put("/{employee_id}/", response={200: EmployeeOut, 400: dict, 401: dict, 403: dict}, auth=JWTAuth())
def update_employee(request, employee_id: int, employee_data: EmployeeIn):
    """
    تحديث بيانات موظف (محمي بصلاحيات المدير).
    """
    _require_manager(request)
    employee = get_object_or_404(Employee, id=employee_id)
    try:
        with transaction.atomic():
            user = employee.user
            user.first_name = employee_data.first_name
            user.last_name = employee_data.last_name
            user.username = employee_data.username
            if employee_data.password:
                user.set_password(employee_data.password)
            user.save()

            employee.role = employee_data.role
            employee.phone_number = employee_data.phone_number
            if employee_data.basic_salary is not None:
                employee.basic_salary = employee_data.basic_salary
            if employee_data.permissions is not None:
                employee.permissions = employee_data.permissions
            if employee_data.work_start_time:
                employee.work_start_time = employee_data.work_start_time
            if employee_data.work_end_time:
                employee.work_end_time = employee_data.work_end_time
            if employee_data.late_grace_period_minutes is not None:
                employee.late_grace_period_minutes = employee_data.late_grace_period_minutes
            if employee_data.late_deduction_amount is not None:
                employee.late_deduction_amount = employee_data.late_deduction_amount
            if employee_data.absence_deduction_amount is not None:
                employee.absence_deduction_amount = employee_data.absence_deduction_amount
            employee.save()
            return 200, employee
    except Exception as e:
        return 400, {"message": str(e)}

@employee_router.put("/{employee_id}/permissions/", response={200: EmployeeOut, 400: dict, 401: dict, 403: dict}, auth=JWTAuth())
def update_employee_permissions(request, employee_id: int, data: EmployeePermissionsIn):
    """
    تحديث صلاحيات الموظف بشكل منفصل (محمي بصلاحيات المدير).
    """
    _require_manager(request)
    employee = get_object_or_404(Employee, id=employee_id)
    try:
        employee.permissions = data.permissions
        employee.save()
        return 200, employee
    except Exception as e:
        return 400, {"message": str(e)}

@employee_router.delete("/{employee_id}/", auth=JWTAuth())
def delete_employee(request, employee_id: int):
    """
    حذف موظف (محمي بصلاحيات المدير).
    """
    _require_manager(request)
    employee = get_object_or_404(Employee, id=employee_id)
    if employee.user:
        user = employee.user
        employee.delete()
        user.delete()
    else:
        employee.delete()
    return {"success": True}

@employee_router.post("/{employee_id}/enroll-fingerprint/", response={200: dict, 400: dict, 401: dict, 403: dict}, auth=JWTAuth())
def enroll_fingerprint(request, employee_id: int, file: UploadedFile = File(...)):
    """
    تسجيل أو تحديث بصمة الموظف بواسطة استخراج ميزات TensorFlow وحفظ المتجه (محمي بصلاحيات المدير).
    """
    _require_manager(request)
    employee = get_object_or_404(Employee, id=employee_id)
    try:
        image_bytes = file.read()
        vector = extract_fingerprint_embedding(image_bytes)
        employee.fingerprint_vector = vector
        employee.save(update_fields=['fingerprint_vector'])
        return 200, {
            "success": True,
            "message": f"تم تسجيل بصمة الموظف {employee.name} بنجاح عبر نموذج الذكاء الاصطناعي.",
            "employee_id": employee.id,
            "employee_name": employee.name,
            "vector_size": len(vector)
        }
    except Exception as e:
        return 400, {"message": f"فشل استخراج البصمة: {str(e)}"}

class BiometricEnrollIn(Schema):
    biometric_type: str  # 'webauthn', 'hardware_scanner', 'zkteco_terminal'
    credential_id: str   # Unique credential ID or template ID
    public_key: Optional[str] = None
    device_info: Optional[str] = None
    template_data: Optional[dict] = None

@employee_router.post("/{employee_id}/enroll-biometric/", response={200: dict, 400: dict, 401: dict, 403: dict}, auth=JWTAuth())
def enroll_biometric(request, employee_id: int, data: BiometricEnrollIn):
    """
    تسجيل بصمة الإصبع البيومترية للموظف عبر الهواتف الذكية (WebAuthn/TouchID/Android)
    أو أجهزة البصمة وقارئات USB المخصصة دون الحاجة لرفع صور (محمي بصلاحيات المدير).
    """
    _require_manager(request)
    employee = get_object_or_404(Employee, id=employee_id)
    try:
        biometric_payload = {
            "type": data.biometric_type,
            "credential_id": data.credential_id,
            "public_key": data.public_key,
            "device_info": data.device_info or "Biometric Hardware / Mobile",
            "enrolled_at": timezone.now().isoformat(),
            "template_data": data.template_data or {},
        }
        employee.fingerprint_vector = biometric_payload
        employee.save(update_fields=['fingerprint_vector'])

        type_names = {
            'webauthn': 'بصمة الهاتف الذكي / المستشعر المدمج (WebAuthn)',
            'hardware_scanner': 'قارئ البصمة المكتبي USB (Hardware Scanner)',
            'zkteco_terminal': 'جهاز بصمة الحضور والانصراف (ZKTeco Terminal)'
        }
        display_type = type_names.get(data.biometric_type, 'البصمة البيومترية')

        return 200, {
            "success": True,
            "message": f"تم تسجيل {display_type} للموظف {employee.name} بنجاح!",
            "employee_id": employee.id,
            "employee_name": employee.name,
            "biometric_type": data.biometric_type
        }
    except Exception as e:
        return 400, {"success": False, "detail": f"فشل تسجيل البصمة: {str(e)}"}
