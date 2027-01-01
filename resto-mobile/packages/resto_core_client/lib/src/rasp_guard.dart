import 'dart:async';

import 'package:flutter/foundation.dart';

import 'logger.dart';

enum RaspThreat {
  rootOrJailbreak,
  debugger,
  emulatorOrSimulator,
  hookOrFrida,
  appTampered,
  unofficialStore,
  deviceBinding,
  obfuscationIssues,
}

/// سياسة حماية التطبيق وقت التشغيل (freeRASP / Talsec).
/// ملاحظة: في السوق الليبي يُوزَّع الـ APK مباشرةً أحياناً، لذلك يكون
/// `RASP_ALLOW_SIDELOAD = true` افتراضياً مع إبقاء كشف Root/Frida/Tamper مفعلاً في release.
class RaspPolicyConfig {
  const RaspPolicyConfig({
    required this.enabled,
    required this.isProduction,
    this.androidPackageName = '',
    this.signingCertHashesBase64 = const [],
    this.watcherEmail = '',
    this.iosTeamId = '',
    this.iosBundleId = '',
    this.allowSideload = true,
    this.allowSimulator = false,
  });

  final bool enabled;
  final bool isProduction;
  final String androidPackageName;
  final List<String> signingCertHashesBase64;
  final String watcherEmail;
  final String iosTeamId;
  final String iosBundleId;
  final bool allowSideload;
  final bool allowSimulator;

  factory RaspPolicyConfig.fromEnvironment() {
    const appEnv = String.fromEnvironment('APP_ENV', defaultValue: 'dev');
    final isProd = appEnv.toLowerCase() == 'prod';
    const enabledRaw = String.fromEnvironment('RASP_ENABLED', defaultValue: '');
    final enabled = enabledRaw.isEmpty
        ? (kReleaseMode || isProd)
        : enabledRaw.toLowerCase() == 'true';
    const pkg = String.fromEnvironment('RASP_ANDROID_PACKAGE_NAME', defaultValue: '');
    const hashesRaw = String.fromEnvironment('RASP_SIGNING_CERT_HASHES', defaultValue: '');
    const email = String.fromEnvironment('RASP_WATCHER_EMAIL', defaultValue: '');
    const iosTeam = String.fromEnvironment('RASP_IOS_TEAM_ID', defaultValue: '');
    const iosBundle = String.fromEnvironment('RASP_IOS_BUNDLE_ID', defaultValue: '');
    const allowSideload = bool.fromEnvironment('RASP_ALLOW_SIDELOAD', defaultValue: true);
    const allowSimRaw = String.fromEnvironment('RASP_ALLOW_SIMULATOR', defaultValue: '');
    final allowSimulator = allowSimRaw.isEmpty
        ? !isProd
        : allowSimRaw.toLowerCase() == 'true';

    return RaspPolicyConfig(
      enabled: enabled,
      isProduction: isProd,
      androidPackageName: pkg.trim(),
      signingCertHashesBase64: hashesRaw
          .split(',')
          .map((e) => e.trim())
          .where((e) => e.isNotEmpty)
          .toList(),
      watcherEmail: email.trim(),
      iosTeamId: iosTeam.trim(),
      iosBundleId: iosBundle.trim(),
      allowSideload: allowSideload,
      allowSimulator: allowSimulator,
    );
  }

  /// Fail-Closed في وضع الإنتاج عند غياب اسم الحزمة أو بصمة شهادة التوقيع.
  void validateOrThrow() {
    if (!enabled || !isProduction) return;
    if (androidPackageName.trim().isEmpty) {
      throw StateError('RASP_ANDROID_PACKAGE_NAME مطلوب في وضع الإنتاج.');
    }
    if (signingCertHashesBase64.isEmpty) {
      throw StateError('RASP_SIGNING_CERT_HASHES مطلوب في وضع الإنتاج.');
    }
  }

  bool isCriticalThreat(RaspThreat threat) {
    switch (threat) {
      case RaspThreat.hookOrFrida:
      case RaspThreat.appTampered:
      case RaspThreat.debugger:
      case RaspThreat.rootOrJailbreak:
        return true;
      case RaspThreat.emulatorOrSimulator:
        return !allowSimulator;
      case RaspThreat.unofficialStore:
        return !allowSideload;
      case RaspThreat.deviceBinding:
      case RaspThreat.obfuscationIssues:
        return false;
    }
  }
}

