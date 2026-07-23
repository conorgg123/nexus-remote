import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:nexus_mobile/services/device_service.dart';
import 'package:nexus_mobile/services/webrtc_service.dart';

void main() {
  test('already-open host secure channel starts Noise handshake immediately',
      () async {
    final channel = _FakeDataChannel(
      label: 'nexus-secure',
      state: RTCDataChannelState.RTCDataChannelOpen,
    );
    var starts = 0;
    final session = WebRTCSession(
      hostDeviceId: 'host',
      clientId: 'mobile-test',
      deviceService: DeviceService(),
      secureHandshakeStarterForTest: (_) async {
        starts++;
      },
    );

    session.wireSecureChannelForTest(channel);
    await Future<void>.delayed(Duration.zero);
    channel.emitState(RTCDataChannelState.RTCDataChannelOpen);
    await Future<void>.delayed(Duration.zero);

    expect(starts, 1);
    session.dispose();
  });

  test('secure channel open transition starts Noise handshake', () async {
    final channel = _FakeDataChannel(
      label: 'nexus-secure',
      state: RTCDataChannelState.RTCDataChannelConnecting,
    );
    var starts = 0;
    final session = WebRTCSession(
      hostDeviceId: 'host',
      clientId: 'mobile-test',
      deviceService: DeviceService(),
      secureHandshakeStarterForTest: (_) async {
        starts++;
      },
    );

    session.wireSecureChannelForTest(channel);
    channel.emitState(RTCDataChannelState.RTCDataChannelOpen);
    await Future<void>.delayed(Duration.zero);

    expect(starts, 1);
    session.dispose();
  });
}

class _FakeDataChannel extends RTCDataChannel {
  _FakeDataChannel({required this.label, required this.state}) {
    stateChangeStream = _stateController.stream;
    messageStream = _messageController.stream;
  }

  final StreamController<RTCDataChannelState> _stateController =
      StreamController<RTCDataChannelState>.broadcast();
  final StreamController<RTCDataChannelMessage> _messageController =
      StreamController<RTCDataChannelMessage>.broadcast();

  @override
  final String? label;

  @override
  RTCDataChannelState? state;

  @override
  int? get id => 1;

  @override
  int? get bufferedAmount => 0;

  void emitState(RTCDataChannelState next) {
    state = next;
    onDataChannelState?.call(next);
    _stateController.add(next);
  }

  @override
  Future<void> close() async {
    await _stateController.close();
    await _messageController.close();
  }

  @override
  Future<void> send(RTCDataChannelMessage message) async {}
}
