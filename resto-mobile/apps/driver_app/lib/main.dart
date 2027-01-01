import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:resto_core_client/resto_core_client.dart';

import 'src/driver_api.dart';
import 'src/driver_controller.dart';
import 'src/push_service.dart';
import 'src/ui/home_screen.dart';
import 'src/ui/login_screen.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  ScreenSecurity.setSecure(true);

  final config = ApiConfig.fromEnvironment();
  final sslConfig = SslPinningConfig.fromEnvironment();
  final raspPolicy = RaspPolicyConfig.fromEnvironment();
  final tokenStore = SecureTokenStore();

  late final DriverController controller;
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
  controller = DriverController(
    api: GraphqlDriverApi(client),
    tokenStore: tokenStore,
    realtimeSource: PushNotificationService(),
  );
  threatGuard.start();
  controller.bootstrap();
  runApp(RestoDriverApp(controller: controller, threatGuard: threatGuard));
}

class RestoDriverApp extends StatelessWidget {
  const RestoDriverApp({
    super.key,
    required this.controller,
    required this.threatGuard,
  });

  final DriverController controller;
  final ThreatGuardController threatGuard;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'مندوب RestoERP',
      debugShowCheckedModeBanner: false,
      locale: const Locale('ar'),
      supportedLocales: const [Locale('ar')],
      localizationsDelegates: const [
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
      ],
      theme: ThemeData(
        colorSchemeSeed: Colors.teal,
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
              return HomeScreen(controller: controller);
            }
            return LoginScreen(controller: controller);
          },
        ),
      ),
    );
  }
}
