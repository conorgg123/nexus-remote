// Device service for API communication with rendezvous server

import 'dart:async';
import 'dart:convert';
import 'package:dio/dio.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:uuid/uuid.dart';
import '../models/device.dart';
import '../providers/server_config_provider.dart';

const _devicesStorageKey = 'nexus_paired_devices';
const _clientIdKey = 'nexus_mobile_client_id';

/// Device service for API operations
class DeviceService {
  final Dio _dio;

  DeviceService()
    : _dio = Dio(
        BaseOptions(
          connectTimeout: ServerConfig.requestTimeout,
          receiveTimeout: ServerConfig.requestTimeout,
          headers: {'Content-Type': 'application/json'},
        ),
      );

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
        .map(
          (entry) => Device.fromJson(jsonDecode(entry) as Map<String, dynamic>),
        )
        .toList();
  }

  Future<void> saveDevices(List<Device> devices) async {
    final prefs = await SharedPreferences.getInstance();
    final encoded = devices.map((d) => jsonEncode(d.toJson())).toList();
    await prefs.setStringList(_devicesStorageKey, encoded);
  }

  Future<Device?> lookupByPairingCode(String code, {String? clientId}) async {
    try {
      final query = clientId == null || clientId.isEmpty
          ? ''
          : '?client_id=${Uri.encodeQueryComponent(clientId)}';
      final response = await _dio.get(
        '${ServerConfig.rendezvousBaseUrl}/devices/lookup/${code.toUpperCase()}$query',
      );

      if (response.statusCode == 200) {
        return Device.fromJson(response.data as Map<String, dynamic>);
      }
      return null;
    } on DioException catch (e) {
      if (e.response?.statusCode == 404) return null;
      if (e.response?.statusCode == 410) throw PairingCodeExpiredException();
      final server = ServerConfig.rendezvousBaseUrl.replaceFirst('/api/v1', '');
      throw DeviceConnectionException(
        'Cannot reach Nexus server at $server. Open Settings > Network > Server endpoints and use the Mac Wi-Fi endpoint. Also enable iPhone Settings > Apps > Nexus Remote > Local Network, then retry.',
      );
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
        data: {'device_id': deviceId, 'public_key': publicKey},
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

final deviceServiceProvider = Provider((ref) {
  final endpoints = ref.watch(serverEndpointsProvider);
  ServerConfig.bind(endpoints);
  return DeviceService();
});

final devicesProvider =
    StateNotifierProvider<DevicesNotifier, AsyncValue<List<Device>>>((ref) {
      return DevicesNotifier(ref.watch(deviceServiceProvider));
    });

class DevicesNotifier extends StateNotifier<AsyncValue<List<Device>>> {
  final DeviceService _service;
  Timer? _refreshTimer;

  DevicesNotifier(this._service) : super(const AsyncValue.loading()) {
    _load();
    _refreshTimer = Timer.periodic(
      const Duration(seconds: 30),
      (_) => refreshDevices(),
    );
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
    final index = current.indexWhere((d) => d.id == device.id);
    final updated = [...current];
    if (index >= 0) {
      updated[index] = device;
    } else {
      updated.add(device);
    }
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
      final refreshed = info?.copyWith(
        publicKey: (info.publicKey?.isNotEmpty ?? false)
            ? info.publicKey
            : device.publicKey,
        pairingCode: device.pairingCode,
        signalingToken: (info.signalingToken?.isNotEmpty ?? false)
            ? info.signalingToken
            : device.signalingToken,
      );
      updatedDevices.add(
        refreshed ?? device.copyWith(status: DeviceStatus.offline),
      );
    }

    state = AsyncValue.data(updatedDevices);
    await _service.saveDevices(updatedDevices);
  }
}

final infraStatusProvider = FutureProvider.autoDispose((ref) async {
  final service = ref.watch(deviceServiceProvider);
  return service.getInfraStatus();
});

final mobileClientIdProvider = FutureProvider<String>((ref) async {
  return ref.watch(deviceServiceProvider).getOrCreateClientId();
});
