# Liora — Risks and Decisions

| Field | Value |
|---|---|
| Document | `13_RISKS_AND_DECISIONS.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-20 |
| Related | `00-IMPLEMENTATION_PLAN.md`, `04_SYSTEM_ARCHITECTURE.md`, `05_SECURITY_ARCHITECTURE.md`, `06_PROTOCOL_SPECIFICATION.md`, `07_TRANSFER_PERFORMANCE.md`, `10_AUTOMATION_AND_FEATURES.md`, `11_TEST_AND_SECURITY_VERIFICATION.md`, `12_BUILD_RELEASE_AND_SIGNING.md` |

---

## 1. Purpose and Governance

This document is the consolidated decision log (ADRs) and risk register for Liora v1.0. It records what was decided, why, what was traded away, and what could still go wrong.

**Decision rules:**

- **Architecture/technical ADRs (ADR-0001 onward)** are accepted baseline decisions. Changing one requires a new or superseding ADR approved by the developer/maintainer (Ayush Gupta) and, where security-relevant, security review. Do not silently edit locked decisions in other docs.
- **Product decisions (D-01–D-13, doc 00 §2)** are owner-approved baselines. Items marked **Open** in §5 are not yet decided; they do not block Phase 0 engineering unless stated.
- **Protocol v1** behavior is normative in doc 06; this document summarizes the rationale and does not redefine wire formats.
- **Risk register** is reviewed at every phase gate (G1–G5) and before every public release. Owners are roles; the solo-developer reality means one person may hold several roles.

**ADR status values:** `Accepted` (baseline), `Superseded` (replaced by newer ADR), `Open` (pending product-owner decision).

---

## 2. Architecture Decision Log

### 2.1 Baseline ADRs (from doc 04 §12)

| ADR | Decision | Status | Consequences |
|---|---|---|---|
| **ADR-0001** | **Shared Rust core with platform-specific UI shells.** `liora-core` in Rust 2024 powers Windows, Linux, and Android; Flutter + `flutter_rust_bridge` is the Android UI shell only | Accepted | One protocol/crypto/storage implementation across platforms; FFI boundary isolated; Android Kotlin owns only OS capabilities (MediaStore/SAF, FGS, camera, Keystore, share intents) |
| **ADR-0002** | **Native Rust desktop UI (`egui`/`eframe` 0.38+ on `wgpu`)** for Windows and Linux; no Flutter, Electron, Tauri, WebView, or JS runtime on desktop | Accepted | Minimal desktop attack surface and direct core calls; AccessKit accessibility; custom GPU-drawn brand motion. Trade-off: `egui` polish/IME/accessibility gaps must be validated in a Phase 4 spike; fallback is Slint behind the same UI-agnostic core API if spike fails |
| **ADR-0003** | **TCP + TLS 1.3 with parallel data channels**; QUIC deferred post-1.0 | Accepted | Firewall/Wi-Fi friendliness and mature TLS; 2–8 data channels for throughput; TCP head-of-line blocking remains but controlled via parallel streams and credits |
| **ADR-0004** | **QR secret + SPAKE2 8-character code pairing, single-use 30 s offers, TLS 1.3 exporter channel binding** | Accepted | Strong mutual authentication without accounts; 64-way concurrent claim must yield exactly one session; uniform pre-auth failures and no offer oracle; relies on vetted RFC 9382 crate |
| **ADR-0005** | **Hybrid post-quantum cryptography:** `X25519MLKEM768` mandatory KEX in TLS 1.3; hybrid **Ed25519 + ML-DSA-65** device identity signatures; no classical-only fallback in v1 | Accepted | Harvest-now-decrypt-later protection and hybrid identity; larger handshakes/signatures and dependency on `aws-lc-rs`/vetted ML-DSA/SPAKE2 crates; pinned by ADR-0005 |
| **ADR-0006** | **Content-free app persistence; direct writes to public category folders** via storage adapters with pending temp + atomic publish | Accepted | No content/previews/filenames/history in app-private storage; Android uses MediaStore + SAF without broad storage permissions; identity keys wrapped by OS provider only |
| **ADR-0007** | **User-triggered, scope-guarded LAN Radar with no credential/payload probing** | Accepted | Lists all reachable hosts while bounding probes (ICMP + fixed TCP connect + neighbor/passive hints) to the selected private subnet; avoids offensive-tool abuse; completeness is best-effort |

### 2.2 Additional accepted ADRs

| ADR | Decision | Status | Consequences / alternatives |
|---|---|---|---|
| **ADR-0008** | **Trusted-device reconnect uses `mode = TRUSTED` in protocol v1** with mutual pinned hybrid identity bundles, `CAP_TRUSTED_RECONNECT`, foreground-only armed **Trusted receive** (`TRUSTED_RECEIVE_WINDOW_MS = 300_000`), and generic `PairFailed{1}` on any mismatch (doc 06 §6.4) | Accepted (feature priority P1) | No QR/code/Pake for trusted sessions; no TOFU—trust entries exist only after explicit opt-in following a successful QR/CODE pairing. Receiver is host/sender is connector in v1; receiver-initiated requests and background trusted receive are out of scope. Wire capability is specified in v1 so implementations interoperate and peers without the feature fail cleanly. |
| **ADR-0009** | **Dangerous-content policy and arrival-time gate.** Sender hints (`declared_category`, `declared_mime`, `declared_flags`) are advisory; preflight warning is receiver extension classification ∪ declared hints; any undisclosed dangerous flag detected by receiver sniff before publish triggers full session abort with `FileVerified{status=4}`, `Error{2015 DANGEROUS_CONTENT_DETECTED}`, `SessionComplete{FAILED}`, and deletion of all pending files (doc 06 §8.2, doc 08 §4.1/§4.3) | Accepted | Closes the "benign-looking name/declared hint hides dangerous bytes" gap while preserving explicit second confirmation for disclosed danger. Cost: a transfer can fail late when hidden danger is detected; earlier published files remain per partial-delivery policy. Unknown declared flag bits count as danger for preflight warning only. |
| **ADR-0010** | **Offline, manual updates through the project's public GitHub repository; no update checker, no telemetry, no WAN egress in product code** (doc 00 D-10, doc 01 FR-OFF-04, doc 12) | Accepted | App performs zero update/network calls; users verify and install signed releases manually. Trade-off: users do not receive automatic security updates and must revisit the repository; mitigated by release advisories and clear verification instructions. |
| **ADR-0011** | **Default-folder writes are direct and category-sorted; Single-folder mode / ask-each-time / per-category overrides are P1 and stay inside user-chosen roots** (doc 08 §3) | Accepted (Single-folder P1) | v1.0 always uses OS Known Folders/MediaStore/XDG with `Liora` subfolders; Android Documents via optional SAF. Relocation on category-only mismatch re-checks space/permission and never overwrites. |
| **ADR-0012** | **Android scoped storage only:** MediaStore with `IS_PENDING` for standard categories, SAF for optional Documents/single-folder trees; no broad storage permissions; Android backup disabled | Accepted | Requires scoped-storage adapters and orphan sweep patterns; prevents accidental cloud backup of wrapped keys/trust/settings and keeps user content out of app-private storage. |
| **ADR-0013** | **Automation is local-only, off by default, and never bypasses consent/danger gates** (doc 10) | Accepted | Auto-accept only for `mode=TRUSTED` sessions with no disclosed/unknown danger flags, matching trusted device and rule; auto-open folder never opens files and is suppressed for flagged sessions; wait-for-files is a 5-minute foreground armed window. |
| **ADR-0014** | **Working brand “Liora” with “The Seal and the Spark” identity and “Yours alone. Nearby.” tagline**, subject to trademark/domain clearance in Phase 0; rename procedure centralized in brand assets/tokens | Accepted (clearance pending) | Brand rollout proceeds under working name; if clearance fails, single-token rename before public listings; internal codename usable during development. |
| **ADR-0015** | **Platform support:** Android 10+ (API 29+, target API 37), Windows 10 22H2+/11 x64, Linux x86_64 (Ubuntu 22.04+/24.04, Debian 12+, Fedora 40+) at M5; Windows ARM64 timing open | Accepted | Covers current devices incl. Android 17 `ACCESS_LOCAL_NETWORK`; avoids legacy storage; Linux joins after Android + Windows v1.0. Trade-off: older Android 9 and Windows 8/32-bit unsupported. |
| **ADR-0016** | **English first, localization-ready from day one; Hindi is the first additional locale (P1)** | Accepted | ICU MessageFormat, no hard-coded strings, RTL-safe layouts; Hindi ships after v1.0 core with bundled fonts/resources, no runtime downloads. |
| **ADR-0017** | **Verification and release gates G1–G5, independent external security review before v1.0, signed artifacts + SBOM + checksums + provenance** (doc 11, doc 12) | Accepted | Public release requires zero open Critical/High findings, WAN-blocked privacy run, performance evidence, accessibility pass, and signed verified artifacts; adds schedule/budget dependencies. |

### 2.3 Mapping from locked product decisions (doc 00 §2)

| ID | Locked decision (summary) | ADR / spec home |
|---|---|---|
| D-01 | Working brand Liora, pronunciation, origin “my light”, tagline | ADR-0014, doc 02, doc 13 §6 |
| D-02 | Rust 2024 core + native Rust desktop (`egui`/`eframe` on `wgpu`) + Flutter Android only | ADR-0001, ADR-0002 |
| D-03 | TLS 1.3 + parallel data channels, hybrid `X25519MLKEM768`, no custom crypto | ADR-0003, ADR-0005, doc 06 §3 |
| D-04 | Single-use 30 s offer, QR 256-bit secret or 8-char SPAKE2 code, host monotonic TTL | ADR-0004, doc 06 §2/§5/§6 |
| D-05 | Sender→receiver-only payload; explicit receiver Accept | ADR-0003/0006, doc 06 §7 |
| D-06 | No content/previews/filenames/history in app-private storage; only keys/settings/trust | ADR-0006, ADR-0012, doc 08 §2 |
| D-07 | Received files in OS default/public folders, auto-sorted by content; MediaStore + SAF | ADR-0006, ADR-0011, ADR-0012, doc 08 §3–4 |
| D-08 | LAN Radar lists all reachable hosts, consent-based, rate-limited, passive-friendly, no data reads | ADR-0007, doc 09 §3 |
| D-09 | First contact always live QR/code offer; trusted reconnect optional P1 | ADR-0008, doc 06 §6.4 |
| D-10 | Updates via public GitHub repo; app offline, no update checker/telemetry | ADR-0010, doc 12 |
| D-11 | Android 10+/API 37, Windows 10 22H2+/11 x64, Linux x86_64 M5+ | ADR-0015 |
| D-12 | English first, localization-ready, Hindi first additional locale | ADR-0016 |
| D-13 | Developer/maintainer Ayush Gupta; official source/updates public GitHub repo (URL later) | ADR-0010, doc 00 §1, doc 12 |

---

## 3. Consolidated Risk Register

**Rating key:** Likelihood `Unlikely` / `Possible` / `Likely`; Impact `Low` / `Medium` / `High` / `Critical`; Rating is impact-led judgment, not a simple product. Owners are roles. Trigger/contingency tells the team when and how to act.

### 3.1 Delivery, platform, and performance risks

| ID | Risk | Likelihood | Impact | Rating | Owner | Mitigation | Trigger / contingency |
|---|---|---|---|---|---|---|---|
| R-01 | Android 17 `ACCESS_LOCAL_NETWORK` runtime permission and OEM background killers break discovery/transfer | Likely | High | **High** | Android lead | Target API 37; declare permission; contextual rationale before first pairing/Radar; foreground service with notification; pause/resume; test on OEM devices | Denial rate or OEM kill observed in beta → improve onboarding rationale, add diagnostics, foreground-resume prompts; never bypass permission |
| R-02 | Android 15+ 6-hour `dataSync` FGS limit interrupts very long slow-link transfers | Likely | Medium | **Medium** | Android lead | Foreground UI resets window; pause gracefully when limit hit, notify and let user resume in foreground; W4 long-run test | Limit hit during bench/lab → pause + clear resume notification; document limitation in help |
| R-03 | Windows firewall / Public network profile blocks discovery or transfer (“can’t find device”) | Likely | High | **High** | Desktop lead | Installer optional Private-profile program rule scoped to local subnet; in-app firewall/profile diagnostics and settings link; clean-VM tests | Public profile or blocked rule detected → guided repair prompt (narrow `runas` for firewall only); never silently change profile |
| R-04 | Throughput below wire-speed targets, especially high-BDP/high-bandwidth links | Possible | Medium | **Medium** | Core/perf lead | Parallel streams, credit window 8 parts/stream, tuned buffers, Auto 2–8 streams, `iperf3`-anchored benchmarks from Phase 2 | Benchmarks miss P0 floor → profile TLS/I/O, tune worker/commit pools, evaluate io_uring/overlapped I/O; report any product-owner exception honestly |
| R-05 | `egui` UI gaps: IME, complex text, screen-reader semantics, visual polish vs Flutter | Possible | Medium | **Medium** | Desktop lead | AccessKit enabled from start; semantic widgets/labels; 2-week Phase 4 UX spike; Narrator/keyboard/DPI tests; fallback Slint behind UI-agnostic core API if spike fails | Spike or a11y smoke fails → switch desktop UI shell via new ADR; core/protocol unchanged |
| R-06 | SPAKE2 RFC 9382 crate gap or immature PQC tooling (ML-DSA) | Possible | High | **High** | Core/crypto lead | Phase 1 crypto spike with RFC 9382 vectors; use vetted crates (`aws-lc-rs`, pinned ML-DSA crate) and test vectors TV-02/TV-04; ADR for each crate | No acceptable SPAKE2 crate → build thin vetted wrapper around audited implementation or QR-only fallback for manual code as last-resort product-owner ADR; ML-DSA crate failure → evaluate alternate FIPS 204 crate before release |
| R-07 | “Liora” trademark/domain conflict or clearance delay | Possible | Medium | **Medium** | Product owner / maintainer | Start clearance in Phase 0 (classes 9 and 42, domains); working name usable during development; brand tokens centralized | Clearance blocked before public listing → execute rename procedure in doc 02 §8 / brand README; regenerate brand exports and docs references |
| R-08 | LAN Radar perceived/abused as offensive port scanner or triggers legal/reputational concern | Unlikely | High | **High** | Product owner / security lead | Strict scope guard, user-triggered, fixed probe set, no banners/credentials/payload, safety notice, packet-capture evidence, external review | Any out-of-scope packet or copy issue → stop-ship bug; disable affected probe method via config/build until fixed |
| R-09 | Scope creep (Radar, automation, P1 features) delays first APK + Windows installer (M2) | Likely | Medium | **High** | Product owner / maintainer | P0/P1/P2 gates; M2 milestone fixed at Week 11–12; Radar and automation cannot block core send/receive loop; weekly scope review | M2 forecast slips >1 week → cut P1 work, defer to v1.1, keep only P0 acceptance scope |
| R-10 | External security review finds Critical/High issues late | Possible | High | **High** | QA/security lead | Internal threat-model review, fuzzing from Phase 1–2, early external design review if budget allows, RC freeze buffer before M4 | Critical/High found → block release, remediate + retest, re-run affected gates; adjust release date rather than ship open High |
| R-11 | External review budget/vendor unavailable at M4 | Possible | Medium | **Medium** | Product owner | Approve budget early (Phase 0/1); shortlist reviewers; scope defined in doc 11 §13 | Budget delayed → schedule review as soon as approved; public release waits (G4 requires review) |
| R-12 | Signing key compromise, stolen CI secret, or tampered release artifact | Unlikely | Critical | **High** | Release manager | HSM/KMS/offline keys, separate build/sign jobs, protected environment + reviewers, pinned actions, short-lived credentials, attestations, checksums, rotation and compromise runbook (doc 12 §7.4) | Suspected compromise → stop distribution, publish advisory with hashes, revoke/rotate keys, rebuild clean, verify on clean VMs before re-release |
| R-13 | Android FUSE/SAF/storage overhead makes transfers look slow versus `iperf3` | Likely | Medium | **Medium** | Android + core leads | Direct fd writes, sequential flags, commit off data path, SAF tree storage; report storage baseline with all benchmarks; W3/W5 tests | Android below floor → document storage-bound baseline, optimize commit pool/buffers; do not claim network speed beyond evidence |
| R-14 | Many-small-file workload dominated by metadata/directory creation | Possible | Medium | **Medium** | Core lead | Pipeline across files, async dir creation, commit pool 1–4, bounded queues, dedicated W2 benchmark | W2 overhead high → batch directory creation, tune commit pool, cap metadata concurrency; report measured limits |
| R-15 | Antivirus scanning, Wi-Fi retransmissions, or power-save cause throughput variance | Possible | Low | **Medium** | QA/perf lead | Report medians over 3 runs with AV/filesystem state recorded; Wi-Fi lock during transfer; clean-channel lab; diagnostics graph | High variance in release bench → extend runs, report range and environment honestly; do not disable user AV |
| R-16 | Sender source file modified/deleted mid-transfer | Possible | Low | **Medium** | Core lead | Re-check size/mtime at start; re-read parts on retry; hash mismatch/read failure → `FILE_CHANGED`, no publish of mismatched root | Modification detected → fail file/session with `FILE_CHANGED`, clean pending, UI prompt to reselect source |
| R-17 | Very large transfer or Windows long paths exceed filesystem/API limits | Possible | Medium | **Medium** | Core + desktop leads | 64-bit offsets, long-path-safe Win32 APIs, preflight free space `max(512 MiB, 5%)`, W4 100 GB lab test, path sanitizer depth/length caps | Write failure/ENOSPC → `STORAGE_FAILED`/`FileVerified{3}`, cleanup pending, earlier published files remain; fix API path handling if reproducible |

### 3.2 Security, privacy, and residual risks

| ID | Risk | Likelihood | Impact | Rating | Owner | Mitigation | Trigger / contingency |
|---|---|---|---|---|---|---|---|
| R-18 | Undisclosed dangerous file (benign name/declared hints) delivered as benign | Possible | High | **High** | Core/security lead | Arrival-time sniff gate blocks before publish with error 2015; deletes all pending for session; deletes pending on first detection or container refinement; D-01–D-12 tests/fuzzing | Arrival gate bypass found → stop-ship S1, add regression test, external review retest; never auto-open/execute received files |
| R-19 | Path traversal, ADS/reserved names, bidi spoofing, symlink traversal, collision overwrite | Possible | High | **High** | Core/storage lead | Strict relative path validation, component sanitizer, resolved-root checks, no symlink following, atomic no-replace publish, hostile corpus + fuzz target 8 | Escape or overwrite found → S1 security fix, audit published versions, add corpus case, retest desktop + Android adapters |
| R-20 | Signing/verification bypass or malicious update delivered via unofficial channel | Unlikely | Critical | **High** | Release manager / product owner | Official public GitHub repo only; signed artifacts + checksums + attestations; no in-app updater; release notes explain verification; manual update instructions | Unofficial binary/link discovered → publish advisory, clarify official source, rotate keys only if compromise indicated |
| R-21 | Delivered files are plain user files at rest (no app-level at-rest encryption) | Certain | Medium | **Medium (accepted)** | Product owner | Explicit boundary in privacy policy/help/About; rely on OS full-disk encryption (BitLocker/LUKS/Android FBE) when enabled; app lock gates UI only; no claim of at-rest encryption | User expectation mismatch reported → improve in-app copy/onboarding; do not bolt on ad-hoc file encryption without ADR/UX redesign |
| R-22 | Malware running as same OS user, rooted/jailbroken device, compromised OS keystore, keyloggers, or hardware side channels | Likely (outside boundary) | Critical | **High (accepted/delegated)** | Product owner | Out of scope; OS account security, FDE, endpoint protection, hardware keystore; no plaintext key persistence; least privilege | Compromise of this class → document as OS compromise, not Liora vulnerability unless app worsens impact; still review for hardening opportunities |
| R-23 | QR/code physically photographed by nearby person during 30 s window | Possible | Medium | **Medium (accepted)** | Product/security | 30 s single-use TTL, atomic first claim, optional verification phrase, no clipboard copy, capture shield, user education “don’t show codes to untrusted people” | Observed misuse → re-emphasize verification phrase; consider shorter TTL only via ADR (30 s is locked) |
| R-24 | Malicious LAN peer intentionally burns visible offer with 5 bad code attempts | Likely | Low | **Medium (accepted)** | Core lead | Rate limits/backoff, 5-attempt lock, one-tap “New code”; DoS on shared media is unavoidable; QR mode unaffected by code guessing | Repeated burn observed → user generates new code/uses QR; add diagnostics only, no availability guarantee |
| R-25 | 8-character code has only 40 bits of entropy | Certain | Medium | **Medium (accepted with controls)** | Core/security | Live 30 s TTL, 5 attempts, per-IP/global rate limits, SPAKE2 + exporter binding; QR offers 256-bit secret; never reuse code | Online guessing attempt detected → rate-limit/lock, security activity warning; no offline verifier added |
| R-26 | Platform capture-exclusion APIs ignored by some Windows 10/GPU drivers or Wayland compositors | Possible | Low | **Medium (accepted)** | Desktop/Android leads | Best-effort `WDA_EXCLUDEFROMCAPTURE`/`FLAG_SECURE`; background/lock revokes offers; 30 s TTL; no code in notifications/clipboard/logs | Capture still possible on a device → document limitation, rely on TTL/revocation; consider platform-specific guidance |
| R-27 | Radar misses sleeping/stealth/firewalled hosts; AP/client isolation hides peers | Likely | Low | **Medium (accepted)** | Product/core | Honest “reachable hosts” framing; ICMP/TCP/passive fallbacks; client-isolation and partial-result diagnostics; no false “no devices exist” claims | High false-negative reports → improve diagnostics/copy; do not add aggressive probes (would violate ADR-0007) |
| R-28 | FAT/exFAT destinations cannot store Mark-of-the-Web | Likely | Low | **Medium (accepted)** | Core lead | Danger-type warnings and no auto-open/extract still apply; UI/diagnostics note MOTW unavailable on that filesystem | User asks why MOTW missing → help article explains filesystem limitation; exFAT remains supported |
| R-29 | 10 GbE stretch target not met on all hardware | Possible | Low | **Medium (accepted)** | Core/perf lead | Treated as stretch; 8 streams + NVMe tuning; report actual numbers honestly; evaluate io_uring/QUIC post-1.0 | Stretch missed → report in benchmark summary; no P0 floor blocked (1/2.5 GbE floors remain mandatory) |
| R-30 | Android OEM/older-device performance, 200% text, or accessibility regressions slip through | Possible | Medium | **Medium** | Android lead / UX | Device matrix incl. mid-range and API 29; 200% font/pseudo-locale tests; TalkBack smoke each RC; 48 dp targets | Regression found in RC → block release for accessibility/P0; fix layout/performance before M4 |

### 3.3 Residual risks explicitly accepted

The following risks are accepted/delegated with no further app-level mitigation planned for v1.0 (aligned with doc 05 §13):

- Physical coercion, compromised OS/root/jailbreak, same-user malware reading decrypted buffers or user folders (R-22).
- Delivered files at rest are protected only by OS full-disk encryption if the user enables it (R-21).
- Shared-medium DoS (offer burning, Wi-Fi jamming, AP isolation) cannot be prevented; recovery is a new code/hotspot (R-24, R-27).
- Best-effort screen-capture exclusion varies by OS/driver/compositor (R-26).
- FAT/exFAT cannot store MOTW (R-28); 10 GbE is a stretch goal (R-29).
- 40-bit code relies on live TTL/attempt/rate-limit controls; QR is the high-entropy alternative (R-25).
- Some devices do not answer ICMP/TCP and Radar honestly reports reachable hosts only (R-27).

---

## 4. Risk Review Process

| Moment | Review | Output |
|---|---|---|
| Phase 0 (Week 1) | Baseline register; assign owners; confirm open decisions | Initial risk acceptance in project log |
| Phase gate G1–G3 | Re-score active risks; add new technical findings from fuzzing/benchmarks/spikes | Updated Likelihood/Impact/ratings; ADRs for design changes |
| Before RC / G4 | Full review incl. external review findings, privacy run, performance report, supply chain | Release-blocking list; documented exceptions/risk acceptances |
| Before public release | Confirm checklist in doc 12 §9 and zero open Critical/High | Signed release approval |
| Post-release / incident | Update register and publish advisory if security-relevant | Patch release + lessons learned; new ADR if design changes |

Risk status changes are recorded in the repository's project log/issue tracker; security advisories follow doc 05 §12 and doc 14 §4.

---

## 5. Open Product-Owner Decisions and Inputs

These are not engineering blockers for Phase 0 but must be resolved by the listed milestone. They mirror doc 00 §11 and are tracked here as open items.

| # | Decision / input | Needed by | Recommended default | Current status |
|---|---|---|---|---|
| 1 | Approve working brand **Liora** and tagline, and authorize trademark/domain clearance | Phase 0–1 | Approve; clear before public release | Open (working baseline in use) |
| 2 | Distribution channels beyond direct downloads (Google Play, Microsoft Store) | Phase 0 (direction); before public release | Direct APK + direct signed Setup `.exe` for v1.0; stores deferred | Open |
| 3 | License model for Liora source/binaries (proprietary vs. open source such as GPL-3.0, Apache-2.0, or MPL-2.0) | Before public release | Decide in Phase 0; docs assume no project license file yet; third-party notices ready | Open |
| 4 | Code-signing ownership and custody (Android keystore, Windows cert/Azure Trusted Signing, Linux release key) | M2/M4 | Owning entity holds keys in HSM/KMS/offline vault; CI uses protected signing environment | Open |
| 5 | First locales after English | Phase 3 | Hindi as first additional locale (P1) | Open (baseline: Hindi) |
| 6 | External security review budget and vendor | Phase 1/6 | Approve independent review before v1.0 public release | Open |
| 7 | Windows ARM64 timing | Phase 4 | x64 first; ARM64 follow-up | Open |
| 8 | Repository: https://github.com/learnerarchitecture-debug/Liora (provided) | Security mailbox + signing fingerprints: before first public release | Provide when repository/environment is public; no placeholders in public releases | Open |

---

## 6. Change Log

| Date | Change | Owner |
|---|---|---|
| 2026-12-19 | Baseline ADR-0001–0007 and product decisions D-01–D-13 recorded across doc 00/04/06 | Developer/maintainer |
| 2026-12-20 | Added ADR-0008 trusted reconnect, ADR-0009 dangerous-content gate, ADR-0010 offline updates, ADR-0011/0012 storage/Android scoped storage, ADR-0013 automation, ADR-0014 brand, ADR-0015 platform, ADR-0016 localization, ADR-0017 verification/release; consolidated risk register R-01–R-30 and open decisions | Developer/maintainer |

---

*End of `13_RISKS_AND_DECISIONS.md`.*
