import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:liora/engine/demo_transport.dart';
import 'package:liora/engine/models.dart';
import 'package:liora/theme/liora_tokens.g.dart';
import 'package:liora/utils/format.dart';

void main() {
  test('LioraSnapshot parses trust, reconnect, storage and security fields', () {
    final snap = LioraSnapshot.fromJson(<String, dynamic>{
      'phase': 'reconnecting',
      'local_alias': 'Phone',
      'local_role': 'sender',
      'download_root': '/data/inbox',
      'trusted_devices': <Map<String, dynamic>>[
        <String, dynamic>{
          'id': 'd1',
          'alias': 'Laptop',
          'phrase': 'amber-spark-42',
          'fingerprint': 'aa bb',
          'paired_at_ms': 100,
          'last_seen_ms': 200,
          'protocol_version': 1,
        },
      ],
      'trusted_only': true,
      'trust_warning': null,
      'trusted_receive': <String, dynamic>{'armed': true, 'expires_in_ms': 4200, 'port': 47825},
      'reconnecting': true,
      'reconnect_deadline_ms': 9000,
      'reconnect_restored': false,
      'storage_layout': 'single_folder',
      'can_trust_peer': true,
      'peers': <Map<String, dynamic>>[
        <String, dynamic>{
          'id': 'p1',
          'name': 'Receiver',
          'role': 'receiving',
          'offer': false,
          'can_pair': false,
          'can_trusted_receive': true,
          'caps': <String>['receive', 'trusted'],
          'port': 47825,
          'addresses': <String>['192.168.1.4'],
          'age_secs': 2,
        },
      ],
      'security': <String, dynamic>{
        'protocol_version': 1,
        'suite': 'TLS 1.3',
        'trusted_count': 1,
        'trusted_only': true,
        'identity_fingerprint': 'aa bb',
        'storage_layout': 'single_folder',
        'download_root': '/data/inbox',
        'in_memory_only': true,
        'activity': <Map<String, dynamic>>[
          <String, dynamic>{'at_ms': 123, 'kind': 'trust', 'detail': 'A device was added.'},
        ],
      },
    });

    expect(snap.hasTrustedDevices, isTrue);
    expect(snap.trustedDevices.single.alias, 'Laptop');
    expect(snap.trustedOnly, isTrue);
    expect(snap.trustedReceive.armed, isTrue);
    expect(snap.trustedReceive.port, 47825);
    expect(snap.isReconnecting, isTrue);
    expect(snap.reconnectDeadlineMs, 9000);
    expect(snap.isSingleFolder, isTrue);
    expect(snap.canTrustPeer, isTrue);
    expect(snap.peers.single.canTrustedReceive, isTrue);
    expect(snap.security.activity.single.kind, 'trust');
    expect(snap.security.inMemoryOnly, isTrue);
  });

  test('LioraColors switches palette by brightness', () {
    LioraColors.applyBrightness(Brightness.dark);
    expect(LioraColors.ink800, const Color(0xFF121A2E));
    expect(LioraColors.textPrimary, const Color(0xFFF2F5FF));
    LioraColors.applyBrightness(Brightness.light);
    expect(LioraColors.ink800, const Color(0xFFFFFFFF));
    expect(LioraColors.textPrimary, const Color(0xFF0B1020));
    LioraColors.applyBrightness(Brightness.dark);
  });

  test('formatTimestamp handles zero and real timestamps', () {
    expect(formatTimestamp(0), '—');
    expect(formatTimestamp(1700000000000), isNotEmpty);
  });

  test('DemoEngine mirrors trusted, trusted-only, storage and foreground rules', () {
    final engine = DemoEngine(alias: 'Test', downloadRoot: '/tmp/inbox');
    Map<String, dynamic> snap() =>
        jsonDecode(engine.snapshotJson()) as Map<String, dynamic>;
    Map<String, dynamic> cmd(Map<String, dynamic> c) =>
        jsonDecode(engine.commandJson(jsonEncode(c))) as Map<String, dynamic>;

    expect((snap()['trusted_devices'] as List<dynamic>).length, greaterThan(0));

    expect(cmd(<String, dynamic>{'cmd': 'arm_trusted_receive'})['ok'], isTrue);
    expect((snap()['trusted_receive'] as Map<String, dynamic>)['armed'], isTrue);
    expect((snap()['trusted_receive'] as Map<String, dynamic>)['port'], greaterThan(0));

    // Leaving the foreground auto-disarms trusted receive.
    expect(cmd(<String, dynamic>{'cmd': 'set_foreground', 'active': false})['ok'], isTrue);
    expect((snap()['trusted_receive'] as Map<String, dynamic>)['armed'], isFalse);
    expect(cmd(<String, dynamic>{'cmd': 'set_foreground', 'active': true})['ok'], isTrue);

    expect(
      cmd(<String, dynamic>{'cmd': 'set_storage', 'layout': 'single_folder'})['ok'],
      isTrue,
    );
    expect(snap()['storage_layout'], 'single_folder');

    expect(
      cmd(<String, dynamic>{'cmd': 'set_trusted_only', 'enabled': true})['ok'],
      isTrue,
    );
    expect(snap()['trusted_only'], isTrue);
    final blocked = cmd(<String, dynamic>{'cmd': 'start_offer', 'role': 'receiver'});
    expect(blocked['ok'], isFalse);
    expect(blocked['error'].toString(), contains('Trusted-only'));

    expect(cmd(<String, dynamic>{'cmd': 'set_trusted_only', 'enabled': false})['ok'], isTrue);
    expect(cmd(<String, dynamic>{'cmd': 'start_offer', 'role': 'receiver'})['ok'], isTrue);
    final afterOffer = snap();
    expect(afterOffer['phase'], 'offer');
    expect(afterOffer['offer'], isNotNull);
  });
}
