import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';

/// Opaque handle to the Rust `LioraEngine`.
final class LioraEngineHandle extends Opaque {}

class EngineLoadException implements Exception {
  EngineLoadException(this.message, [this.detail]);

  final String message;
  final String? detail;

  @override
  String toString() => detail == null ? message : '$message ($detail)';
}

/// Transport abstraction over the engine's C ABI.
///
/// Both methods return raw JSON strings exactly as produced by the engine, so
/// the controller and the optional preview transport share the same contract.
abstract class EngineTransport {
  String snapshotJson();
  String commandJson(String commandJson);
  void dispose();
}

typedef _EngineNewNative = Pointer<LioraEngineHandle> Function(Pointer<Utf8>);
typedef _EngineNewDart = Pointer<LioraEngineHandle> Function(Pointer<Utf8>);
typedef _EngineFreeNative = Void Function(Pointer<LioraEngineHandle>);
typedef _EngineFreeDart = void Function(Pointer<LioraEngineHandle>);
typedef _SnapshotNative = Pointer<Utf8> Function(Pointer<LioraEngineHandle>);
typedef _SnapshotDart = Pointer<Utf8> Function(Pointer<LioraEngineHandle>);
typedef _CommandNative = Pointer<Utf8> Function(Pointer<LioraEngineHandle>, Pointer<Utf8>);
typedef _CommandDart = Pointer<Utf8> Function(Pointer<LioraEngineHandle>, Pointer<Utf8>);
typedef _StringFreeNative = Void Function(Pointer<Utf8>);
typedef _StringFreeDart = void Function(Pointer<Utf8>);

/// FFI binding for `libliora_ffi.so`.
///
/// C ABI (all symbols exported by the shared library):
/// ```c
/// LioraEngine* liora_engine_new(const char* config_json);
/// void         liora_engine_free(LioraEngine* engine);
/// char*        liora_engine_snapshot_json(LioraEngine* engine);
/// char*        liora_engine_command_json(LioraEngine* engine, const char* command_json);
/// void         liora_string_free(char* s);
/// ```
///
/// Every string returned by the engine is freed with `liora_string_free`, and
/// every string allocated on the Dart side is freed with `calloc.free`.
class FfiEngineTransport implements EngineTransport {
  FfiEngineTransport._(
    this._engine,
    this._engineFree,
    this._snapshot,
    this._command,
    this._stringFree,
  );

  static const String _androidLibrary = 'libliora_ffi.so';

  final Pointer<LioraEngineHandle> _engine;
  final _EngineFreeDart _engineFree;
  final _SnapshotDart _snapshot;
  final _CommandDart _command;
  final _StringFreeDart _stringFree;
  bool _freed = false;

  /// Loads the native library and creates an engine for [configJson].
  ///
  /// Throws [EngineLoadException] when the library or a symbol is missing, or
  /// when `liora_engine_new` returns NULL.
  factory FfiEngineTransport.open(String configJson, {String? libraryPath}) {
    final lib = _openLibrary(libraryPath);

    final _EngineNewDart engineNew;
    final _EngineFreeDart engineFree;
    final _SnapshotDart snapshot;
    final _CommandDart command;
    final _StringFreeDart stringFree;
    try {
      engineNew = lib.lookupFunction<_EngineNewNative, _EngineNewDart>('liora_engine_new');
      engineFree = lib.lookupFunction<_EngineFreeNative, _EngineFreeDart>('liora_engine_free');
      snapshot = lib.lookupFunction<_SnapshotNative, _SnapshotDart>('liora_engine_snapshot_json');
      command = lib.lookupFunction<_CommandNative, _CommandDart>('liora_engine_command_json');
      stringFree = lib.lookupFunction<_StringFreeNative, _StringFreeDart>('liora_string_free');
    } catch (error) {
      throw EngineLoadException(
        'The Liora engine library is missing an expected function.',
        error.toString(),
      );
    }

    final Pointer<Utf8> configPtr;
    try {
      configPtr = configJson.toNativeUtf8(allocator: calloc);
    } catch (error) {
      throw EngineLoadException('Could not encode the engine configuration.', error.toString());
    }

    final Pointer<LioraEngineHandle> engine;
    try {
      engine = engineNew(configPtr);
    } finally {
      calloc.free(configPtr);
    }
    if (engine == nullptr) {
      throw EngineLoadException(
        'The Liora engine could not start. Check that the app storage is writable.',
      );
    }
    return FfiEngineTransport._(engine, engineFree, snapshot, command, stringFree);
  }

  static DynamicLibrary _openLibrary(String? libraryPath) {
    try {
      if (libraryPath != null && libraryPath.isNotEmpty) {
        return DynamicLibrary.open(libraryPath);
      }
      if (Platform.isAndroid) {
        // Packaged from android/app/src/main/jniLibs/<abi>/libliora_ffi.so.
        return DynamicLibrary.open(_androidLibrary);
      }
      if (Platform.isWindows) {
        return DynamicLibrary.open('liora_ffi.dll');
      }
      if (Platform.isMacOS) {
        return DynamicLibrary.open('libliora_ffi.dylib');
      }
      return DynamicLibrary.open('libliora_ffi.so');
    } catch (error) {
      throw EngineLoadException(
        'The native engine library ($_androidLibrary) is not bundled in this build, '
        'or it failed to load on this device.',
        error.toString(),
      );
    }
  }

  @override
  String snapshotJson() {
    if (_freed) throw StateError('Engine has been disposed');
    final ptr = _snapshot(_engine);
    if (ptr == nullptr) throw StateError('Engine returned no snapshot');
    try {
      return ptr.toDartString();
    } finally {
      _stringFree(ptr);
    }
  }

  @override
  String commandJson(String commandJson) {
    if (_freed) throw StateError('Engine has been disposed');
    final cmdPtr = commandJson.toNativeUtf8(allocator: calloc);
    try {
      final ptr = _command(_engine, cmdPtr);
      if (ptr == nullptr) {
        return '{"ok":false,"error":"Engine returned no response"}';
      }
      try {
        return ptr.toDartString();
      } finally {
        _stringFree(ptr);
      }
    } finally {
      calloc.free(cmdPtr);
    }
  }

  @override
  void dispose() {
    if (_freed) return;
    _freed = true;
    _engineFree(_engine);
  }
}
