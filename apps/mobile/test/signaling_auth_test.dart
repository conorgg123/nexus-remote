import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/models/device.dart';
import 'package:nexus_mobile/services/webrtc_service.dart';

void main() {
  test('Device preserves signaling token from pairing lookup', () {
    final device = Device.fromJson({
      'id': 'host-1',
      'name': 'Host',
      'platform': 'macos',
      'status': 'online',
      'signaling_token': 'signed-host-token',
    });

    expect(device.signalingToken, 'signed-host-token');
    expect(device.toJson()['signaling_token'], 'signed-host-token');
  });

  test('signaling URI carries signed token query param', () {
    final uri = buildSignalingUriForTest(
      signalingBaseUrl: 'ws://127.0.0.1:18080/api/v1/signaling',
      clientId: 'mobile-1',
      signalingToken: 'signed mobile token',
    );

    expect(uri.path, '/api/v1/signaling/mobile-1');
    expect(uri.queryParameters['token'], 'signed mobile token');
  });

  test('disconnected peer prefers ICE restart over full reconnect', () {
    expect(
      connectionRecoveryActionForTest(
        hasPeerConnection: true,
        manualDisconnect: false,
      ),
      'ice-restart',
    );
  });
}
