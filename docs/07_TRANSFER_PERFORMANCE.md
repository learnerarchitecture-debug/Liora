# Liora — Transfer Engine and Performance Specification

| Field | Value |
|---|---|
| Document | `07_TRANSFER_PERFORMANCE.md` |
| Status | Draft v1.0 — for approval |
| Date | 2026-12-19 |
| Related | `06_PROTOCOL_SPECIFICATION.md`, `08_STORAGE_AND_SORTING.md`, `11_TEST_AND_SECURITY_VERIFICATION.md` |

---

## 1. Goals and Hard Limits

Liora targets **wire speed** for large files: the encryption, framing, hashing, flow control, and UI must add as little as possible over a direct TCP/TLS stream, while staying memory-bounded and crash-safe.

| Goal | Target | Source |
|---|---|---|
| Overhead vs `iperf3` | ≤ 10% on the reference lab (throughput ≥ 90% of baseline) | `00-IMPLEMENTATION_PLAN.md` §7 |
| 1 GbE | ≥ 110 MB/s (≥ 88% of line rate), ≥ 90% of `iperf3` baseline | Same |
| 2.5 GbE | ≥ 250 MB/s with NVMe on both ends, 4–8 streams | Same |
| 10 GbE (stretch) | ≥ 1.0 GB/s with 8 streams and NVMe; reported honestly | Same |
| Wi-Fi 6 (2×2, 160 MHz, clean) | ≥ 85% of `iperf3` baseline; absolute floor 60 MB/s | Same |
| Android internal storage | ≥ 80% of `iperf3` baseline where CPU/storage allow | Same |
| High-RTT / high-BDP | ≥ 85% of TCP baseline; Auto streams engaged | Same |
| CPU during 1 GbE | ≤ 1 full core per side on reference i5 / modern phone | Same |
| File/folder size | 64-bit offsets; single files > 20 GB and folders > 100 GB validated | `01_PRODUCT_REQUIREMENTS.md` |
| Memory during transfer | Desktop RSS < 150 MB; Android RSS < 120 MB typical | `00`, `01` |
| Integrity | Every part verified; two-level file root verified before publish; corruption always detected | `05`, `06` |

**Physical limits are not engineering failures.** A 1 GbE link cannot exceed ~118 MB/s of TCP payload; a slow eMMC phone cannot receive faster than it writes; Wi-Fi retransmissions, AP isolation, and CPU frequency scaling cap real throughput. Benchmarks report both `iperf3` and sequential disk baselines alongside Liora results, and targets are expressed against the minimum of the two where storage is the bottleneck.

**Nothing changes file bytes.** No compression, deduplication, transcoding, encryption-at-rest of delivered files, sparse-file preservation, or archive handling. Every byte read from the source is sent verbatim inside TLS and written verbatim to the destination pending file.

---

## 2. Engine Overview

```mermaid
flowchart LR
    subgraph Sender
        Q[Manifest + part plan] --> D[Dispatcher]
        D -->|bounded work queue| R[Reader workers<br/>pread + BLAKE3 part hash]
        R --> P[Part buffer pool<br/>4 MiB each]
        P --> SC[Credit-gated stream senders 0..N-1]
        SC --> ST[(TLS data channels)]
        H[Part hash table per file] --> FR[File root combiner<br/>FileComplete]
    end
    subgraph Receiver
        RT[(TLS data channels)] --> RV[Per-stream frame readers]
        RV --> HV[Hash verify + pwrite pending temp]
        HV --> ACK[PartAck -> control channel]
        HV --> PS[Verified part/hash table]
        PS --> FP[Finalize + root verify<br/>commit pool]
        FP --> PUB[StorageAdapter publish]
    end
    ST ==> RT
    ACK -. control channel .-> SC
```

### 2.1 Async and threading model

