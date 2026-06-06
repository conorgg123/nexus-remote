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
    final filtered = state.where((e) => e.deviceId != device.id).toList();
    final entry = RecentEntry(
      deviceId: device.id,
      deviceName: device.name,
      connectedAt: DateTime.now(),
      trustedAt: DateTime.now(),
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
