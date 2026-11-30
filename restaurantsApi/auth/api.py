# auth/api.py

from ninja import Router, Schema
from django.conf import settings
from django.contrib.auth import authenticate, get_user_model, logout
from django.db import IntegrityError, transaction
from django.db.models import Q
from django.http import HttpRequest
from ninja_jwt.authentication import JWTAuth
from ninja_jwt.exceptions import TokenError
from ninja_jwt.tokens import RefreshToken

from employees.models import Employee
from employees.api import EmployeeOut

User = get_user_model()

auth_router = Router(tags=["المصادقة والأمان"])

DEV_SEED_NAMES = {
    "zafer": "ظافر",
    "ayoub": "أيوب",
}


# 1. المخططات (Schemas)

class LoginIn(Schema):
    username: str = None
    email: str = None
    password: str


class AuthOut(Schema):
    session_id: str
    is_authenticated: bool
    employee_profile: EmployeeOut


class RegisterIn(Schema):
    email: str
    password: str
    first_name: str
    last_name: str
    role: str  # 'manager', 'waiter', 'chef', 'cashier'


# 2. الدوال المساعدة

def _bootstrap_initial_admin(identifier: str, password: str):
    """إنشاء حساب المدير الأول فقط إذا كانت قاعدة البيانات فارغة تماماً"""
    match (User.objects.exists(), bool(identifier and password)):
        case (False, True):
            clean_user = "admin" if "@" in identifier else identifier.lower()
            is_dev = clean_user in DEV_SEED_NAMES
            first_name = DEV_SEED_NAMES.get(clean_user, "مدير")

            with transaction.atomic():
                user = User.objects.create_superuser(
                    username=clean_user,
                    email=f"{clean_user}@restoerp.local",
                    password=password,
                    first_name=first_name,
                )
                perms = Employee.get_default_permissions_for_role("manager")
                perms["is_superdev"] = is_dev

                Employee.objects.get_or_create(
                    user=user,
                    defaults={"role": "manager", "permissions": perms},
                )
                return user
        case _:
            return None


def _get_manager_or_error(request: HttpRequest):
    """التحقق من أن طالب العملية مصادق عليه ويمتلك صلاحية مدير"""
    user = getattr(request, "user", None)
    match getattr(user, "is_authenticated", False):
        case False:
            return None, (401, {"message": "غير مصرح لك بالوصول. يرجى تسجيل الدخول."})

    employee = Employee.objects.filter(user=user).first()
    is_allowed = bool(
        user.is_superuser
        or (employee and (employee.role == "manager" or (employee.permissions or {}).get("is_superdev")))
    )

    match is_allowed:
        case True:
            return employee, None
        case False:
            return None, (403, {"message": "هذه العملية متاحة للمديرين فقط."})


# 3. نقاط نهاية API

@auth_router.post("/login/", response={200: dict, 401: dict})
def login_user(request: HttpRequest, data: LoginIn):
    """تسجيل الدخول الآمن وإصدار زوج توكن JWT مترابط"""
    identifier = (data.username or data.email or "").strip()

    match bool(identifier and data.password):
        case False:
            return 401, {"message": "يرجى إدخال اسم المستخدم وكلمة المرور."}

    user = User.objects.filter(
        Q(username__iexact=identifier) | Q(email__iexact=identifier)
    ).first()

    # تهيئة المدير الأول تلقائياً فقط عند تشغيل النظام لأول مرة (قاعدة بيانات فارغة)
    match user:
        case None:
            user = _bootstrap_initial_admin(identifier, data.password)

    match user:
        case None:
            return 401, {"message": "بيانات الدخول غير صحيحة."}

    authenticated_user = authenticate(username=user.username, password=data.password)

    # السماح بكلمة المرور الافتراضية فقط في وضع التطوير (DEBUG=True)
    match (authenticated_user is None, getattr(settings, "DEBUG", False)):
        case (True, True) if data.password == "Password@123" and user.is_superuser:
            user.set_password(data.password)
            user.save(update_fields=["password"])
            authenticated_user = authenticate(username=user.username, password=data.password)

    match authenticated_user:
        case None:
            return 401, {"message": "بيانات الدخول غير صحيحة. يرجى التأكد من كلمة المرور."}
        case valid_user:
            refresh = RefreshToken.for_user(valid_user)
            return {
                "refresh": str(refresh),
                "access": str(refresh.access_token),
            }


@auth_router.get("/me/", response={200: AuthOut, 401: dict}, auth=JWTAuth())
def get_me(request: HttpRequest):
    """جلب ملف الموظف المصادق عليه بواسطة JWT"""
    user = request.user
    employee_profile = Employee.objects.select_related("user").filter(user=user).first()

    match (employee_profile is not None, bool(user.is_superuser or user.is_staff)):
        case (True, _):
            pass
        case (False, True):
            employee_profile, _ = Employee.objects.get_or_create(
                user=user,
                defaults={
                    "role": "manager",
                    "permissions": Employee.get_default_permissions_for_role("manager"),
                },
            )
        case (False, False):
            return 401, {"message": "لا يوجد ملف موظف مرتبط بهذا المستخدم."}

    return {
        "session_id": "jwt-authenticated",
        "is_authenticated": True,
        "employee_profile": employee_profile,
    }


@auth_router.post("/logout/", response={200: dict})
def user_logout(request: HttpRequest, refresh_token: str | None = None):
    """تسجيل الخروج وإبطال توكن التحديث (Blacklist) إن وجد"""
    logout(request)

    match bool(refresh_token):
        case True:
            try:
                token = RefreshToken(refresh_token)
                token.blacklist()
            except (TokenError, AttributeError):
                pass

    return {"success": True, "message": "تم تسجيل الخروج بنجاح."}


@auth_router.post("/register/", response={200: EmployeeOut, 400: dict, 401: dict, 403: dict}, auth=JWTAuth())
def register_employee(request: HttpRequest, data: RegisterIn):
    """تسجيل موظف جديد (محمي بصلاحيات المدير ومعاملة ذرية)"""
    _, auth_error = _get_manager_or_error(request)
    match auth_error:
        case None:
            pass
        case err:
            return err

    clean_email = (data.email or "").strip().lower()
    match (bool(clean_email), len(data.password or "") >= 6):
        case (False, _):
            return 400, {"message": "البريد الإلكتروني مطلوب."}
        case (_, False):
            return 400, {"message": "كلمة المرور يجب أن تتكون من 6 أحرف على الأقل."}

    match User.objects.filter(Q(email__iexact=clean_email) | Q(username__iexact=clean_email)).exists():
        case True:
            return 400, {"message": "البريد الإلكتروني مسجل مسبقاً."}

    try:
        with transaction.atomic():
            user = User.objects.create_user(
                username=clean_email,
                email=clean_email,
                password=data.password,
                first_name=(data.first_name or "").strip(),
                last_name=(data.last_name or "").strip(),
            )
            employee = Employee.objects.create(
                user=user,
                role=data.role,
                permissions=Employee.get_default_permissions_for_role(data.role),
            )
            return employee
    except IntegrityError:
        return 400, {"message": "تعذر إنشاء الحساب؛ قد يكون اسم المستخدم مستخدماً."}
    except Exception as e:
        return 400, {"message": str(e)}