| Component | Placement | Rationale |
|---|---|---|
| Control session actor | Tokio task with `mpsc` mailbox | Serializes state transitions, credits, tickets, resume |
| TLS control I/O | Tokio task(s) | Non-blocking; reads/writes sized envelopes |
| Data-channel TLS I/O | One Tokio task per channel (up to 8) | Parallel streams; no cross-channel locking except credit/state messages |
| File readers/hashers (sender) | Bounded blocking pool (`spawn_blocking` or dedicated workers), one part per job | Positional reads (`pread`/overlapped/seek+read) avoid blocking the runtime; BLAKE3 SIMD |
| File writers/hashers (receiver) | Blocking pool, per-part write + verify | Disk latency never stalls framing; parts write with positional I/O |
| Commit/publish pool | 2–4 blocking workers | Flush/rename/collision checks; finalization overlaps with next file's streaming |
| Progress aggregator | Core-side, coalesced ≤ 250 ms | Keeps UI at 60 fps with tiny snapshots |

- All channels are **bounded**. There is no unbounded queue of parts, manifests, or UI progress events.
- Cancellation uses a per-session `CancellationToken`; cancelling aborts socket reads/writes, wakes blocked work, discards queued buffers, and triggers cleanup.
- No lock is held across I/O. Credit and verified-part tables are owned by the session actor; workers communicate via messages.

### 2.2 Pipeline across files

Parts are flattened into one global stream ordered by `(file_index, part_index)` across the whole manifest. The sender's dispatcher issues parts of file `i+1` as soon as credits are available, even while file `i` is being finalized/published by the receiver. This is essential for folders with many small files: per-file round trips would otherwise serialize and destroy throughput.

- Data frames carry `(file_index, part_index, part_hash, payload)`; the receiver demultiplexes by file using a small map of open file contexts.
- Receivers send `FileVerified` asynchronously once each file's root passes and publish succeeds. A slow final commit does not hold credits hostage: `PartAck` is sent after the part is verified and `pwrite` completed, independent of the final flush/rename.
- The sender keeps at most one `FileComplete` outstanding per file; completion order is naturally close to file order because parts are dispatched in file order.
- There is one active transfer session per receiver at a time; multiple queued sends run sequentially. Parallel sessions to separate receivers are out of scope for v1.0.

---

## 3. Manifest and Part Plan

1. **Manifest creation (sender):** enumerate selected files/folders; skip symlinks, sockets, FIFOs, device nodes, and unreadable entries with a summary count; build relative `/` paths; cap at 10,000 entries / 4 MiB aggregate (UI warns before Connect if exceeded); compute `size`, `part_count = ceil(size / 4 MiB)`, and advisory `declared_category`/`declared_mime`/`declared_flags` hints. The hints come from a quick, bounded content sniff at manifest time (first 4 KiB plus at most 4 KiB of ZIP central-directory refinement, ≤ 8 KiB per file, skipped for empty files/directories) unioned with extension classification; they are advisory only and never replace the receiver's own arrival-time sniff (`06_PROTOCOL_SPECIFICATION.md` §8.2, `08_STORAGE_AND_SORTING.md` §4.1). Enumeration/sniffing is asynchronous, bounded in concurrency, and canceled cleanly if the user leaves.
2. **Manifest transfer:** `ManifestBegin` + `ManifestChunk` messages ≤ 64 KiB each (see `06_PROTOCOL_SPECIFICATION.md` §7.2). The receiver validates structure and computes a destination plan without writing files.
3. **Part plan:** after Accept, sender creates part jobs. `part_count` per file: `0` for zero-byte files and directories; `ceil(size / 4,194,304)` otherwise. Part `j` covers bytes `[j·4 MiB, min((j+1)·4 MiB, size))`.
4. **Hash table:** sender allocates `part_count × 32` bytes per active file for part hashes. That is 0.8 MB for a 100 GB file (25,600 parts) and 8 MB for 1 TB. The table is freed when `FileVerified` arrives.

**64-bit correctness:** offsets and sizes are `u64`; `part_index × PART_SIZE` is checked arithmetic (`u64`), and offsets are only computed after `part_index < part_count`. Tests cover files > 4 GiB, > 20 GB, and synthetic sparse 100 GB file plans without allocating data.

---

## 4. Integrity Model in the Engine

For each 4 MiB part:

