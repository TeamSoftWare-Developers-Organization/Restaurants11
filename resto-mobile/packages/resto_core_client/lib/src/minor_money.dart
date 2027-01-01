/// تنسيق المبالغ المالية بالوحدات الصغرى (`int`) فقط دون أي حسابات `double`.
String formatMinorUnits(
  int amountMinor, {
  String currencyCode = 'د.ل',
  int fractionDigits = 2,
  bool showSign = false,
}) {
  final isNegative = amountMinor < 0;
  final absValue = amountMinor.abs();

  var divisor = 1;
  for (var i = 0; i < fractionDigits; i++) {
    divisor *= 10;
  }

  final whole = absValue ~/ divisor;
  final frac = absValue % divisor;
  final wholeGrouped = _groupThousands(whole.toString());

  final sign = isNegative
      ? '-'
      : (showSign && amountMinor > 0 ? '+' : '');

  if (fractionDigits == 0) {
    return '$sign$wholeGrouped $currencyCode';
  }
  final fracStr = frac.toString().padLeft(fractionDigits, '0');
  return '$sign$wholeGrouped.$fracStr $currencyCode';
}

String _groupThousands(String digits) {
  if (digits.length <= 3) return digits;
  final buffer = StringBuffer();
  for (var i = 0; i < digits.length; i++) {
    final posFromRight = digits.length - i;
    buffer.write(digits[i]);
    if (posFromRight > 1 && posFromRight % 3 == 1) {
      buffer.write(',');
    }
  }
  return buffer.toString();
}
