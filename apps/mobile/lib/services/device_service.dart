// Device service for API communication with rendezvous server

import 'dart:async';
import 'dart:convert';
import 'package:dio/dio.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:uuid/uuid.dart';
import '../models/device.dart';

/// Configuration for server endpoints (override via --dart-define)
class ServerConfig {
  static String get rendezvousBaseUrl {
    const fromEnv = String.fromEnvironment('RENDEZVOUS_URL');
    if (fromEnv.isNotEmpty) {
      return fromEnv.endsWith('/api/v1') ? fromEnv : '$fromEnv/api/v1';
    }
    return 'http://127.0.0.1:18080/api/v1';
  }

  static String get relayBaseUrl {
    const fromEnv = String.fromEnvironment('RELAY_URL');
    if (fromEnv.isNotEmpty) {
      return fromEnv.endsWith('/api/v1') ? fromEnv : '$fromEnv/api/v1';
    }
    return 'http://127.0.0.1:18081/api/v1';
  }

  static String get signalingBaseUrl {
    const fromEnv = String.fromEnvironment('SIGNALING_URL');
    if (fromEnv.isNotEmpty) return fromEnv;
    final base = rendezvousBaseUrl.replaceFirst('/api/v1', '');
    final wsBase = base
        .replaceFirst('https://', 'wss://')
        .replaceFirst('http://', 'ws://');
    return '$wsBase/api/v1/signaling';
  }

  static const Duration requestTimeout = Duration(seconds: 10);
}

const _devicesStorageKey = 'nexus_paired_devices';
const _clientIdKey = 'nexus_mobile_client_id';

/// Device service for API operations
class DeviceService {
  final Dio _dio;

  DeviceService()
      : _dio = Dio(BaseOptions(
          connectTimeout: ServerConfig.requestTimeout,
          receiveTimeout: ServerConfig.requestTimeout,
          headers: {'Content-Type': 'application/json'},
        ));

  Future<String> getOrCreateClientId() async {
    final prefs = await SharedPreferences.getInstance();
    final existing = prefs.getString(_clientIdKey);
    if (existing != null && existing.isNotEmpty) return existing;
    final id = 'mobile-${const Uuid().v4()}';
    await prefs.setString(_clientIdKey, id);
    return id;
  }

  Future<List<Device>> loadSavedDevices() async {
    final prefs = await SharedPreferences.getInstance();
    final raw = prefs.getStringList(_devicesStorageKey) ?? [];
    return raw
        .map((entry) =>
            Device.fromJson(jsonDecode(entry) as Map<String, dynamic>))
        .toList();
  }

  Future<void> saveDevices(List<Device> devices) async {
    final prefs = await SharedPreferences.getInstance();
    final encoded = devices.map((d) => jsonEncode(d.toJson())).toList();
    await prefs.setStringList(_devicesStorageKey, encoded);
  }

  Future<Device?> lookupByPairingCode(String code) async {
    try {
      final response = await _dio.get(
        '${ServerConfig.rendezvousBaseUrl}/devices/lookup/${code.toUpperCase()}',
      );

      if (response.statusCode == 200) {
        return Device.fromJson(response.data as Map<String, dynamic>);
      }
      return null;
    } on DioException catch (e) {
      if (e.response?.statusCode == 404) return null;
      if (e.response?.statusCode == 410) throw PairingCodeExpiredException();
      throw DeviceConnectionException('Failed to lookup device: ${e.message}');
    }
  }

  Future<Device?> getDevice(String deviceId) async {
    try {
      final response = await _dio.get(
        '${ServerConfig.rendezvousBaseUrl}/devices/$deviceId',
      );

      if (response.statusCode == 200) {
        return Device.fromJson(response.data as Map<String, dynamic>);
      }
      return null;
    } on DioException {
      return null;
    }
  }

  Future<void> sendHeartbeat(String deviceId) async {
    try {
      await _dio.post(
        '${ServerConfig.rendezvousBaseUrl}/devices/$deviceId/heartbeat',
      );
    } catch (_) {}
  }

  Future<Map<String, dynamic>> getInfraStatus() async {
    try {
      final response = await _dio.get(
        '${ServerConfig.rendezvousBaseUrl}/infra/status',
      );
      return response.data as Map<String, dynamic>;
    } catch (_) {
      return {'status': 'offline'};
    }
  }

  Future<Map<String, dynamic>> getRelayStatus() async {
    try {
      final response = await _dio.get(
        '${ServerConfig.relayBaseUrl}/relay/status',
      );
      return response.data as Map<String, dynamic>;
    } catch (_) {
      try {
        final base = ServerConfig.relayBaseUrl.replaceFirst('/api/v1', '');
        final response = await _dio.get('$base/health');
        if (response.statusCode == 200) {
          return {'status': 'active'};
        }
      } catch (_) {}
      return {'status': 'offline'};
    }
  }

  Future<Map<String, dynamic>?> requestRelayToken(
    String deviceId,
    String publicKey,
  ) async {
    try {
      final response = await _dio.post(
        '${ServerConfig.relayBaseUrl}/relay/token',
        data: {
          'device_id': deviceId,
          'public_key': publicKey,
        },
      );

      if (response.statusCode == 200) {
        return response.data as Map<String, dynamic>;
      }
      return null;
    } catch (_) {
      return null;
    }
  }
}

class DeviceConnectionException implements Exception {
  final String message;
  DeviceConnectionException(this.message);

  @override
  String toString() => 'DeviceConnectionException: $message';
}

class PairingCodeExpiredException implements Exception {
  @override
  String toString() => 'Pairing code has expired';
}

final deviceServiceProvider = Provider((ref) => DeviceService());

final devicesProvider =
    StateNotifierProvider<DevicesNotifier, AsyncValue<List<Device>>>((ref) {
  return DevicesNotifier(ref.read(deviceServiceProvider));
});

class DevicesNotifier extends StateNotifier<AsyncValue<List<Device>>> {
  final DeviceService _service;
  Timer? _refreshTimer;

  DevicesNotifier(this._service) : super(const AsyncValue.loading()) {
    _load();
    _refreshTimer =
        Timer.periodic(const Duration(seconds: 30), (_) => refreshDevices());
  }

  @override
  void dispose() {
    _refreshTimer?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final devices = await _service.loadSavedDevices();
      state = AsyncValue.data(devices);
      await refreshDevices();
    } catch (e, st) {
      state = AsyncValue.error(e, st);
    }
  }

  Future<void> addDevice(Device device) async {
    final current = state.value ?? [];
    if (current.any((d) => d.id == device.id)) return;
    final updated = [...current, device];
    state = AsyncValue.data(updated);
    await _service.saveDevices(updated);
  }

  Future<void> removeDevice(String deviceId) async {
    final updated = (state.value ?? []).where((d) => d.id != deviceId).toList();
    state = AsyncValue.data(updated);
    await _service.saveDevices(updated);
  }

  Future<void> refreshDevices() async {
    final current = state.value ?? [];
    if (current.isEmpty) return;

    final updatedDevices = <Device>[];
    for (final device in current) {
      final info = await _service.getDevice(device.id);
      updatedDevices.add(info ?? device.copyWith(status: DeviceStatus.offline));
    }

    state = AsyncValue.data(updatedDevices);
    await _service.saveDevices(updatedDevices);
  }
}

final infraStatusProvider = FutureProvider.autoDispose((ref) async {
  final service = ref.read(deviceServiceProvider);
  return service.getInfraStatus();
});

final mobileClientIdProvider = FutureProvider<String>((ref) async {
  return ref.read(deviceServiceProvider).getOrCreateClientId();
});