1. Sender reads part `j` from the source at offset `j × 4 MiB` into a pooled buffer with a 60-byte headroom for the frame header.
2. Computes `part_hash = BLAKE3-256(part bytes)`.
3. Fills the 56-byte DATA header (including `part_hash`), copies/queues frame for the TLS data channel, and releases the buffer after the TLS writer accepts all bytes. **Sent part bytes are not retained for retransmission**; on `PartAck{CORRUPT}` the sender re-reads the part from the source (a corrupt part is rare; re-reading avoids pinning 32 MiB of buffers per stream).
4. Receiver reads one frame, checks header invariants, computes BLAKE3-256 over the payload while/after receiving, and compares to `part_hash`.
   - Match: `pwrite` to the file's pending temp at `part_index × 4 MiB`, record `(part_index, hash)` in the verified table, return credit via `PartAck{OK}`.
   - Mismatch: discard, return credit via `PartAck{CORRUPT}`. Sender increments attempt count for the part and resends if attempts < 3; on the third failure the session fails with `INTEGRITY_FAILED`.
5. Duplicate part (already verified): ignore payload, reply `PartAck{OK}` and return the credit.
6. After all parts of a file are verified, receiver computes:
   `file_root = BLAKE3(ASCII("liora/1 file root") || u64be(part_count) || u64be(size) || part_hash_0 || … || part_hash_{n-1})`
   and compares it to `FileComplete.file_root`; also checks `size`/`part_count` against the manifest. Mismatch → delete pending file, `FileVerified{status=2}`, fail session.
7. On match, the pending file is flushed, committed atomically to the final destination (see `08_STORAGE_AND_SORTING.md`), and `FileVerified{status=1}` is sent.

**Why a two-level root?** Parts arrive out of order across streams. Hashing the full file root over raw bytes would require re-reading the temp file or buffering the entire file. Hashing the ordered sequence of part hashes (with domain separation, count, and size) is collision-resistant under BLAKE3, binds order via concatenation position, avoids a second full read, and lets completion happen as soon as the last part hash is known. The receiver's verified table stores only 32-byte hashes and a bitmap/range set — about 0.8 MB per 100 GB — regardless of file size.

### 4.1 Zero-byte files and edge cases

- Empty file (`size=0`, `part_count=0`): no DATA frames; `FileComplete` with the empty-file root; receiver creates a zero-byte pending file, verifies root, commits/publishes it, and sends `FileVerified`. Empty directories are created after consent via the storage adapter.
- Last part may be any length `1..PART_SIZE`; `payload_len` in the DATA header must equal it exactly.
- A file changing during transfer: sender re-checks size/mtime before starting each file; if a part read returns fewer bytes than expected or the size changed, the file/session fails with `FILE_CHANGED`; no partial file is published.

---

## 5. Flow Control, Pause, and Resume Mechanics

### 5.1 Credits

- Each data channel (`stream_id` 0–7) starts with **8 credits**. One credit = permission to send one DATA frame (a part). Credit is consumed when a DATA frame is sent and returned when the receiver sends `PartAck` for that frame (regardless of OK/CORRUPT).
- This bounds unacknowledged parts to `8 × streams` (max 64 parts / 256 MiB of data "in flight" in the protocol sense), protecting the receiver from memory/disk write amplification and giving TCP room to pipeline.
- **Credits do not equal buffers.** The sender's memory is bounded separately by per-stream buffer slots (typically 2 × 4 MiB per active stream); buffers are freed once written to TLS, and retransmits re-read from disk. The receiver holds at most one frame buffer per stream plus write buffers. This keeps runtime RSS under the 120–150 MB budget even with an 8-part credit window.
- The receiver's `PartAck` is sent after the part is hash-verified and written to the pending file (not after final file commit). `PartAck` messages are small (≤ 64 bytes protobuf) and are coalesced only if multiple parts complete in the same event-loop turn; under normal 4 MiB parts one ack per part is negligible.
- Deadlock freedom: credits are only consumed by sender; every received DATA frame (valid or corrupt) returns exactly one credit; if a stream dies, its unacked parts are treated as unsent and will be retransmitted on another stream after reconnect/replacement. A part waiting for credit cannot be required for a credit return because credits return from already-sent parts only.

