import 'package:flutter/material.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:resto_core_client/resto_core_client.dart';

class QrScanScreen extends StatefulWidget {
  const QrScanScreen({
    super.key,
    required this.orderId,
    required this.invoiceNumber,
    required this.onValidQrScanned,
  });

  final String orderId;
  final String invoiceNumber;
  final Future<bool> Function(String qrToken) onValidQrScanned;

  @override
  State<QrScanScreen> createState() => _QrScanScreenState();
}

class _QrScanScreenState extends State<QrScanScreen> {
  final QrScanDebouncer _debouncer = QrScanDebouncer();
  bool _submitting = false;
  String? _localMessage;

  Future<void> _handleBarcode(BarcodeCapture capture) async {
    if (_submitting) return;
    final raw = capture.barcodes
        .map((b) => b.rawValue ?? '')
        .firstWhere((v) => v.trim().isNotEmpty, orElse: () => '');
    if (raw.isEmpty || !_debouncer.shouldProcess(raw)) return;

    final parsed = Rqr1ParseResult.validate(raw);
    if (!parsed.isValid) {
      setState(() => _localMessage = parsed.errorMessage);
      return;
    }

    setState(() {
      _submitting = true;
      _localMessage = null;
    });

    final ok = await widget.onValidQrScanned(raw);
    if (!mounted) return;
    if (ok) {
      Navigator.of(context).pop(true);
    } else {
      setState(() {
        _submitting = false;
        _localMessage = 'تعذر تأكيد الرمز على الخادم. حاول مجدداً.';
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: Text('مسح QR الفاتورة ${widget.invoiceNumber}'),
      ),
      body: Column(
        children: [
          Expanded(
            child: MobileScanner(
              onDetect: _handleBarcode,
            ),
          ),
          Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const Text(
                  'وجّه الكاميرا نحو رمز الاستلام المطبوع على إيصال الطلب (RQR1).',
                  textAlign: TextAlign.center,
                ),
                if (_localMessage != null) ...[
                  const SizedBox(height: 8),
                  Text(
                    _localMessage!,
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.error,
                    ),
                  ),
                ],
                if (_submitting) ...[
                  const SizedBox(height: 8),
                  const Center(child: CircularProgressIndicator()),
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }
}