abstract class RaspSecurityService {
  Stream<RaspThreat> get threatStream;
  Future<List<RaspThreat>> start(RaspPolicyConfig config);
  Future<void> stop();
}

/// تنفيذ آمن للاختبارات وبيئة التطوير بدون اعتماديات Native.
class NoopRaspSecurityService implements RaspSecurityService {
  final _controller = StreamController<RaspThreat>.broadcast();

  @override
  Stream<RaspThreat> get threatStream => _controller.stream;

  void emitForTest(RaspThreat threat) => _controller.add(threat);

  @override
  Future<List<RaspThreat>> start(RaspPolicyConfig config) async {
    config.validateOrThrow();
    return const [];
  }

  @override
  Future<void> stop() async {}

  Future<void> dispose() async {
    await _controller.close();
  }
}

/// متحكم مركزي يربط نتائج freeRASP بإيقاف العمليات الحساسة ومسح الجلسة فوراً.
class ThreatGuardController extends ChangeNotifier {
  ThreatGuardController({
    required RaspSecurityService service,
    required RaspPolicyConfig policy,
    SanitizedLogger? logger,
    this.onCriticalThreat,
  }) : _service = service,
       _policy = policy,
       _logger = logger ?? const SanitizedLogger();

  final RaspSecurityService _service;
  final RaspPolicyConfig _policy;
  final SanitizedLogger _logger;
  final Future<void> Function(RaspThreat threat)? onCriticalThreat;

  StreamSubscription<RaspThreat>? _sub;
  final List<RaspThreat> _detected = [];
  bool _isLocked = false;
  String? _lockReason;

  List<RaspThreat> get detectedThreats => List.unmodifiable(_detected);
  bool get isLocked => _isLocked;
  String? get lockReason => _lockReason;

  Future<void> start() async {
    if (!_policy.enabled) {
      _logger.info('RASP policy disabled for current build environment.');
      return;
    }
    _policy.validateOrThrow();
    await _sub?.cancel();
    _sub = _service.threatStream.listen((threat) {
      unawaited(_handleThreat(threat));
    });
    final initial = await _service.start(_policy);
    for (final threat in initial) {
      await _handleThreat(threat);
    }
  }

  Future<void> _handleThreat(RaspThreat threat) async {
    if (!_detected.contains(threat)) {
      _detected.add(threat);
    }
    if (_policy.isCriticalThreat(threat)) {
      _isLocked = true;
      _lockReason = _arabicReasonFor(threat);
      _logger.warn('Critical runtime security threat detected: ${threat.name}');
      if (onCriticalThreat != null) {
        await onCriticalThreat!(threat);
      }
      notifyListeners();
    } else {
      _logger.info('Non-blocking RASP signal observed: ${threat.name}');
      notifyListeners();
    }
  }

  /// يُستدعى قبل أي طفرة مالية أو حساسة لمنع تنفيذها على جهاز مخترق.
  void ensureOperationAllowed() {
    if (_isLocked) {
      throw StateError(
        _lockReason ?? 'تم إيقاف العمليات الحساسة لأسباب أمنية على هذا الجهاز.',
      );
    }
  }

  String _arabicReasonFor(RaspThreat threat) {
    switch (threat) {
      case RaspThreat.rootOrJailbreak:
        return 'تم رصد صلاحيات Root/Jailbreak على الجهاز. تم قفل العمليات الحساسة.';
      case RaspThreat.hookOrFrida:
        return 'تم رصد أداة حقن أو تعديل ديناميكي (Frida/Hook). تم قفل التطبيق.';
      case RaspThreat.appTampered:
        return 'تم رصد تلاعب في توقيع التطبيق أو إعادة تحزيمه.';
      case RaspThreat.debugger:
        return 'تم رصد مُنقّح (Debugger) متصل بالتطبيق.';
      case RaspThreat.emulatorOrSimulator:
        return 'غير مسموح بتشغيل التطبيق في بيئة محاكاة في وضع الإنتاج.';
      case RaspThreat.unofficialStore:
        return 'التطبيق مثبّت من مصدر غير معتمد.';
      case RaspThreat.deviceBinding:
      case RaspThreat.obfuscationIssues:
        return 'تحذير أمني في بيئة تشغيل التطبيق.';
    }
  }

  @override
  void dispose() {
    _sub?.cancel();
    super.dispose();
  }
}
