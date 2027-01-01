/// واجهة مجردة لخدمة الصالة والطاولات (جاهزة للربط بخدمة `KitchenStreamService gRPC` لاحقاً).
/// لا تفترض أو تستدعي أي طفرة GraphQL غير موجودة في `resto-cloud`.
abstract class DiningFloorRepository {
  bool get isBackendConnected;
  String get statusMessageAr;
}

class UnlinkedDiningFloorRepository implements DiningFloorRepository {
  const UnlinkedDiningFloorRepository();

  @override
  bool get isBackendConnected => false;

  @override
  String get statusMessageAr =>
      'جاهز للربط بخدمة الطاولات وطلبات الصالة (KitchenStreamService gRPC) في السحابة أو خادم المطعم.';
}
