import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/providers/server_config_provider.dart';

void main() {
  group('ServerEndpointsNotifier', () {
    test('resets loopback endpoints that cannot work on a physical iPhone', () {
      const endpoints = ServerEndpoints(
        rendezvousUrl: 'http://127.0.0.1:18080',
        relayUrl: 'http://localhost:18081',
      );

      expect(
        ServerEndpointsNotifier.shouldResetSavedEndpoints(endpoints),
        isTrue,
      );
    });

    test('resets the stale Mac Ethernet endpoint from earlier builds', () {
      const endpoints = ServerEndpoints(
        rendezvousUrl: 'http://10.95.16.81:18080',
        relayUrl: 'http://10.95.16.81:18081',
      );

      expect(
        ServerEndpointsNotifier.shouldResetSavedEndpoints(endpoints),
        isTrue,
      );
    });

    test('keeps the current Mac Wi-Fi endpoint', () {
      const endpoints = ServerEndpoints(
        rendezvousUrl: ServerEndpoints.macWifiRendezvousUrl,
        relayUrl: ServerEndpoints.macWifiRelayUrl,
      );

      expect(
        ServerEndpointsNotifier.shouldResetSavedEndpoints(endpoints),
        isFalse,
      );
    });
  });
}
