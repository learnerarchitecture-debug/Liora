import 'package:flutter/widgets.dart';

import 'engine_controller.dart';

/// Makes the [EngineController] available to the whole widget tree and
/// rebuilds dependents whenever the engine notifies (snapshot poll, status
/// changes, import progress).
class EngineScope extends InheritedNotifier<EngineController> {
  const EngineScope({super.key, required EngineController controller, required super.child})
      : super(notifier: controller);

  static EngineController of(BuildContext context) {
    final scope = context.dependOnInheritedWidgetOfExactType<EngineScope>();
    assert(scope != null, 'EngineScope is missing above this widget');
    return scope!.notifier!;
  }
}
