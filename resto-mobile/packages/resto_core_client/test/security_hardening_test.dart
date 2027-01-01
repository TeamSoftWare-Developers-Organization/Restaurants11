import 'dart:convert';

import 'package:crypto/crypto.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:resto_core_client/resto_core_client.dart';

void main() {
  group('SslPinningConfig & verifyCertificatePin', () {
    final sampleDer = utf8.encode('fake-x509-certificate-der-bytes');
    final samplePinHex = sha256.convert(sampleDer).toString();
    final backupDer = utf8.encode('fake-backup-certificate-der-bytes');
    final backupPinB64 = base64Encode(sha256.convert(backupDer).bytes);

    test('fails closed in prod when host missing or only one pin provided', () {
      const noHost = SslPinningConfig(
        enabled: true,
        allowedHost: '',
        pinsSha256: ['a', 'b'],
        isProduction: true,
      );
      expect(() => noHost.validatedPinsOrThrow(), throwsStateError);

      final singlePin = SslPinningConfig(
        enabled: true,
        allowedHost: 'api.restoerp.ly',
        pinsSha256: [samplePinHex],
        isProduction: true,
      );
      expect(() => singlePin.validatedPinsOrThrow(), throwsStateError);

      final twoPins = SslPinningConfig(
        enabled: true,
        allowedHost: 'api.restoerp.ly',
        pinsSha256: [samplePinHex, backupPinB64],
        isProduction: true,
      );
      expect(twoPins.validatedPinsOrThrow().length, 2);
    });

    test('accepts matching pin (active or backup) and rejects wrong host or expired cert', () {
      final pins = [
        parseSha256Pin(samplePinHex)!,
        parseSha256Pin(backupPinB64)!,
      ];
      final start = DateTime.utc(2026, 1, 1);
      final end = DateTime.utc(2028, 1, 1);
      final validNow = DateTime.utc(2027, 1, 1);

      expect(
        verifyCertificatePin(
          host: 'API.RestoERP.ly',
          certDerBytes: sampleDer,
          startValidity: start,
          endValidity: end,
          allowedHost: 'api.restoerp.ly',
          allowedPinsBytes: pins,
          now: validNow,
        ),
        isTrue,
      );

      expect(
        verifyCertificatePin(
          host: 'api.restoerp.ly',
          certDerBytes: backupDer,
          startValidity: start,
          endValidity: end,
          allowedHost: 'api.restoerp.ly',
          allowedPinsBytes: pins,
          now: validNow,
        ),
        isTrue,
      );

      expect(
        verifyCertificatePin(
          host: 'evil.example.com',
          certDerBytes: sampleDer,
          startValidity: start,
          endValidity: end,
          allowedHost: 'api.restoerp.ly',
          allowedPinsBytes: pins,
          now: validNow,
        ),
        isFalse,
      );

      expect(
        verifyCertificatePin(
          host: 'api.restoerp.ly',
          certDerBytes: sampleDer,
          startValidity: start,
          endValidity: end,
          allowedHost: 'api.restoerp.ly',
          allowedPinsBytes: pins,
          now: DateTime.utc(2029, 1, 1),
        ),
        isFalse,
      );
    });

    test('constantTimeEquals handles matching and differing byte slices', () {
      expect(constantTimeEquals([1, 2, 3], [1, 2, 3]), isTrue);
      expect(constantTimeEquals([1, 2, 3], [1, 2, 4]), isFalse);
      expect(constantTimeEquals([1, 2], [1, 2, 3]), isFalse);
    });
  });

  group('ThreatGuardController & RaspPolicyConfig', () {
    test('allows unofficialStore when allowSideload=true and locks on hookOrFrida', () async {
      final svc = NoopRaspSecurityService();
      var wiped = false;
      final guard = ThreatGuardController(
        service: svc,
        policy: const RaspPolicyConfig(
          enabled: true,
          isProduction: false,
          allowSideload: true,
        ),
        onCriticalThreat: (_) async {
          wiped = true;
        },
      );
      await guard.start();

      svc.emitForTest(RaspThreat.unofficialStore);
      await Future<void>.delayed(Duration.zero);
      expect(guard.isLocked, isFalse);
      expect(wiped, isFalse);
      expect(() => guard.ensureOperationAllowed(), returnsNormally);

      svc.emitForTest(RaspThreat.hookOrFrida);
      await Future<void>.delayed(Duration.zero);
      expect(guard.isLocked, isTrue);
      expect(wiped, isTrue);
      expect(() => guard.ensureOperationAllowed(), throwsStateError);

      guard.dispose();
      await svc.dispose();
    });

    test('prod policy fails closed without package name or signing cert hashes', () {
      const missing = RaspPolicyConfig(enabled: true, isProduction: true);
      expect(() => missing.validateOrThrow(), throwsStateError);
    });
  });

  group('RoleGate', () {
    test('enforces DRIVER and MANAGER/WAITER roles and clears tokens on mismatch', () async {
      final store = InMemoryTokenStore();
      await store.write(const TokenPair(accessToken: 'a', refreshToken: 'r'));

      await expectLater(
        () => RoleGate.enforceDriver(
          user: const UserInfo(userId: '1', tenantId: 't', role: 'MANAGER', isSuperdev: false),
          tokenStore: store,
        ),
        throwsA(isA<RestoApiException>()),
      );
      expect(await store.read(), isNull);

      await store.write(const TokenPair(accessToken: 'a2', refreshToken: 'r2'));
      await expectLater(
        () => RoleGate.enforceStaff(
          user: const UserInfo(userId: '2', tenantId: 't', role: 'DRIVER', isSuperdev: false),
          tokenStore: store,
        ),
        throwsA(isA<RestoApiException>()),
      );
      expect(await store.read(), isNull);
    });
  });
}