### 5.2 Pause and resume

- **Pause** (either side): sender stops dispatching new parts; already-dispatched frames are allowed to complete and be acked. When the sent-but-unacked count reaches zero, sender sends `PAUSED`; credits are back to 8 per active stream. Pausing takes at most the time to flush current in-flight parts (not a full file).
- **Resume:** any side sends `RESUME`; sender resumes dispatch from the next unsent/missing part in global order. Duplicate/stale parts are handled idempotently.
- **Cancel:** immediate stop; queued buffers dropped; data sockets closed; receiver removes incomplete pending files and sends no further parts. Complete published files from earlier in the session remain.
- Pause state survives a reconnect (see `06_PROTOCOL_SPECIFICATION.md` §10.4).

### 5.3 Reconnect/resume (engine view)

- The session actor owns epoch, resume grant, tickets, credits, and the verified/hash tables. On control loss it freezes dispatch and enters `Reconnecting`.
- After a successful `ResumeAck`, receiver sends `TransferState` (files `< first_incomplete_file` are published; per in-progress file lists merged verified part ranges). Sender discards its in-flight queue and marks verified ranges as done; it schedules only missing parts (and `FileComplete` for any file whose parts are all verified but not yet completed/verified).
- All old data channels are closed and old-epoch tickets revoked; the sender opens fresh data channels with new tickets (stream IDs 0–7) and initial credits 8.
- If grace expires, the session actor cancels all workers, closes sockets, and invokes the cleanup path; the storage adapter removes pending artifacts for that session.

---

## 6. Throughput Engineering

### 6.1 Protocol efficiency

- **Large parts, minimal per-part overhead:** 4 MiB DATA frame overhead = 5 bytes length/type + 56-byte header + TLS record headers (~0.04% at 16 KiB records) ≈ **0.0015%** app-level overhead. TCP/IP headers at MTU 1500 add ~2.7% on the wire (same as `iperf3`/any TCP flow).
- **Parallel streams:** 2–8 TCP/TLS connections to the same receiver endpoint; the kernel schedules them across CPUs and Wi-Fi aggregation/block-ack; per-stream TLS encryption parallelizes across cores. Each stream is independent, so one stalled stream does not stall others (credit window per stream).
- **No app-layer compression/encryption on top:** TLS 1.3 AEAD is the only encryption; `aws-lc-rs` uses AES-NI/AVX on x86_64 and ARMv8 crypto extensions where available (falls back to ChaCha20-Poly1305 if AES acceleration is absent/slow — cipher chosen by TLS ordering per platform).
- **Zero redundant copies where practical:** sender reads into a pooled buffer with 60-byte headroom, fills the header in place, and hands the whole frame to the TLS writer. The TLS writer produces 16 KiB records with minimal allocation. Receivers read into pooled buffers and write with positional I/O; no intermediate app-private files.
- **No per-byte syscalls:** reads/writes are 4 MiB parts or 16 KiB TLS records; control messages are small and batched only by event-loop turns.

### 6.2 Socket tuning

| Setting | Desktop (Windows/Linux) | Android |
|---|---|---|
| `TCP_NODELAY` | On | On |
| Socket send/recv buffer | Request 2–4 MiB (let OS autotune; do not clamp below OS default) | Request 1–2 MiB |
| TCP keepalive | OS default; app heartbeat is authoritative | OS default; app heartbeat |
| TLS record plaintext | rustls default 16 KiB (AEAD-friendly); no giant records | Same |
| Listener | Bind LAN address, `SO_REUSEADDR` only where safe, backlog 64 | Same |
| QoS | DSCP best-effort (default); no marking | No special QoS |

Avoid platform-specific hacks that break interoperability (no raw packet tricks, no custom congestion control). If TCP autotuning underperforms on a target OS, tune socket buffer requests and document the measurements.

### 6.3 Parallel stream policy (Auto)

`Performance → Parallel streams` options: **Auto** (default), 2, 4, 8. Advanced only.

