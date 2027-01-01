import 'package:flutter/material.dart';
import 'package:resto_core_client/resto_core_client.dart';

import '../staff_controller.dart';

class StaffHomeScreen extends StatelessWidget {
  const StaffHomeScreen({super.key, required this.controller});

  final StaffController controller;

  @override
  Widget build(BuildContext context) {
    final isManager = controller.isManager;
    final tabs = isManager
        ? const [Tab(text: 'الاشتراك'), Tab(text: 'التوصيل والعهدة'), Tab(text: 'الولاء والتدقيق')]
        : const [Tab(text: 'الصالة'), Tab(text: 'الولاء')];

    return DefaultTabController(
      length: tabs.length,
      child: Scaffold(
        appBar: AppBar(
          title: Text(isManager ? 'لوحة المدير' : 'لوحة النادل'),
          actions: [
            IconButton(
              icon: const Icon(Icons.refresh),
              onPressed: controller.refreshAll,
            ),
            IconButton(
              icon: const Icon(Icons.logout),
              onPressed: controller.logout,
            ),
          ],
          bottom: TabBar(tabs: tabs),
        ),
        body: ListenableBuilder(
          listenable: controller,
          builder: (context, _) {
            final sub = controller.subscriptionStatus;
            return Column(
              children: [
                if (sub != null && !sub.isWriteAllowed)
                  MaterialBanner(
                    content: const Text(
                      'الاشتراك موقوف (وضع القراءة فقط) — يرجى إرسال إثبات حوالة بنكية للتجديد.',
                    ),
                    actions: [
                      TextButton(
                        onPressed: controller.clearMessages,
                        child: const Text('حسناً'),
                      ),
                    ],
                  ),
                if (controller.lastError != null)
                  MaterialBanner(
                    content: Text(controller.lastError!),
                    actions: [
                      TextButton(
                        onPressed: controller.clearMessages,
                        child: const Text('إغلاق'),
                      ),
                    ],
                  ),
                if (controller.lastNotice != null)
                  MaterialBanner(
                    content: Text(controller.lastNotice!),
                    actions: [
                      TextButton(
                        onPressed: controller.clearMessages,
                        child: const Text('حسناً'),
                      ),
                    ],
                  ),
                Expanded(
                  child: TabBarView(
                    children: isManager
                        ? [
                            _buildSubscriptionTab(),
                            _buildDeliveryCustodyTab(),
                            _buildLoyaltyAuditTab(),
                          ]
                        : [
                            _buildWaiterFloorTab(),
                            _buildLoyaltyReadOnlyTab(),
                          ],
                  ),
                ),
              ],
            );
          },
        ),
      ),
    );
  }

  Widget _buildSubscriptionTab() {
    final sub = controller.subscriptionStatus;
    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        Card(
          child: ListTile(
            title: Text('حالة الاشتراك: ${sub?.status ?? '-'}'),
            subtitle: Text(
              'الباقة: ${sub?.planCode ?? '-'} — الكتابة متاحة: ${controller.isWriteAllowed ? 'نعم' : 'لا'}',
            ),
          ),
        ),
        const SizedBox(height: 12),
        const Text('الباقات المتاحة:'),
        ...controller.plans.map(
          (p) => Card(
            child: ListTile(
              title: Text('${p.nameAr} (${p.code})'),
              subtitle: Text('${p.priceLyd} د.ل / ${p.billingCycleDays} يوماً'),
            ),
          ),
        ),
        const SizedBox(height: 12),
        const Text('طلبات الحوالات البنكية الأخيرة:'),
        ...controller.payments.map(
          (pay) => Card(
            child: ListTile(
              title: Text('${pay.planCode} — ${pay.amountLyd} د.ل'),
              subtitle: Text('الحالة: ${pay.status} — المرجع: ${pay.transferReference ?? '-'}'),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildDeliveryCustodyTab() {
    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        Text('السائقون (${controller.drivers.length}):'),
        ...controller.drivers.map(
          (d) => Card(
            child: ListTile(
              title: Text(d.fullName),
              subtitle: Text('${d.vehicleType} — ${d.phoneNormalized} — نشط: ${d.isActive ? 'نعم' : 'لا'}'),
            ),
          ),
        ),
        const SizedBox(height: 12),
        Text('عناصر العهدة (${controller.custodyItems.length}):'),
        ...controller.custodyItems.map(
          (c) => Card(
            child: ListTile(
              title: Text('${c.status} (${c.paymentMode})'),
              subtitle: Text(
                'المتوقع تسليمه: ${formatMinorUnits(c.expectedCashHandoverMinor)} — '
                'العمولة: ${formatMinorUnits(c.commissionEarnedMinor)}',
              ),
            ),
          ),
        ),
        const SizedBox(height: 12),
        Text('التسويات (${controller.settlements.length}):'),
        ...controller.settlements.map(
          (s) => Card(
            child: ListTile(
              title: Text('إيصال: ${s.treasuryReceiptNo}'),
              subtitle: Text(
                'المستلم: ${formatMinorUnits(s.actualCashReceivedMinor)} — '
                'الفرق: ${formatMinorUnits(s.varianceMinor, showSign: true)}',
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildLoyaltyAuditTab() {
    final prog = controller.loyaltyProgram;
    final audit = controller.auditStatus;
    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        Card(
          child: ListTile(
            title: const Text('سجل التدقيق التشفيري (Audit Hash Chain)'),
            subtitle: Text(
              audit == null
                  ? 'غير محمّل'
                  : 'الحالة: ${audit.valid ? 'سليم' : 'تم رصد خلل'} — عدد السجلات المفحوصة: ${audit.checkedCount}',
            ),
          ),
        ),
        const SizedBox(height: 12),
        Card(
          child: ListTile(
            title: const Text('برنامج الولاء'),
            subtitle: Text(
              prog == null
                  ? 'غير مفعّل'
                  : 'نشط: ${prog.isActive ? 'نعم' : 'لا'} — نقاط/عملة: ${prog.pointsPerCurrencyUnit}',
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildWaiterFloorTab() {
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: Card(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                const Icon(Icons.table_restaurant, size: 48),
                const SizedBox(height: 12),
                Text(
                  controller.diningFloor.statusMessageAr,
                  textAlign: TextAlign.center,
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildLoyaltyReadOnlyTab() {
    final prog = controller.loyaltyProgram;
    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        Card(
          child: ListTile(
            title: const Text('برنامج الولاء (للقراءة فقط)'),
            subtitle: Text(
              prog == null
                  ? 'غير مفعّل حالياً'
                  : 'نشط: ${prog.isActive ? 'نعم' : 'لا'} — نقاط/عملة: ${prog.pointsPerCurrencyUnit}',
            ),
          ),
        ),
      ],
    );
  }
}
