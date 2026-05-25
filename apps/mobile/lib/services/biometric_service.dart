import 'package:flutter/foundation.dart';
import 'package:local_auth/local_auth.dart';

/// Platform biometric authentication (Face ID / Touch ID / fingerprint)
class BiometricService {
  final LocalAuthentication _auth = LocalAuthentication();

  Future<bool> get isSupported async {
    if (kIsWeb) return false;
    try {
      return await _auth.isDeviceSupported();
    } catch (_) {
      return false;
    }
  }

  Future<bool> get canCheck async {
    try {
      return await _auth.canCheckBiometrics;
    } catch (_) {
      return false;
    }
  }

  Future<bool> authenticate({String reason = 'Unlock Nexus Remote'}) async {
    // Skip lock during debug / simulator dev (no passcode setup required)
    if (kDebugMode) return true;

    if (!await isSupported) return true;

    try {
      return await _auth.authenticate(
        localizedReason: reason,
        options: const AuthenticationOptions(
          stickyAuth: true,
          biometricOnly: false,
        ),
      );
    } catch (_) {
      return false;
    }
  }
}
