import 'package:flutter_test/flutter_test.dart';
import 'package:liora/platform/app_update.dart';

UpdateRelease _release(List<UpdateAsset> assets) => UpdateRelease(
      tag: 'v0.2.0',
      version: '0.2.0',
      title: 'Liora 0.2.0',
      notes: '',
      htmlUrl: lioraReleasesPageUrl,
      assets: assets,
    );

void main() {
  group('LioraVersion', () {
    test('detects newer stable versions', () {
      expect(isNewerLioraVersion('v0.2.0', '0.1.0'), isTrue);
      expect(isNewerLioraVersion('0.1.0', '0.1.0'), isFalse);
      expect(isNewerLioraVersion('v0.0.9', '0.1.0'), isFalse);
      expect(isNewerLioraVersion('v1.0.0', '0.9.9'), isTrue);
      expect(isNewerLioraVersion('v0.10.0', '0.9.9'), isTrue);
    });

    test('orders prereleases before the matching stable release', () {
      expect(isNewerLioraVersion('v0.1.0-beta.1', '0.1.0'), isFalse);
      expect(isNewerLioraVersion('v0.1.0', '0.1.0-beta.1'), isTrue);
      expect(isNewerLioraVersion('v0.1.0-beta.2', '0.1.0-beta.1'), isTrue);
      expect(isNewerLioraVersion('v0.1.0-beta.10', '0.1.0-beta.2'), isTrue);
    });

    test('ignores build metadata and rejects unparseable tags', () {
      expect(isNewerLioraVersion('v0.1.0+5', '0.1.0'), isFalse);
      expect(isNewerLioraVersion('v0.1.1+2', '0.1.0+1'), isTrue);
      expect(isNewerLioraVersion('nightly', '0.1.0'), isFalse);
      expect(isNewerLioraVersion('v0.2.0', 'garbage'), isFalse);
    });
  });

  group('UpdateRelease.apkAsset', () {
    test('prefers a universal APK over split APKs', () {
      final release = _release(const <UpdateAsset>[
        UpdateAsset(name: 'Liora-0.2.0-arm64-v8a.apk', url: 'https://example.test/a.apk', size: 10),
        UpdateAsset(name: 'Liora-0.2.0-universal.apk', url: 'https://example.test/u.apk', size: 20),
        UpdateAsset(name: 'Liora-Setup-0.2.0-x64.exe', url: 'https://example.test/s.exe', size: 30),
      ]);
      expect(release.apkAsset?.name, 'Liora-0.2.0-universal.apk');
    });

    test('picks the version-matching APK when no universal build exists', () {
      final release = _release(const <UpdateAsset>[
        UpdateAsset(name: 'Liora-old-arm64.apk', url: 'https://example.test/o.apk', size: 10),
        UpdateAsset(name: 'Liora-0.2.0-arm64.apk', url: 'https://example.test/n.apk', size: 20),
      ]);
      expect(release.apkAsset?.name, 'Liora-0.2.0-arm64.apk');
    });

    test('returns null when the release has no APK asset', () {
      final release = _release(const <UpdateAsset>[
        UpdateAsset(name: 'Liora-Setup-0.2.0-x64.exe', url: 'https://example.test/s.exe', size: 30),
      ]);
      expect(release.apkAsset, isNull);
    });
  });
}
