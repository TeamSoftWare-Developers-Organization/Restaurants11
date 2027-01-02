import 'package:flutter/material.dart';
import 'package:resto_core_client/resto_core_client.dart';
import 'package:url_launcher/url_launcher.dart';

import '../driver_controller.dart';
import 'qr_scan_screen.dart';

class HomeScreen extends StatefulWidget {
  const HomeScreen({super.key, required this.controller});

  final DriverController controller;

  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> with WidgetsBindingObserver {
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) {
      widget.controller.refreshAll();
    }
  }

  Future<void> _openMap(ActiveDelivery order) async {
    if (!order.hasMapCoordinates) return;
    final lat = order.customerLat!.trim();
    final lng = order.customerLng!.trim();
    final geoUri = Uri.parse('geo:$lat,$lng?q=$lat,$lng');
    if (await canLaunchUrl(geoUri)) {
      final launched = await launchUrl(
        geoUri,
        mode: LaunchMode.externalApplication,
      );
      if (launched) return;
    }
    final fallbackUri = Uri.parse(
      'https://www.google.com/maps/search/?api=1&query=$lat,$lng',
    );
    await launchUrl(fallbackUri, mode: LaunchMode.externalApplication);
  }

  Future<void> _dialPhone(String phone) async {
    final uri = Uri.parse('tel:${phone.trim()}');
    await launchUrl(uri);
  }

  @override
  Widget build(BuildContext context) {
    return DefaultTabController(
      length: 3,
      child: Scaffold(
        appBar: AppBar(
          title: const Text('لوحة المندوب'),
          actions: [
            IconButton(
              tooltip: 'تحديث',
              icon: const Icon(Icons.refresh),
              onPressed: widget.controller.refreshAll,
            ),
            IconButton(
              tooltip: 'تسجيل الخروج',
              icon: const Icon(Icons.logout),
              onPressed: widget.controller.logout,
            ),
          ],
          bottom: const TabBar(
            tabs: [
              Tab(text: 'المتاحة'),
              Tab(text: 'النشطة'),
              Tab(text: 'العهدة'),
            ],
          ),
        ),
        body: ListenableBuilder(
          listenable: widget.controller,
          builder: (context, _) {
            return Column(
              children: [
                if (widget.controller.lastError != null)
                  MaterialBanner(
                    content: Text(widget.controller.lastError!),
                    actions: [
                      TextButton(
                        onPressed: widget.controller.clearMessages,
                        child: const Text('إغلاق'),
                      ),
                    ],
                  ),
                if (widget.controller.lastNotice != null)
                  MaterialBanner(
                    content: Text(widget.controller.lastNotice!),
                    actions: [
                      TextButton(
                        onPressed: widget.controller.clearMessages,
                        child: const Text('حسناً'),
                      ),
                    ],
                  ),
                Expanded(
                  child: TabBarView(
                    children: [
                      _buildAvailableTab(context),
                      _buildActiveTab(context),
                      _buildCustodyTab(context),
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

  Widget _buildAvailableTab(BuildContext context) {
    final items = widget.controller.availableDispatches;
    return RefreshIndicator(
      onRefresh: widget.controller.refreshAll,
      child: items.isEmpty
          ? ListView(
              children: const [
                SizedBox(height: 120),
                Center(child: Text('لا توجد طلبات متاحة حالياً.')),
              ],
            )
          : ListView.builder(
              padding: const EdgeInsets.all(12),
              itemCount: items.length,
              itemBuilder: (context, i) {
                final d = items[i];
                return Card(
                  child: Padding(
                    padding: const EdgeInsets.all(16),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          '${d.branchName} — ${d.areaLabel}',
                          style: Theme.of(context).textTheme.titleMedium,
                        ),
                        const SizedBox(height: 8),
                        Text('رسوم التوصيل: ${formatMinorUnits(d.deliveryFeeMinor)}'),
                        Text('طريقة الدفع: ${d.paymentMode == 'COD' ? 'نقداً عند التسليم' : 'مدفوع مسبقاً'}'),
                        if (d.estimatedDistanceM != null)
                          Text('المسافة التقريبية: ${d.estimatedDistanceM} م'),
                        const SizedBox(height: 12),
                        FilledButton.icon(
                          onPressed: widget.controller.isLoading
                              ? null
                              : () => widget.controller.claimOrder(d.orderId),
                          icon: const Icon(Icons.check_circle_outline),
                          label: const Text('قبول الطلب'),
                        ),
                      ],
                    ),
                  ),
                );
              },
            ),
    );
  }

  Widget _buildActiveTab(BuildContext context) {
    final items = widget.controller.activeDeliveries;
    return RefreshIndicator(
      onRefresh: widget.controller.refreshAll,
      child: items.isEmpty
          ? ListView(
              children: const [
                SizedBox(height: 120),
                Center(child: Text('لا توجد طلبات نشطة حالياً.')),
              ],
            )
          : ListView.builder(
              padding: const EdgeInsets.all(12),
              itemCount: items.length,
              itemBuilder: (context, i) {
                final order = items[i];
                return Card(
                  child: Padding(
                    padding: const EdgeInsets.all(16),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          'فاتورة: ${order.invoiceNumber}',
                          style: Theme.of(context).textTheme.titleMedium,
                        ),
                        const SizedBox(height: 4),
                        Text(
                          order.isLocked
                              ? 'الحالة: بانتظار مسح رمز الاستلام (QR)'
                              : 'الحالة: قيد التوصيل',
                        ),
                        const SizedBox(height: 8),
                        Text('الإجمالي: ${formatMinorUnits(order.orderTotalMinor)}'),
                        if (order.customerName != null)
                          Text('الزبون: ${order.customerName}'),
                        if (order.customerPhone != null)
                          TextButton.icon(
                            onPressed: () => _dialPhone(order.customerPhone!),
                            icon: const Icon(Icons.phone),
                            label: Text(order.customerPhone!),
                          ),
                        if (order.isOutForDelivery) ...[
                          if (order.customerAddressFull != null)
                            Text('العنوان: ${order.customerAddressFull}'),
                          const SizedBox(height: 8),
                          Wrap(
                            spacing: 8,
                            runSpacing: 8,
                            children: [
                              if (order.hasMapCoordinates)
                                OutlinedButton.icon(
                                  onPressed: () => _openMap(order),
                                  icon: const Icon(Icons.map),
                                  label: const Text('فتح في الخرائط'),
                                ),
                              FilledButton.icon(
                                onPressed: widget.controller.isLoading
                                    ? null
                                    : () => widget.controller.completeOrder(
                                          orderId: order.orderId,
                                        ),
                                icon: const Icon(Icons.task_alt),
                                label: const Text('تم التسليم'),
                              ),
                            ],
                          ),
                        ] else if (order.isLocked) ...[
                          const SizedBox(height: 8),
                          FilledButton.icon(
                            onPressed: () {
                              Navigator.of(context).push(
                                MaterialPageRoute<void>(
                                  builder: (_) => QrScanScreen(
                                    orderId: order.orderId,
                                    invoiceNumber: order.invoiceNumber,
                                    onValidQrScanned: (qr) =>
                                        widget.controller.scanPickupQr(
                                      orderId: order.orderId,
                                      rawQrToken: qr,
                                    ),
                                  ),
                                ),
                              );
                            },
                            icon: const Icon(Icons.qr_code_scanner),
                            label: const Text('مسح رمز الاستلام QR'),
                          ),
                        ],
                      ],
                    ),
                  ),
                );
              },
            ),
    );
  }

  Widget _buildCustodyTab(BuildContext context) {
    final custody = widget.controller.custodyItems;
    final settlements = widget.controller.settlements;
    return RefreshIndicator(
      onRefresh: widget.controller.refreshAll,
      child: ListView(
        padding: const EdgeInsets.all(12),
        children: [
          Text(
            'عناصر العهدة (للقراءة فقط)',
            style: Theme.of(context).textTheme.titleMedium,
          ),
          const SizedBox(height: 8),
          if (custody.isEmpty)
            const Card(
              child: Padding(
                padding: EdgeInsets.all(16),
                child: Text('لا توجد عناصر عهدة مسجلة.'),
              ),
            )
          else
            ...custody.map(
              (c) => Card(
                child: ListTile(
                  title: Text('حالة العهدة: ${c.status} (${c.paymentMode})'),
                  subtitle: Text(
                    'المبلغ المتوقع تسليمه: ${formatMinorUnits(c.expectedCashHandoverMinor)}\n'
                    'العمولة: ${formatMinorUnits(c.commissionEarnedMinor)}',
                  ),
                ),
              ),
            ),
          const SizedBox(height: 16),
          Text(
            'التسويات المالية (للقراءة فقط)',
            style: Theme.of(context).textTheme.titleMedium,
          ),
          const SizedBox(height: 8),
          if (settlements.isEmpty)
            const Card(
              child: Padding(
                padding: EdgeInsets.all(16),
                child: Text('لا توجد تسويات سابقة.'),
              ),
            )
          else
            ...settlements.map(
              (s) => Card(
                child: ListTile(
                  title: Text('إيصال: ${s.treasuryReceiptNo}'),
                  subtitle: Text(
                    'عدد الطلبات: ${s.itemCount} — المستلم: ${formatMinorUnits(s.actualCashReceivedMinor)}\n'
                    'العمولة: ${formatMinorUnits(s.totalCommissionMinor)} — الفرق: ${formatMinorUnits(s.varianceMinor, showSign: true)}',
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}
