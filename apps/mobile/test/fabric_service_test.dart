import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/models/device.dart';
import 'package:nexus_mobile/services/fabric_service.dart';

void main() {
  test('Fabric roster maps named active devices for no-code connect', () {
    final roster = FabricRoster.fromJson({
      'signature': 'signed',
      'devices': [
        {
          'id': 'mac-1',
          'name': 'Studio Mac',
          'public_key': 'abc',
          'platform': 'macos',
          'revoked': false,
        },
        {
          'id': 'old-phone',
          'name': 'Old Phone',
          'public_key': 'def',
          'platform': 'linux',
          'revoked': true,
        },
      ],
    });

    final devices = roster.toDevices();
    expect(roster.signature, 'signed');
    expect(devices, hasLength(1));
    expect(devices.single.id, 'mac-1');
    expect(devices.single.name, 'Studio Mac');
    expect(devices.single.platform, DevicePlatform.macos);
    expect(devices.single.publicKey, 'abc');
  });
}
