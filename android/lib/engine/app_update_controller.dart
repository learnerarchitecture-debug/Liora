import 'package:flutter/widgets.dart';

import '../platform/app_update.dart';

/// Lifecycle of the home-screen update flow.
enum AppUpdatePhase {
  /// Nothing happening; no update known (or a silent launch check found none).
  idle,

  /// A check is in flight.
  checking,

  /// The installed build is the latest.
  upToDate,

  /// A newer release is available.
  available,

  /// The APK is downloading (SHA-256 verified on completion).
  downloading,

  /// Downloaded; the package installer has been handed off / is opening.
  readyToInstall,

  /// A check/download/install problem; [AppUpdateController.errorMessage] says why.
  error,
}

/// Owns the launch-time update check and the one-tap download + install flow
/// behind the home-screen "Update available" badge.
///
/// Every network step reuses the fail-closed primitives in [app_update.dart]:
/// the release is only offered when GitHub publishes a `sha256:` digest, the
/// download is verified against that digest before the installer is opened, and
/// nothing is installed without the user tapping through Android's installer.
/// The launch check is silent — a failed check never nags or blocks the app.
class AppUpdateController extends ChangeNotifier {
  AppUpdateController();

  AppUpdatePhase _phase = AppUpdatePhase.idle;
  UpdateRelease? _release;
  String _currentVersion = '';
  double _downloadProgress = 0;
  String _errorMessage = '';
  UpdateDownloadTask? _downloadTask;
  String? _dismissedVersion;
  bool _disposed = false;
  bool _checkedOnce = false;

  AppUpdatePhase get phase => _phase;
  UpdateRelease? get release => _release;
  String get currentVersion => _currentVersion;

  /// Download completion fraction in 0..1 (only meaningful while downloading).
  double get downloadProgress => _downloadProgress;

  String get errorMessage => _errorMessage;
  bool get isChecking => _phase == AppUpdatePhase.checking;
  bool get isDownloading => _phase == AppUpdatePhase.downloading;

  /// True when a newer, non-dismissed release is available to show.
  bool get hasUpdate =>
      _phase == AppUpdatePhase.available &&
      _release != null &&
      _release!.version != _dismissedVersion;

  /// Check GitHub for a newer release. [silent] is used for the launch check so
  /// a network failure is invisible instead of raising an error state.
  Future<void> checkForUpdate({bool silent = false}) async {
    if (_phase == AppUpdatePhase.checking || _phase == AppUpdatePhase.downloading) {
      return;
    }
    _phase = AppUpdatePhase.checking;
    _errorMessage = '';
    _notify();
    try {
      final version = await getAppVersionInfo();
      _currentVersion = version.name;
      final result = await checkForLioraUpdate(version.name);
      if (_disposed) return;
      _checkedOnce = true;
      switch (result.kind) {
        case UpdateCheckKind.available:
          _release = result.release;
          _phase = AppUpdatePhase.available;
        case UpdateCheckKind.upToDate:
        case UpdateCheckKind.noReleases:
          _release = null;
          _phase = AppUpdatePhase.upToDate;
      }
    } on UpdateException catch (e) {
      if (_disposed) return;
      _release = null;
      _errorMessage = e.message;
      _phase = silent ? AppUpdatePhase.idle : AppUpdatePhase.error;
    } catch (_) {
      if (_disposed) return;
      _release = null;
      _errorMessage = 'The update check failed.';
      _phase = silent ? AppUpdatePhase.idle : AppUpdatePhase.error;
    }
    _notify();
  }

  /// One-tap action: download the release APK (verified) and open Android's
  /// package installer. The user still confirms the install on-device.
  Future<void> downloadAndInstall() async {
    final release = _release;
    if (release == null || _phase == AppUpdatePhase.downloading) return;
    final asset = release.apkAsset;
    if (asset == null) {
      _errorMessage = 'This release does not include an Android APK.';
      _phase = AppUpdatePhase.error;
      _notify();
      return;
    }
    _phase = AppUpdatePhase.downloading;
    _downloadProgress = 0;
    _errorMessage = '';
    _notify();
    final task = UpdateDownloadTask();
    _downloadTask = task;
    try {
      final file = await task.download(
        asset,
        currentVersion: _currentVersion,
        onProgress: (received, total) {
          if (_disposed) return;
          _downloadProgress = total > 0 ? (received / total).clamp(0.0, 1.0) : 0;
          _notify();
        },
      );
      if (_disposed) return;
      _phase = AppUpdatePhase.readyToInstall;
      _notify();
      final outcome = await launchApkInstaller(file.path);
      if (_disposed) return;
      switch (outcome) {
        case ApkInstallOutcome.started:
          // Handed to Android's installer; the badge stays available until the
          // user installs or dismisses it.
          _phase = AppUpdatePhase.available;
        case ApkInstallOutcome.permissionRequired:
          _errorMessage =
              'Allow "install unknown apps" for Liora in settings, then try again.';
          _phase = AppUpdatePhase.error;
        case ApkInstallOutcome.signatureMismatch:
          _errorMessage = 'This update is signed with a different key than the '
              'installed Liora. Uninstall the old build once, then try again.';
          _phase = AppUpdatePhase.error;
        case ApkInstallOutcome.failed:
          _errorMessage = 'Could not open the installer for the downloaded update.';
          _phase = AppUpdatePhase.error;
      }
    } on UpdateCancelled {
      _phase = _release != null ? AppUpdatePhase.available : AppUpdatePhase.idle;
    } on UpdateException catch (e) {
      _errorMessage = e.message;
      _phase = AppUpdatePhase.error;
    } catch (_) {
      _errorMessage = 'The update could not be installed.';
      _phase = AppUpdatePhase.error;
    } finally {
      _downloadTask = null;
    }
    _notify();
  }

  /// Abort an in-flight download.
  void cancelDownload() {
    _downloadTask?.cancel();
  }

  /// Hide the home badge for the version that is currently available.
  void dismiss() {
    _dismissedVersion = _release?.version;
    _notify();
  }

  /// True once at least one check has completed (used to avoid flashing the
  /// badge before the first launch check finishes).
  bool get hasChecked => _checkedOnce;

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _downloadTask?.cancel();
    super.dispose();
  }
}

/// Makes the [AppUpdateController] available to the widget tree and rebuilds
/// dependents whenever the update state changes (mirrors [EngineScope]).
class UpdateScope extends InheritedNotifier<AppUpdateController> {
  const UpdateScope({
    super.key,
    required AppUpdateController controller,
    required super.child,
  }) : super(notifier: controller);

  static AppUpdateController of(BuildContext context) {
    final scope = context.dependOnInheritedWidgetOfExactType<UpdateScope>();
    assert(scope != null, 'UpdateScope is missing above this widget');
    return scope!.notifier!;
  }
}
