import 'dart:convert';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';

import '../models/device.dart';

class RecentEntry {
  final String deviceId;
  final String deviceName;
  final DateTime connectedAt;
  final DateTime? trustedAt;

  const RecentEntry({
    required this.deviceId,
    required this.deviceName,
    required this.connectedAt,
    this.trustedAt,
  });

  Map<String, dynamic> toJson() => {
    'deviceId': deviceId,
    'deviceName': deviceName,
    'connectedAt': connectedAt.toIso8601String(),
    'trustedAt': trustedAt?.toIso8601String(),
  };

  factory RecentEntry.fromJson(Map<String, dynamic> json) {
    return RecentEntry(
      deviceId: json['deviceId'] as String,
      deviceName: json['deviceName'] as String,
      connectedAt: DateTime.parse(json['connectedAt'] as String),
      trustedAt: json['trustedAt'] == null
          ? null
          : DateTime.parse(json['trustedAt'] as String),
    );
  }
}

enum HostTrustDecision {
  firstUse,
  trusted,
  changed;

  bool get requiresSasConfirmation => this != HostTrustDecision.trusted;
}

HostTrustDecision decideHostTrust({
  required String? storedHostStaticPublicKey,
  required String? currentHostStaticPublicKey,
}) {
  if (currentHostStaticPublicKey == null ||
      currentHostStaticPublicKey.isEmpty ||
      storedHostStaticPublicKey == null ||
      storedHostStaticPublicKey.isEmpty) {
    return HostTrustDecision.firstUse;
  }
  if (storedHostStaticPublicKey == currentHostStaticPublicKey) {
    return HostTrustDecision.trusted;
  }
  return HostTrustDecision.changed;
}

class HostTrustEntry {
  final String hostDeviceId;
  final String hostStaticPublicKey;
  final DateTime trustedAt;

  const HostTrustEntry({
    required this.hostDeviceId,
    required this.hostStaticPublicKey,
    required this.trustedAt,
  });

  Map<String, dynamic> toJson() => {
    'hostDeviceId': hostDeviceId,
    'hostStaticPublicKey': hostStaticPublicKey,
    'trustedAt': trustedAt.toIso8601String(),
  };

  factory HostTrustEntry.fromJson(Map<String, dynamic> json) {
    return HostTrustEntry(
      hostDeviceId: json['hostDeviceId'] as String,
      hostStaticPublicKey: json['hostStaticPublicKey'] as String,
      trustedAt: DateTime.parse(json['trustedAt'] as String),
    );
  }
}

class HostTrustStore {
  static const _key = 'nexus_host_trust_v1';

  Future<Map<String, HostTrustEntry>> loadTrustedHosts() async {
    final prefs = await SharedPreferences.getInstance();
    final raw = prefs.getString(_key);
    if (raw == null || raw.isEmpty) return {};
    try {
      final decoded = jsonDecode(raw) as Map<String, dynamic>;
      return decoded.map(
        (hostDeviceId, value) => MapEntry(
          hostDeviceId,
          HostTrustEntry.fromJson(Map<String, dynamic>.from(value as Map)),
        ),
      );
    } catch (_) {
      return {};
    }
  }

  Future<String?> trustedHostStaticKey(String hostDeviceId) async {
    final trusted = await loadTrustedHosts();
    return trusted[hostDeviceId]?.hostStaticPublicKey;
  }

  Future<void> trustHost(
    String hostDeviceId,
    String hostStaticPublicKey,
  ) async {
    if (hostDeviceId.isEmpty || hostStaticPublicKey.isEmpty) return;
    final trusted = await loadTrustedHosts();
    final trustedAt = DateTime.now();
    trusted[hostDeviceId] = HostTrustEntry(
      hostDeviceId: hostDeviceId,
      hostStaticPublicKey: hostStaticPublicKey,
      trustedAt: trustedAt,
    );

    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(
      _key,
      jsonEncode(trusted.map((id, entry) => MapEntry(id, entry.toJson()))),
    );
    await _markRecentDeviceTrusted(prefs, hostDeviceId, trustedAt);
  }

  Future<void> removeHost(String hostDeviceId) async {
    final trusted = await loadTrustedHosts();
    trusted.remove(hostDeviceId);
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(
      _key,
      jsonEncode(trusted.map((id, entry) => MapEntry(id, entry.toJson()))),
    );
  }
}

Future<void> _markRecentDeviceTrusted(
  SharedPreferences prefs,
  String hostDeviceId,
  DateTime trustedAt,
) async {
  final raw = prefs.getString(RecentDevicesNotifier._key);
  if (raw == null || raw.isEmpty) return;
  try {
    final list = (jsonDecode(raw) as List)
        .map((entry) => Map<String, dynamic>.from(entry as Map))
        .toList();
    var changed = false;
    for (final entry in list) {
      if (entry['deviceId'] == hostDeviceId) {
        entry['trustedAt'] = trustedAt.toIso8601String();
        changed = true;
      }
    }
    if (changed) {
      await prefs.setString(RecentDevicesNotifier._key, jsonEncode(list));
    }
  } catch (_) {}
}

class RecentDevicesNotifier extends StateNotifier<List<RecentEntry>> {
  RecentDevicesNotifier() : super([]) {
    _load();
  }

  static const _key = 'nexus_recent_devices';
  static const _maxEntries = 20;

  Future<void> _load() async {
    final prefs = await SharedPreferences.getInstance();
    final raw = prefs.getString(_key);
    if (raw == null) return;
    try {
      final list = (jsonDecode(raw) as List)
          .map((e) => RecentEntry.fromJson(e as Map<String, dynamic>))
          .toList();
      state = list;
    } catch (_) {}
  }

  Future<void> _save() async {
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(
      _key,
      jsonEncode(state.map((e) => e.toJson()).toList()),
    );
  }

  Future<void> recordConnection(Device device) async {
    RecentEntry? previous;
    for (final entry in state) {
      if (entry.deviceId == device.id) {
        previous = entry;
        break;
      }
    }
    final filtered = state.where((e) => e.deviceId != device.id).toList();
    final entry = RecentEntry(
      deviceId: device.id,
      deviceName: device.name,
      connectedAt: DateTime.now(),
      trustedAt: previous?.trustedAt,
    );
    state = [entry, ...filtered].take(_maxEntries).toList();
    await _save();
  }

  Future<void> remove(String deviceId) async {
    state = state.where((e) => e.deviceId != deviceId).toList();
    await _save();
  }

  Future<void> clear() async {
    state = [];
    await _save();
  }
}

final recentDevicesProvider =
    StateNotifierProvider<RecentDevicesNotifier, List<RecentEntry>>((ref) {
      return RecentDevicesNotifier();
    });

final hostTrustStoreProvider = Provider<HostTrustStore>((ref) {
  return HostTrustStore();
});
