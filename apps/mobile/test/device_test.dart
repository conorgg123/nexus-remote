import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/models/device.dart';

void main() {
  group('Device Model Tests', () {
    test('Device fromJson creates valid device with optional fields', () {
      final json = {
        'id': 'test-device-id',
        'name': 'Test PC',
        'platform': 'windows',
        'status': 'online',
        'public_key': 'test-key',
        'pairing_code': 'ABC234',
      };

      final device = Device.fromJson(json);

      expect(device.id, 'test-device-id');
      expect(device.name, 'Test PC');
      expect(device.platform, DevicePlatform.windows);
      expect(device.status, DeviceStatus.online);
      expect(device.localIp, '');
      expect(device.pairingCode, 'ABC234');
    });

    test('Device toJson produces valid JSON', () {
      final device = Device(
        id: 'test-id',
        name: 'My PC',
        platform: DevicePlatform.windows,
        status: DeviceStatus.online,
        localIp: '192.168.1.1',
        publicKey: 'key123',
        pairingCode: 'ABC234',
      );

      final json = device.toJson();

      expect(json['id'], 'test-id');
      expect(json['name'], 'My PC');
      expect(json['platform'], 'windows');
      expect(json['local_ip'], '192.168.1.1');
      expect(json['pairing_code'], 'ABC234');
    });

    test('Device copyWith creates modified copy', () {
      final device = Device(
        id: 'id',
        name: 'PC',
        platform: DevicePlatform.windows,
        status: DeviceStatus.online,
      );

      final updated = device.copyWith(status: DeviceStatus.offline);

      expect(updated.id, device.id);
      expect(updated.status, DeviceStatus.offline);
    });

    test('DeviceStatus enum values', () {
      expect(DeviceStatus.values.length, 3);
      expect(DevicePlatform.values.length, 3);
    });
  });

  group('Pairing Code Validation', () {
    test('Valid pairing code format', () {
      const validCodes = ['ABC234', 'XYZ789', '234DEF'];

      for (final code in validCodes) {
        expect(code.length, 6);
        expect(RegExp(r'^[A-Z0-9]{6}$').hasMatch(code), isTrue);
      }
    });
  });
}
