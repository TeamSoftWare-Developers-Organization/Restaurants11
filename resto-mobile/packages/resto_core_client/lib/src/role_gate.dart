import 'errors.dart';
import 'models.dart';
import 'token_store.dart';

/// حارس موحّد للتحقق من الدور ومسح التوكنات فوراً عند عدم المطابقة.
class RoleGate {
  const RoleGate._();

  static Future<void> enforceDriver({
    required UserInfo user,
    required TokenStore tokenStore,
  }) async {
    if (!user.isDriver) {
      await tokenStore.clear();
      throw const RestoApiException(
        kind: RestoErrorKind.forbidden,
        statusCode: 403,
        message: 'هذا التطبيق مخصص لحسابات المناديب (DRIVER) فقط.',
      );
    }
  }

  static Future<void> enforceStaff({
    required UserInfo user,
    required TokenStore tokenStore,
  }) async {
    final role = user.role.toUpperCase();
    final allowed = role == 'MANAGER' || role == 'WAITER' || user.isSuperdev;
    if (!allowed) {
      await tokenStore.clear();
      throw const RestoApiException(
        kind: RestoErrorKind.forbidden,
        statusCode: 403,
        message: 'هذا التطبيق مخصص لحسابات المدير والنادل (MANAGER / WAITER) فقط.',
      );
    }
  }
}
