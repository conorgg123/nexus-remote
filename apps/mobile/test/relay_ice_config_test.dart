import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/services/webrtc_service.dart';

void main() {
  group('Relay ICE config', () {
    test('accepts standard urls plus username and credential', () {
      final servers = iceServersFromRelayTokenForTest({
        'urls': [
          'stun:ignore.example',
          'turn:relay.example:3478?transport=udp',
        ],
        'username': '12345:mobile-a',
        'credential': 'secret',
      });

      expect(servers, isNotNull);
      expect(servers!.last['urls'], ['turn:relay.example:3478?transport=udp']);
      expect(servers.last['username'], '12345:mobile-a');
      expect(servers.last['credential'], 'secret');
    });

    test('accepts turn_* token fields from relay responses', () {
      final servers = iceServersFromRelayTokenForTest({
        'turn_udp_url': 'turn:relay.example:3478?transport=udp',
        'turn_tcp_url': 'turn:relay.example:3478?transport=tcp',
        'turns_url': 'turns:relay.example:5349?transport=tcp',
        'turn_username': '12345:mobile-b',
        'turn_credential': 'secret-b',
      });

      expect(servers, isNotNull);
      expect(servers!.last['urls'], [
        'turn:relay.example:3478?transport=udp',
        'turn:relay.example:3478?transport=tcp',
        'turns:relay.example:5349?transport=tcp',
      ]);
      expect(servers.last['username'], '12345:mobile-b');
      expect(servers.last['credential'], 'secret-b');
    });

    test('rejects relay tokens without usable TURN credentials', () {
      expect(
        iceServersFromRelayTokenForTest({
          'urls': ['turn:relay.example:3478?transport=udp'],
          'username': '',
          'credential': 'secret',
        }),
        isNull,
      );
      expect(
        iceServersFromRelayTokenForTest({
          'urls': ['https://relay.example/ws'],
          'username': '12345:mobile-c',
          'credential': 'secret',
        }),
        isNull,
      );
    });

    test('relay-only transport forces ICE transport policy', () {
      expect(
        peerConnectionConfigForTest(
          iceServers: const [],
          forceRelayOnly: true,
        )['iceTransportPolicy'],
        'relay',
      );
      expect(
        peerConnectionConfigForTest(
          iceServers: const [],
          forceRelayOnly: false,
        ).containsKey('iceTransportPolicy'),
        isFalse,
      );
    });
  });
}