- Automatic policy starts with **4 streams** for transfers whose manifest total is ≥ 256 MiB and **2 streams** for smaller transfers (more connections add setup cost with little benefit on tiny transfers). It caps at the number of tickets received (8) and at 8.
- During a transfer, Auto may raise the active stream count toward 8 when (a) CPU headroom exists on both ends (sender observes available cores; receiver can request/allow via ticket count; the sender chooses actual usage), (b) per-stream throughput indicates the credit window/BDP is a bottleneck (estimated `throughput × RTT` approaches the per-stream window of 32 MiB), and (c) aggregate throughput is still improving. It may lower active streams (leaving channels idle/closed) if CPU is saturated or throughput regresses, which matters on phones.
- The sender chooses how many authorized tickets to use; unused tickets stay valid until session end/epoch change and can replace a failed channel without a full reconnect. The receiver advertises 8 tickets in `DataTicketBatch` regardless, so the sender can scale up without another round trip.
- On Android, Auto defaults to at most 4 streams on devices with ≤ 4 GB RAM or ≤ 4 cores reported, and never exceeds 8. The explicit 2/4/8 override is available in Settings → Performance for testing and tuning.
- 1 GbE lab default: 4 streams. 2.5/10 GbE with NVMe: 8 streams. Wi-Fi 6: 4. These are benchmark starting points, not hard-coded per link type.

### 6.4 Windows optimizations

