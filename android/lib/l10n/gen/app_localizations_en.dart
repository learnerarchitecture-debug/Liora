// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class AppLocalizationsEn extends AppLocalizations {
  AppLocalizationsEn([String locale = 'en']) : super(locale);

  @override
  String get appTitle => 'Liora';

  @override
  String get tagline => 'Yours alone. Nearby.';

  @override
  String get homeSubtitle =>
      'Direct, encrypted transfer — no cloud in between.';

  @override
  String get quickTrusted => 'Trusted';

  @override
  String get quickSecurity => 'Security';

  @override
  String get quickSecuritySubtitle => 'Center & activity';

  @override
  String get receiveFiles => 'Receive files';

  @override
  String get sendFiles => 'Send files';

  @override
  String get trustedOnlyOn => 'Trusted-only on';

  @override
  String get settings => 'Settings';

  @override
  String get back => 'Back';

  @override
  String get cancel => 'Cancel';

  @override
  String get done => 'Done';

  @override
  String get storageSingleFolder => 'Single folder';

  @override
  String get storageCategoryFolders => 'Category folders';

  @override
  String get trustedNoDevices => 'No trusted devices yet';

  @override
  String get securityCenter => 'Security';
}
