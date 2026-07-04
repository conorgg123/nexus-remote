import 'package:dio/dio.dart';

import '../models/device.dart';
import '../providers/server_config_provider.dart';

class FabricDevice {
  final String id;
  final String name;
  final String publicKey;
  final String platform;
  final bool revoked;

  const FabricDevice({
    required this.id,
    required this.name,
    required this.publicKey,
    required this.platform,
    required this.revoked,
  });

  factory FabricDevice.fromJson(Map<String, dynamic> json) {
    return FabricDevice(
      id: json['id'] as String,
      name: json['name'] as String? ?? 'Remote Host',
      publicKey: json['public_key'] as String? ?? '',
      platform: json['platform'] as String? ?? 'windows',
      revoked: json['revoked'] as bool? ?? false,
    );
  }

  Device toDevice() {
    return Device(
      id: id,
      name: name,
      platform: DevicePlatform.fromString(platform),
      status: revoked ? DeviceStatus.offline : DeviceStatus.online,
      publicKey: publicKey,
    );
  }
}

class FabricRoster {
  final List<FabricDevice> devices;
  final String signature;

  const FabricRoster({required this.devices, required this.signature});

  factory FabricRoster.fromJson(Map<String, dynamic> json) {
    final rawDevices = json['devices'] as List<dynamic>? ?? const [];
    return FabricRoster(
      devices: rawDevices
          .map((entry) => FabricDevice.fromJson(entry as Map<String, dynamic>))
          .toList(),
      signature: json['signature'] as String? ?? '',
    );
  }

  List<Device> toDevices() {
    return devices
        .where((device) => !device.revoked)
        .map((device) => device.toDevice())
        .toList();
  }
}

class FabricService {
  final Dio _dio;
  final String fabricBaseUrl;

  FabricService({Dio? dio, String? fabricBaseUrl})
    : _dio =
          dio ??
          Dio(
            BaseOptions(
              connectTimeout: ServerConfig.requestTimeout,
              receiveTimeout: ServerConfig.requestTimeout,
              headers: {'Content-Type': 'application/json'},
            ),
          ),
      fabricBaseUrl = fabricBaseUrl ?? _fabricUrlFromRendezvous();

  Future<FabricRoster?> fetchRoster() async {
    try {
      final response = await _dio.get('$fabricBaseUrl/roster');
      if (response.statusCode == 200) {
        return FabricRoster.fromJson(response.data as Map<String, dynamic>);
      }
    } catch (_) {}
    return null;
  }

  static String _fabricUrlFromRendezvous() {
    final rendezvous = Uri.parse(ServerConfig.rendezvousBaseUrl);
    return rendezvous
        .replace(path: '', port: 18082)
        .toString()
        .replaceAll(RegExp(r'/$'), '');
  }
}
