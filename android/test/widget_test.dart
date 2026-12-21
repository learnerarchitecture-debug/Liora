// Smoke test for the Liora brand theme. It deliberately avoids starting the
// native engine (which requires libliora_ffi and a device), so it runs in the
// plain `flutter test` host environment.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:liora/theme/liora_theme.dart';

void main() {
  testWidgets('Liora theme renders a scaffold', (WidgetTester tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildLioraTheme(),
        home: const Scaffold(body: Text('Yours alone. Nearby.')),
      ),
    );
    expect(find.text('Yours alone. Nearby.'), findsOneWidget);
  });
}