import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:resto_core_client/resto_core_client.dart';

import 'src/staff_api.dart';
import 'src/staff_controller.dart';
import 'src/ui/staff_home_screen.dart';
import 'src/ui/staff_login_screen.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  ScreenSecurity.setSecure(true);

  final config = ApiConfig.fromEnvironment();
  final sslConfig = SslPinningConfig.fromEnvironment();
  final raspPolicy = RaspPolicyConfig.fromEnvironment();
  final tokenStore = SecureTokenStore();

  late final StaffController controller;
  final threatGuard = ThreatGuardController(
    service: raspPolicy.enabled ? FreeRaspService() : NoopRaspSecurityService(),
    policy: raspPolicy,
    onCriticalThreat: (_) => controller.logout(),
  );
  final client = RestoGraphqlClient(
    config: config,
    tokenStore: tokenStore,
    sslPinningConfig: sslConfig,
    onSessionExpired: () => controller.logout(),
  );
  controller = StaffController(
    api: GraphqlStaffApi(client),
    tokenStore: tokenStore,
    threatGuard: threatGuard,
  );
  threatGuard.start();

  runApp(RestoStaffApp(controller: controller, threatGuard: threatGuard));
}

class RestoStaffApp extends StatelessWidget {
  const RestoStaffApp({
    super.key,
    required this.controller,
    required this.threatGuard,
  });

  final StaffController controller;
  final ThreatGuardController threatGuard;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'إدارة RestoERP',
      debugShowCheckedModeBanner: false,
      locale: const Locale('ar'),
      supportedLocales: const [Locale('ar')],
      localizationsDelegates: const [
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
      ],
      theme: ThemeData(
        colorSchemeSeed: Colors.indigo,
        useMaterial3: true,
      ),
      home: Directionality(
        textDirection: TextDirection.rtl,
        child: ListenableBuilder(
          listenable: Listenable.merge([controller, threatGuard]),
          builder: (context, _) {
            if (threatGuard.isLocked) {
              return Scaffold(
                body: Center(
                  child: Padding(
                    padding: const EdgeInsets.all(24),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        const Icon(Icons.security, size: 64, color: Colors.red),
                        const SizedBox(height: 16),
                        const Text(
                          'تم قفل التطبيق لأسباب أمنية',
                          style: TextStyle(fontSize: 20, fontWeight: FontWeight.bold),
                        ),
                        const SizedBox(height: 8),
                        Text(
                          threatGuard.lockReason ?? 'تم رصد بيئة تشغيل غير آمنة.',
                          textAlign: TextAlign.center,
                        ),
                      ],
                    ),
                  ),
                ),
              );
            }
            if (controller.isAuthenticated) {
              return StaffHomeScreen(controller: controller);
            }
            return StaffLoginScreen(controller: controller);
          },
        ),
      ),
    );
  }
}
