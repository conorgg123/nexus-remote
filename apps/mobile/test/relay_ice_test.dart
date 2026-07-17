import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/services/webrtc_service.dart';

void main() {
  test('relayIceServersFromToken accepts turn and turns URLs only', () {
    final servers = relayIceServersFromToken({
      'urls': [
        'stun:ignored.example:3478',
        'turn:relay.example:3478?transport=udp',
        'turns:relay.example:5349?transport=tcp',
      ],
      'username': '600:device',
      'credential': 'secret',
    });

    expect(servers, isNotNull);
    final turnServer = servers!.last;
    expect(turnServer['urls'], [
      'turn:relay.example:3478?transport=udp',
      'turns:relay.example:5349?transport=tcp',
    ]);
    expect(turnServer['username'], '600:device');
    expect(turnServer['credential'], 'secret');
  });

  test('relayIceServersFromToken rejects tokens without TURN URLs', () {
    expect(
      relayIceServersFromToken({
        'urls': ['stun:only.example:3478'],
      }),
      isNull,
    );
  });
}
