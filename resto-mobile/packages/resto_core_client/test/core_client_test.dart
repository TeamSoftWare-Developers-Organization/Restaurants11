import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:resto_core_client/resto_core_client.dart';

void main() {
  group('formatMinorUnits', () {
    test('formats integers accurately without double arithmetic', () {
      expect(formatMinorUnits(0), '0.00 د.ل');
      expect(formatMinorUnits(5), '0.05 د.ل');
      expect(formatMinorUnits(1250), '12.50 د.ل');
      expect(formatMinorUnits(123456789), '1,234,567.89 د.ل');
      expect(formatMinorUnits(-350, showSign: true), '-3.50 د.ل');
      expect(formatMinorUnits(350, showSign: true), '+3.50 د.ل');
    });
  });

  group('Rqr1ParseResult & QrScanDebouncer', () {
    const validUuid = '11111111-2222-3333-4444-555555555555';
    const validSig = 'AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcd';

    test('accepts valid 5-part RQR1 token', () {
      final token = 'RQR1.$validUuid.1.2000000000.$validSig';
      final res = Rqr1ParseResult.validate(token, nowEpochSeconds: 1700000000);
      expect(res.isValid, isTrue);
      expect(res.assignmentId, validUuid);
      expect(res.keyVersion, 1);
    });

    test('accepts structurally valid token with warning when device clock is ahead', () {
      expect(Rqr1ParseResult.validate('1234567890123').isValid, isFalse);
      expect(Rqr1ParseResult.validate('RQR1.$validUuid.1.2000000000').isValid, isFalse);
      final expiredLocally = 'RQR1.$validUuid.1.1600000000.$validSig';
      final res = Rqr1ParseResult.validate(expiredLocally, nowEpochSeconds: 1700000000);
      expect(res.isValid, isTrue);
      expect(res.isLikelyExpiredLocally, isTrue);
      expect(res.warningMessage, isNotNull);
    });

    test('debouncer suppresses repeated frames within cooldown', () {
      final debouncer = QrScanDebouncer(cooldown: const Duration(seconds: 2));
      final t0 = DateTime(2027, 1, 1, 12, 0, 0);
      expect(debouncer.shouldProcess('RQR1.abc', now: t0), isTrue);
      expect(
        debouncer.shouldProcess('RQR1.abc', now: t0.add(const Duration(seconds: 1))),
        isFalse,
      );
      expect(
        debouncer.shouldProcess('RQR1.abc', now: t0.add(const Duration(seconds: 3))),
        isTrue,
      );
    });
  });

  group('ApiConfig & SanitizedLogger', () {
    test('rejects insecure http outside debug/dev mode', () {
      final cfg = ApiConfig(
        baseUrl: 'http://api.example.com',
        allowInsecureHttp: false,
      );
      expect(() => cfg.validate(), throwsStateError);

      final httpsCfg = ApiConfig(
        baseUrl: 'https://api.example.com',
        allowInsecureHttp: false,
      );
      expect(() => httpsCfg.validate(), returnsNormally);
    });

    test('redacts tokens, RQR1, and phones', () {
      final out = SanitizedLogger.sanitize(
        'Bearer abc.def.ghi RQR1.123.1.999.sig call +218912345678',
      );
      expect(out, isNot(contains('abc.def.ghi')));
      expect(out, isNot(contains('RQR1.123')));
      expect(out, isNot(contains('218912345678')));
      expect(out, contains('[REDACTED]'));
      expect(out, contains('[PHONE]'));
    });
  });

  group('RestoGraphqlClient single-flight refresh', () {
    test('sends only one refreshToken mutation for concurrent 401 calls', () async {
      final store = InMemoryTokenStore();
      await store.write(
        const TokenPair(accessToken: 'expired-access', refreshToken: 'old-refresh'),
      );

      var refreshCount = 0;
      final mockHttp = MockClient((req) async {
        final body = jsonDecode(req.body) as Map<String, dynamic>;
        final query = body['query'] as String;
        final auth = req.headers['Authorization'];

        if (query.contains('refreshToken')) {
          refreshCount++;
          await Future<void>.delayed(const Duration(milliseconds: 20));
          return http.Response(
            jsonEncode({
              'data': {
                'refreshToken': {
                  'accessToken': 'new-access',
                  'refreshToken': 'new-refresh',
                  'user': {
                    'userId': 'u1',
                    'tenantId': 't1',
                    'role': 'DRIVER',
                    'isSuperdev': false,
                  },
                },
              },
            }),
            200,
          );
        }

        if (auth == 'Bearer expired-access') {
          return http.Response('Unauthorized', 401);
        }
        return http.Response(
          jsonEncode({
            'data': {'ok': true},
          }),
          200,
        );
      });

      final client = RestoGraphqlClient(
        config: const ApiConfig(baseUrl: 'https://api.restoerp.test'),
        tokenStore: store,
        httpClient: mockHttp,
      );

      final results = await Future.wait([
        client.execute(query: '{ ping }'),
        client.execute(query: '{ ping }'),
        client.execute(query: '{ ping }'),
      ]);

      expect(results.length, 3);
      expect(refreshCount, 1);
      final updated = await store.read();
      expect(updated?.accessToken, 'new-access');
      expect(updated?.refreshToken, 'new-refresh');
    });
  });
}
