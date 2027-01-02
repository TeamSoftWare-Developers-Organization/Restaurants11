import 'dart:async';

import 'package:freerasp/freerasp.dart';

import 'logger.dart';
import 'rasp_guard.dart';

/// تنفيذ فعلي لخدمة حماية التطبيق وقت التشغيل عبر حزمة `freerasp` (`Talsec.instance`).
class FreeRaspService implements RaspSecurityService {
  FreeRaspService({SanitizedLogger? logger})
      : _logger = logger ?? const SanitizedLogger();

  final SanitizedLogger _logger;
  final _controller = StreamController<RaspThreat>.broadcast();
  bool _started = false;

  @override
  Stream<RaspThreat> get threatStream => _controller.stream;

  void _emit(RaspThreat threat) {
    if (!_controller.isClosed) {
      _controller.add(threat);
    }
  }

  @override
  Future<List<RaspThreat>> start(RaspPolicyConfig config) async {
    config.validateOrThrow();
    if (!config.enabled || _started) return const [];

    if (config.androidPackageName.trim().isEmpty ||
        config.signingCertHashesBase64.isEmpty) {
      _logger.warn(
        'FreeRaspService skipped: missing androidPackageName or signingCertHashesBase64 in non-prod build.',
      );
      return const [];
    }

    final callback = ThreatCallback(
      onPrivilegedAccess: () => _emit(RaspThreat.rootOrJailbreak),
      onDebug: () => _emit(RaspThreat.debugger),
      onSimulator: () => _emit(RaspThreat.emulatorOrSimulator),
      onHooks: () => _emit(RaspThreat.hookOrFrida),
      onAppIntegrity: () => _emit(RaspThreat.appTampered),
      onUnofficialStore: () => _emit(RaspThreat.unofficialStore),
      onDeviceBinding: () => _emit(RaspThreat.deviceBinding),
      onObfuscationIssues: () => _emit(RaspThreat.obfuscationIssues),
    );
    Talsec.instance.attachListener(callback);

    final talsecConfig = TalsecConfig(
      androidConfig: AndroidConfig(
        packageName: config.androidPackageName.trim(),
        certificateHashes: config.signingCertHashesBase64,
      ),
      iosConfig: (config.iosBundleId.trim().isNotEmpty &&
              config.iosTeamId.trim().isNotEmpty)
          ? IOSConfig(
              appBundleIds: [config.iosBundleId.trim()],
              appTeamId: config.iosTeamId.trim(),
            )
          : null,
      watcherMail: config.watcherEmail.trim(),
      isProd: config.isProduction,
    );

    await Talsec.instance.start(talsecConfig);
    _started = true;
    _logger.info('FreeRaspService started successfully.');
    return const [];
  }

  @override
  Future<void> stop() async {
    _started = false;
  }

  Future<void> dispose() async {
    await _controller.close();
  }
}