- Open source files with `CreateFileW(FILE_FLAG_SEQUENTIAL_SCAN | FILE_FLAG_OVERLAPPED, FILE_SHARE_READ)` through the `windows` crate; use overlapped reads via Tokio's blocking pool or IOCP-backed I/O. Avoid memory-mapping huge files (address-space/working-set behavior is less predictable; file reads stream cleanly).
- Destination pending files: created in the destination directory with `FILE_FLAG_SEQUENTIAL_SCAN`, writes positional (overlapped), `FlushFileBuffers` in the commit pool before rename. Use extended-length (`\\?\`) paths internally to avoid MAX_PATH limits; validate final display paths per `08_STORAGE_AND_SORTING.md`.
- Rename via `SetFileInformationByHandle(FileRenameInfo)` with replace disabled; handle collision by incrementing `name (n).ext` and retrying; loop bounded (e.g., 10,000) then fall back to a random suffix.
- Avoid Windows Defender real-time scanning overhead being counted as app CPU; record AV status in benchmark notes. No attempt to bypass security software.

### 6.5 Linux optimizations

- Positional reads/writes via `pread`/`pwrite` wrapped in `spawn_blocking` with `posix_fadvise(POSIX_FADV_SEQUENTIAL)`; optional `io_uring` backend is evaluated behind a feature flag after v1.0, not required for M5.
- `fdatasync` the pending file before atomic rename (`renameat2` with `RENAME_NOREPLACE` when available; collision loop otherwise); `fsync` the destination directory once per affected directory at the end (or per publish) for durability.
- Socket buffer sizes as in §6.2; no sysctl changes by the app. Document recommended `net.core.rmem_max/wmem_max` and Wi-Fi tuning only as troubleshooting notes, never silently apply.

### 6.6 Android optimizations

- **File descriptors over callbacks:** Kotlin opens source `ParcelFileDescriptor`s (Storage Access Framework, MediaStore, `ContentResolver.openFileDescriptor`) and passes the raw `fd` to Rust with ownership transferred for the open duration. Receiving likewise opens a pending MediaStore/SAF file descriptor from Kotlin and the Rust core writes directly to that fd. This avoids copying 4 MiB parts across the Flutter/FRB/Kotlin boundary. When a provider cannot supply a seekable fd, fall back to a streaming adapter (`read`/`write` callbacks) with lower throughput, documented in diagnostics.
- `flutter_rust_bridge` calls are limited to control/view-model operations; no per-part FFI. Progress events are coalesced and streamed via Rust streams (≤ 250 ms snapshots).
- Wi-Fi lock + partial wake lock are held only while a transfer is actively making progress in the foreground service; released on pause/completion/stop. CPU wakeups are minimized by blocking I/O on Tokio/worker threads, not polling loops.
- MediaStore pending item (`IS_PENDING=1`) only becomes visible after commit; `FileVerified` is sent after the final file descriptor is flushed and the pending flag cleared. `fsync` on Android FUSE can be slow; commit runs in the pool, not on the data path.
- Stream count defaults favor 2–4 on mobile to keep thermal/battery impact low; benchmark records battery temperature and throttling.

### 6.7 Small-file workloads

- Pipeline across files (no per-file round trip); directory creation is performed once per unique directory in the manifest, asynchronously before file commits where possible.
- Credits remain per-part across files; tiny files are combined in the same data-channel flow (one DATA frame per file part; each frame has its own header).
- Commit/publish concurrency bounded (2–4) so thousands of tiny files do not thrash the filesystem; final session completion waits for all `FileVerified` results.
- Benchmark includes a "many small files" case (e.g., 10,000 files averaging 100 KB) with acceptance based on files/second and no stalls, not only GB/s. Target: ≥ 500 files/s on NVMe desktop, ≥ 150 files/s on mid-range Android internal storage (tune in Phase 6; report actuals).

### 6.8 UI performance

- Speed is computed as an exponentially weighted moving average (EWMA, α = 0.2) over per-part completion bytes sampled at 500 ms; speed graph stores 120 samples (60 seconds) in memory.
- Progress events to UI are coalesced to ≤ 250 ms; the UI redraws the transfer screen from snapshots, not per-part callbacks. Beam particle count is capped; no per-byte widget rebuilds.
- Pause/resume/cancel commands take effect at the next part boundary (cancel immediate); UI disables invalid actions during transitions.

---

## 7. Benchmark Methodology

### 7.1 Baselines

- **Network baseline:** `iperf3` between the same two devices/OSes/interfaces, same direction, same duration, 4 parallel streams, window 4 MiB (`iperf3 -c <receiver> -t 60 -P 4 -w 4M`), 3 runs, median of last 30 s.
- **Storage baseline:** sequential write of a file of the same total size to the same destination volume (`fio`/`diskspd`/`dd`), 3 runs, median; record filesystem, free space, encryption (BitLocker/LUKS/FBE), and whether Defender/AV is active.
- **Effective baseline:** `min(iperf3_baseline, storage_baseline)` when storage is slower than the network; report all three numbers, never only a favorable one.

### 7.2 Workloads

| Workload | Size / shape | Purpose |
|---|---|---|
| W1 single large file | 20 GB single file | Peak throughput, 64-bit offsets, memory ceiling |
| W2 large folder | 10,000 files, ~10 GB, mixed sizes (4 KB–500 MB), nested dirs | Metadata, small-file pipeline, directory creation, collision handling |
| W3 media mix | 5 GB photos/videos/documents | Category sorting, Android MediaStore/SAF |
| W4 huge file (lab only) | 100 GB single file | 4 GB+ boundary, ETA/progress, long-run stability |
| W5 degraded network | 1 GbE + `netem` 20–40 ms RTT or shaped Wi-Fi | High-BDP Auto streams, throughput vs TCP baseline |
| W6 interruption | 20 GB transfer with control link drop at 30%/80% for 10 s, cable pull, Wi-Fi toggle | Resume, partial integrity, grace behavior |

Reference lab matrix: Windows 11 desktop (1 GbE, optional 2.5/10 GbE), Windows 10 22H2 VM/PC, Android flagship + mid-range (Wi-Fi 6), Android 10/API 29 older device if available, Linux Ubuntu 24.04 desktop (for M5), Wi-Fi 6 router (clean channel, 5 GHz/6 GHz, 160 MHz where supported), wired switch. Use the same files and destination volumes across runs; clear caches for "cold" runs and report a separate warm run.

### 7.3 Recorded metrics (per run)

| Metric | How measured |
|---|---|
| Throughput (MB/s = 10^6 bytes/s, and MiB/s) | Bytes delivered / elapsed wall time from first DATA frame to last `FileVerified`; also steady-state over last 30 s |
| `iperf3` baseline | Mbits/sec converted to MB/s; report command and version |
| Storage baseline | MB/s sequential write/read |
| App overhead | `(effective_baseline - liora_throughput) / effective_baseline × 100%` |
| CPU | Process CPU time / elapsed (cores used) on both ends; peak per core; temperature/throttling note on Android |
| RSS | Peak working set / PSS on both ends |
| Latency to first part | From Accept to first DATA frame |
| Completion accuracy | Computed roots match; count/size match |
| Retransmits / corrupt parts | Counters (target 0 on clean links) |
| Resume time | From link restore to transfer resuming |
| UI frame health | Dropped frames / jank on transfer screen during active transfer |
| Battery (Android) | %/min and temperature rise over a 20 GB transfer |

Results are stored in `docs/benchmarks/` in the repository (or release evidence bundle) with environment details and raw command output; release notes summarize honest medians and any failed targets.

### 7.4 Acceptance rules

- All P0 performance floors in §1 met on the reference lab (or an explicit, documented exception approved by the product owner with measurements).
- No run exceeds memory budgets; no UI freeze/ANR during transfer; no integrity mismatch accepted.
- Overhead measured against the effective baseline on the same hardware/OS; if storage is the bottleneck, both network and storage numbers are reported.
- Benchmarks include a run with logging disabled (default) and after resume tests to ensure no regression.

---

## 8. Tuning Knobs and Failure Handling

| Knob | Default | Range / notes |
|---|---|---|
| Parallel streams | Auto | 2 / 4 / 8 (Advanced); never > tickets or 8 |
| Part size | 4 MiB | Protocol constant in v1 (not user-tunable) |
| Credits per stream | 8 | Protocol constant in v1 |
| Worker buffer slots per stream | 2 × 4 MiB | Tuned in Phase 6; total buffer cap desktop 96 MiB, Android 48 MiB |
| Commit pool | 2 desktop / 2 mobile | 1–4; bounded |
| Progress coalescing | 250 ms | Fixed UI contract |

**Performance failure handling:** if disk write fails (ENOSPC, EIO, permission), receiver stops accepting new data channels, sends `FileVerified{3}`/`Error{STORAGE_FAILED}` for the active file, fails the session per protocol, and cleans pending artifacts. Sender stops dispatch and surfaces the mapped error. If a data channel stalls (TCP zero window) while control heartbeats continue, the sender's credit for that stream is not returned; Auto shifts new parts to other streams with credit; if all streams are stalled for 8 s with no acks, the sender treats it as a transfer stall and attempts recovery only if the control connection is also lost; otherwise it shows a slow/stalled state and allows Pause/Cancel. (A control-only stall cannot happen if heartbeats are being answered; TCP zero-window on data channels without control loss should recover on its own or be cancelled by the user.)

---

## 9. Performance Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Rustls/TLS record overhead on weak mobile CPUs | Mobile below target | `aws-lc-rs` hardware AEAD, 2–4 streams on mobile, CPU profiling; measure per-core cost early in Phase 2 |
| Disk FUSE overhead on Android (SAF/MediaStore) | Below `iperf3` baseline | Direct fd writes, sequential flags, commit off data path; benchmark documented as storage-bound |
| Many small files dominating time | Slow folder transfers | Pipeline across files, async directory creation/commit pool, bounded metadata work, dedicated test W2 |
| Windows Defender/AV scanning temp and final files | Lower throughput, CPU spikes | Document AV in benchmarks; no bypass; commit in background; test with default Defender on |
| Wi-Fi retransmissions / power save | Throughput variance | Active Wi-Fi lock during transfer, 4 streams, report median with clean-channel lab; diagnostics for poor links |
| 10 GbE requires 8 streams + NVMe + tuned buffers | Stretch target may not be met on all hardware | Stretch goal explicitly; report actual; evaluate io_uring/QUIC post-1.0 |
| Clock changes during transfer | Wrong speed/ETA or grace timing | All deadlines and elapsed time from monotonic clock; wall clock only for display |
| Sender source file modified mid-transfer | Retransmit hash mismatch / corrupted output | Re-check size before file, re-read parts on retry, fail file with `FILE_CHANGED`; never publish mismatched root |

---

*End of `07_TRANSFER_PERFORMANCE.md`.*
