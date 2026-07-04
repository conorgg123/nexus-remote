/// Device model representing a remote device
class Device {
  final String id;
  final String name;
  final DevicePlatform platform;
  final DeviceStatus status;
  final String localIp;
  final DateTime lastSeen;
  final String? publicKey;
  final String? pairingCode;
  final String? signalingToken;

  Device({
    required this.id,
    required this.name,
    required this.platform,
    required this.status,
    this.localIp = '',
    DateTime? lastSeen,
    this.publicKey,
    this.pairingCode,
    this.signalingToken,
  }) : lastSeen = lastSeen ?? DateTime.now();

  factory Device.fromJson(Map<String, dynamic> json) {
    return Device(
      id: json['id'] as String,
      name: (json['name'] as String?) ?? 'Remote Host',
      platform: DevicePlatform.fromString(
        json['platform'] as String? ?? 'windows',
      ),
      status: DeviceStatus.fromString(json['status'] as String? ?? 'online'),
      localIp: (json['local_ip'] as String?) ?? '',
      lastSeen: json['last_seen'] != null
          ? DateTime.parse(json['last_seen'] as String)
          : DateTime.now(),
      publicKey: json['public_key'] as String?,
      pairingCode: json['pairing_code'] as String?,
      signalingToken: json['signaling_token'] as String?,
    );
  }

  Map<String, dynamic> toJson() {
    return {
      'id': id,
      'name': name,
      'platform': platform.name,
      'status': status.name,
      'local_ip': localIp,
      'last_seen': lastSeen.toIso8601String(),
      'public_key': publicKey,
      'pairing_code': pairingCode,
      'signaling_token': signalingToken,
    };
  }

  Device copyWith({
    String? id,
    String? name,
    DevicePlatform? platform,
    DeviceStatus? status,
    String? localIp,
    DateTime? lastSeen,
    String? publicKey,
    String? pairingCode,
    String? signalingToken,
  }) {
    return Device(
      id: id ?? this.id,
      name: name ?? this.name,
      platform: platform ?? this.platform,
      status: status ?? this.status,
      localIp: localIp ?? this.localIp,
      lastSeen: lastSeen ?? this.lastSeen,
      publicKey: publicKey ?? this.publicKey,
      pairingCode: pairingCode ?? this.pairingCode,
      signalingToken: signalingToken ?? this.signalingToken,
    );
  }
}

/// Device platform enum
enum DevicePlatform {
  windows,
  macos,
  linux;

  static DevicePlatform fromString(String value) {
    switch (value.toLowerCase()) {
      case 'win':
      case 'windows':
        return DevicePlatform.windows;
      case 'mac':
      case 'macos':
        return DevicePlatform.macos;
      case 'linux':
      case 'lnx':
        return DevicePlatform.linux;
      default:
        return DevicePlatform.windows;
    }
  }
}

/// Device status enum
enum DeviceStatus {
  online,
  away,
  offline;

  static DeviceStatus fromString(String value) {
    switch (value.toLowerCase()) {
      case 'online':
        return DeviceStatus.online;
      case 'away':
        return DeviceStatus.away;
      case 'offline':
        return DeviceStatus.offline;
      default:
        return DeviceStatus.offline;
    }
  }
}
