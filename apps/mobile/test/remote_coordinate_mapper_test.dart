import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/utils/remote_coordinate_mapper.dart';

void main() {
  group('RemoteCoordinateMapper', () {
    test('round-trips fit coordinates', () {
      const mapper = RemoteCoordinateMapper(
        viewportSize: Size(400, 300),
        remoteSize: Size(800, 400),
        scalingMode: 'fit',
      );

      final local = mapper.mapRemoteToLocal(const Offset(400, 200));
      expect(local, isNotNull);
      expect(local!.dx, closeTo(200, 0.001));
      expect(local.dy, closeTo(150, 0.001));
      expect(mapper.mapLocalToRemote(local), const Offset(400, 200));
    });

    test('round-trips pixel coordinates with pan and scale', () {
      const mapper = RemoteCoordinateMapper(
        viewportSize: Size(400, 300),
        remoteSize: Size(800, 400),
        scalingMode: 'pixel',
        pixelScale: 2,
        contentOffset: Offset(20, -10),
      );

      final local = mapper.mapRemoteToLocal(const Offset(100, 50));
      expect(local, isNotNull);
      expect(mapper.mapLocalToRemote(local!), const Offset(100, 50));
    });

    test('returns null for remote point outside content', () {
      const mapper = RemoteCoordinateMapper(
        viewportSize: Size(400, 300),
        remoteSize: Size(800, 400),
        scalingMode: 'fit',
      );

      expect(mapper.mapRemoteToLocal(const Offset(-1, 50)), isNull);
      expect(mapper.mapRemoteToLocal(const Offset(801, 50)), isNull);
    });
  });
}
