import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// Rendezvous / relay endpoints (compile-time defaults + persisted overrides).
class ServerEndpoints {
  static const macWifiRendezvousUrl = 'http://10.95.160.3:18080';
  static const macWifiRelayUrl = 'http://10.95.160.3:18081';

  final String rendezvousUrl;
  final String relayUrl;

  const ServerEndpoints({
    required this.rendezvousUrl,
    required this.relayUrl,
  });

  String get rendezvousBaseUrl => rendezvousUrl.endsWith('/api/v1')
      ? rendezvousUrl
      : '$rendezvousUrl/api/v1';

  String get relayBaseUrl =>
      relayUrl.endsWith('/api/v1') ? relayUrl : '$relayUrl/api/v1';

  String get signalingBaseUrl {
    const fromEnv = String.fromEnvironment('SIGNALING_URL');
    if (fromEnv.isNotEmpty) return fromEnv;
    final base = rendezvousBaseUrl.replaceFirst('/api/v1', '');
    final wsBase = base
        .replaceFirst('https://', 'wss://')
        .replaceFirst('http://', 'ws://');
    return '$wsBase/api/v1/signaling';
  }

  static String _compileRendezvous() {
    const fromEnv = String.fromEnvironment('RENDEZVOUS_URL');
    if (fromEnv.isNotEmpty) return fromEnv;
    if (kReleaseMode) return macWifiRendezvousUrl;
    return 'http://127.0.0.1:18080';
  }

  static String _compileRelay() {
    const fromEnv = String.fromEnvironment('RELAY_URL');
    if (fromEnv.isNotEmpty) return fromEnv;
    if (kReleaseMode) return macWifiRelayUrl;
    return 'http://127.0.0.1:18081';
  }

  static ServerEndpoints defaults() => ServerEndpoints(
        rendezvousUrl: _compileRendezvous(),
        relayUrl: _compileRelay(),
      );

  ServerEndpoints copyWith({String? rendezvousUrl, String? relayUrl}) {
    return ServerEndpoints(
      rendezvousUrl: rendezvousUrl ?? this.rendezvousUrl,
      relayUrl: relayUrl ?? this.relayUrl,
    );
  }
}

class ServerEndpointsNotifier extends StateNotifier<ServerEndpoints> {
  ServerEndpointsNotifier() : super(ServerEndpoints.defaults()) {
    _load();
  }

  static const _rendezvousKey = 'nexus_rendezvous_url';
  static const _relayKey = 'nexus_relay_url';

  Future<void> _load() async {
    final prefs = await SharedPreferences.getInstance();
    final rendezvous = prefs.getString(_rendezvousKey);
    final relay = prefs.getString(_relayKey);
    if (rendezvous != null && relay != null) {
      final saved = ServerEndpoints(
        rendezvousUrl: rendezvous,
        relayUrl: relay,
      );
      if (shouldResetSavedEndpoints(saved)) {
        final defaults = ServerEndpoints.defaults();
        state = defaults;
        await prefs.setString(_rendezvousKey, defaults.rendezvousUrl);
        await prefs.setString(_relayKey, defaults.relayUrl);
      } else {
        state = saved;
      }
    }
  }

  Future<void> updateEndpoints({
    required String rendezvousUrl,
    required String relayUrl,
  }) async {
    final normalized = ServerEndpoints(
      rendezvousUrl: _normalizeBase(rendezvousUrl),
      relayUrl: _normalizeBase(relayUrl),
    );
    state = normalized;
    final prefs = await SharedPreferences.getInstance();
    await prefs.setString(_rendezvousKey, normalized.rendezvousUrl);
    await prefs.setString(_relayKey, normalized.relayUrl);
  }

  static String _normalizeBase(String url) {
    var trimmed = url.trim();
    while (trimmed.endsWith('/')) {
      trimmed = trimmed.substring(0, trimmed.length - 1);
    }
    return trimmed.replaceAll('/api/v1', '');
  }

  @visibleForTesting
  static bool shouldResetSavedEndpoints(ServerEndpoints endpoints) {
    return _isUnusablePhysicalEndpoint(endpoints.rendezvousUrl) ||
        _isUnusablePhysicalEndpoint(endpoints.relayUrl);
  }

  static bool _isUnusablePhysicalEndpoint(String endpoint) {
    final host = Uri.tryParse(endpoint)?.host.toLowerCase();
    return host == '127.0.0.1' ||
        host == 'localhost' ||
        host == '::1' ||
        host == '0.0.0.0' ||
        host == '10.95.16.81';
  }
}

final serverEndpointsProvider =
    StateNotifierProvider<ServerEndpointsNotifier, ServerEndpoints>((ref) {
  return ServerEndpointsNotifier();
});

/// Legacy static accessor for services that receive endpoints via constructor.
class ServerConfig {
  static ServerEndpoints _endpoints = ServerEndpoints.defaults();

  static void bind(ServerEndpoints endpoints) {
    _endpoints = endpoints;
  }

  static String get rendezvousBaseUrl => _endpoints.rendezvousBaseUrl;
  static String get relayBaseUrl => _endpoints.relayBaseUrl;
  static String get signalingBaseUrl => _endpoints.signalingBaseUrl;
  static const Duration requestTimeout = Duration(seconds: 15);
}
