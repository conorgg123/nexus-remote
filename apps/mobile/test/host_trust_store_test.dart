import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/providers/recent_devices_provider.dart';
import 'package:shared_preferences/shared_preferences.dart';

void main() {
  setUp(() {
    SharedPreferences.setMockInitialValues({});
  });

  group('HostTrustStore', () {
    test('persists confirmed host static keys by device id', () async {
      final store = HostTrustStore();

      expect(await store.trustedHostStaticKey('host-1'), isNull);

      await store.trustHost('host-1', 'static-key-1');

      expect(await store.trustedHostStaticKey('host-1'), 'static-key-1');
      final trusted = await store.loadTrustedHosts();
      expect(trusted['host-1']?.hostDeviceId, 'host-1');
      expect(trusted['host-1']?.hostStaticPublicKey, 'static-key-1');
    });

    test('trust decision skips known key and re-prompts on changed key', () {
      expect(
        decideHostTrust(
          storedHostStaticPublicKey: 'static-key-1',
          currentHostStaticPublicKey: 'static-key-1',
        ),
        HostTrustDecision.trusted,
      );
      expect(
        decideHostTrust(
          storedHostStaticPublicKey: 'static-key-1',
          currentHostStaticPublicKey: 'static-key-2',
        ),
        HostTrustDecision.changed,
      );
      expect(
        decideHostTrust(
          storedHostStaticPublicKey: null,
          currentHostStaticPublicKey: 'static-key-1',
        ),
        HostTrustDecision.firstUse,
      );

      expect(HostTrustDecision.trusted.requiresSasConfirmation, isFalse);
      expect(HostTrustDecision.changed.requiresSasConfirmation, isTrue);
      expect(HostTrustDecision.firstUse.requiresSasConfirmation, isTrue);
    });
  });
}
