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
  final config = ApiConfig.fromEnvironment();
  final tokenStore = SecureTokenStore();
  late final DriverController controller;
  final client = RestoGraphqlClient(
    config: config,
    tokenStore: tokenStore,
    onSessionExpired: () => controller.logout(),
  );
  controller = DriverController(
    api: GraphqlDriverApi(client),
    tokenStore: tokenStore,
    realtimeSource: PushNotificationService(),
  );
  controller.bootstrap();
  runApp(RestoDriverApp(controller: controller));
}

class RestoDriverApp extends StatelessWidget {
  const RestoDriverApp({super.key, required this.controller});

  final DriverController controller;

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
          listenable: controller,
          builder: (context, _) {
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
