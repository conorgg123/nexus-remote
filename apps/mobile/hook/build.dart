import 'dart:io';

import 'package:flutter_rust_bridge_hooks/flutter_rust_bridge_hooks.dart';

void main(List<String> args) async {
  final rustc = await _rustupWhichRustc();
  await build(args, (input, output) async {
    await FlutterRustBridgeNativeAssetsBuilder(
      cratePath: 'rust',
      extraCargoEnvironmentVariables: {'RUSTC': rustc},
    ).run(input: input, output: output);
  });
}

Future<String> _rustupWhichRustc() async {
  final result = await Process.run('rustup', [
    'which',
    '--toolchain',
    '1.96.0',
    'rustc',
  ]);
  if (result.exitCode != 0) {
    throw StateError(
      'rustup could not resolve rustc for toolchain 1.96.0: '
      '${result.stderr}',
    );
  }
  return (result.stdout as String).trim();
}
