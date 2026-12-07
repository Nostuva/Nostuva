# Local tracing and the flight recorder

The native logging entry point is `src-tauri/src/diagnostics/logging.rs`. `tracing` owns event routing through `tracing_layer.rs`; the `log` facade and the frontend log plugin are compatibility inputs. The Tauri log plugin is only the existing stdout/WebView/rotating-app-log sink. The timestamp, level/target, launch/version prefix and single `LAUNCH` JSON header are unchanged. `RUST_LOG` is not read.

## Quiet operation

- The fixed backing allocation is 2,097,152 bytes, not an event count. The circular byte buffer evicts whole UTF-8 lines. Individual messages retain the existing 65,536-byte limit and escaped physical-line format.
- Trace/debug app and ONNX events stay in RAM normally. Unrelated dependency debug/trace is disabled: storing repeated SQL text would add cost without useful, privacy-safe detail. Existing info/warning/error events still use `app.log`.
- An error event or performance-budget warning writes the current ring, including the triggering event, to `flight.log`. Events during the following ten seconds are appended. Another failure extends that window without dumping the ring again. No timer writes an empty trailing record. A later, separate failure takes a fresh snapshot.
- Flushing writes the ring's two slices directly, without allocating a second ring-sized copy. The snapshot mutex serializes failure, trace and app-log writes with archive collection.
- Rust panic capture retains the parent logger’s message, location, thread and forced backtrace and chains the preceding hook. Webview failures and webview-process termination flush local context, independently of crash-report consent.
- A fatal native signal cannot safely run this Rust subscriber. A signal that kills the process before an observable error/panic does not preserve the RAM ring. Existing native crash capture and local minidumps remain separate; no signal-handler or crash-report transport was widened for this recorder.

## Privacy boundary

New structured events keep static callsite names, numeric/boolean operational fields and the operation enum. Free-form string/debug/display fields are replaced with `[redacted]` **before** buffering. Compatibility `log` and frontend plugin-log events retain their original formatted messages and targets, including webview failure messages/stacks and panic message/location/thread/backtrace. They use the existing `format_line` rules, not the stricter structured-event filter, and gain no synthetic line-number suffix. The ingest debug event logs type/id, never the original filename.

The existing home-path redaction, newline escaping and message-size bound then apply before all sinks. Archive collection repeats home redaction. Application call sites must not interpolate titles, search text, original file names or protected-space plaintext. Arbitrary legacy error and panic payloads are not content-aware: explicitly putting private text into an Error message will retain it, as in the parent logger. The live privacy proof covers actual title/search/import workflows with meaningful diagnostic errors, not a guarantee that arbitrary error prose is scrubbed. Nothing from the recorder or trace mode is uploaded; opt-in crash sending remains stack-only. Manually saved raw minidumps can still contain private memory, as the existing UI warns.

## Performance budgets

`src-tauri/src/diagnostics/budgets.rs` owns the enum and thresholds. One completion produces one warning only when its elapsed duration exceeds its budget; otherwise it is a RAM-only debug event. Failed/early-return attachment requests still complete their guard.

| Operation | Boundary |
| --- | --- |
| `dashboard_paint` | Native `run()` entry to the first dashboard's second animation frame. Counted once per native launch, not again after a WebView reload. |
| `search_results` | SvelteKit navigation of a committed search to its results' second animation frame. No query text is transmitted to diagnostics. |
| `memory_open` | Navigation to a plain or protected memory to its detail's second animation frame. It does not wait for every lazy media decode. |
| `attachment_range` | An attachment request carrying Range through routing/read/response construction, or a protected loopback range request through authorization/decryption/response construction. No media bytes, grant or path is logged. |

Frontend timing transport accepts only the operation enum and a finite duration from zero to one hour. The native clock owns launch timing. Canceled/superseded navigations do not publish late measurements. The two attachment transports each have one guard; the protected loopback path is not missed or nested inside the custom-protocol guard.

Calibration uses the nearest-rank p95 of real operations on a Linux desktop's isolated parity plus 120-memory scale seed. UI thresholds are twice their measured p95; attachment thresholds are twice a size-scaled envelope fitted above the cold and warm p95 for both transports. The four warning cases use artificial elapsed durations in Rust tests; the UI navigation helper has an injected clock and paint scheduler.

### Linux calibration

| Operation | Samples | Measured p95 (ms) | Budget (ms, exactly 2 × p95) |
| --- | ---: | ---: | ---: |
| First dashboard paint | 30 | 2168.247 | 4336.494 |
| Committed search to painted results | 50 | 283.000 | 566.000 |
| Opening a memory to painted detail | 50 | 203.000 | 406.000 |
| Attachment range read | See size table below | See cold/warm table | Size-scaled |

The artifact was built with `bun tauri dev --release --features diagnostics-test --no-watch`: optimized native Rust, Vite-served development frontend, real WebKitGTK 2.52.6 on Linux/Xvfb, and reduced motion verified in the WebView. This is not a packaged-release frontend measurement. Startup samples use fresh native processes against a warmed Vite server, excluding its first transformation. Search samples cover ten text/tag/date/type queries; detail samples span the seeded memory types. The original 64 KiB-only range calibration was superseded after review reproduced spurious warnings on ordinary large reads. The corrected range calibration below uses the same optimized native/Vite setup and a new synthetic sealed-media fixture in this disposable library.

The range correction left these three UI thresholds unchanged.


### Corrected attachment calibration

Each request completes one guard through authorization/routing, read/decrypt and response construction. The guard uses actual returned bytes, not the requested end offset or stored original size (HEIC may serve a larger display JPEG). The protected loopback guard also accounts for a HEAD read’s Content-Length even though its response has no body. Failed and early-return requests keep the base budget. Network/socket write time is outside this boundary.

Measurements are serialized native WebView fetches on an otherwise idle Linux desktop: 100 per size and cache condition per transport, 1,600 total. Plain requests rotate the seeded JPEG, HEIC display JPEG and MP4; whole-file rows have 33/34 samples each. Protected requests use a synthetic 2 MiB sealed file through the actual loopback server; open-ended reads return its whole 2 MiB. Cold means `POSIX_FADV_DONTNEED` on only the fixture’s source/display/sealed file before each read, never a system-wide cache drop; warm repeats without eviction. It does not claim to evict SQLite metadata or kernel storage-controller caches.

| Transport / returned bytes | Samples per condition | Cold p95 (µs) | Warm p95 (µs) | Budget (µs) |
| --- | ---: | ---: | ---: | ---: |
| Plain / 65,536 | 100 | 7015 | 591 | 14096 |
| Plain / 262,144 | 100 | 7388 | 583 | 14778 |
| Plain / 1,048,576 | 100 | 7906 | 787 | 17498 |
| Plain MP4 whole / 1,172,178 | 33 | 7894 | 776 | 17926 |
| Plain JPEG whole / 3,248,531 | 34 | 9176 | 1157 | 25110 |
| Plain HEIC display whole / 3,599,398 | 33 | 9375 | 1234 | 26324 |
| Protected / 65,536 | 100 | 7048 | 229 | 14096 |
| Protected / 262,144 | 100 | 7310 | 389 | 14778 |
| Protected / 1,048,576 | 100 | 8261 | 1016 | 17498 |
| Protected whole / 2,097,152 | 100 | 9595 | 1763 | 21126 |

The common formula is `2 × (7048 + ceil(1814 × max(0, bytes − 65536) / 1048576))` microseconds. 7048 is the largest measured 64 KiB p95; 1814 µs/MiB is the upward-rounded maximum slope required to cover every measured cold/warm p95. Thus the factor of two applies to the fitted p95 envelope, not one small warm read. Keeping one conservative cold-capable envelope avoids false failure flushes without logging a cache-state guess. Arithmetic is overflow-safe; returned byte count and computed budget are numeric fields. Tests cover scaling, overflow, no warning for a large read above the small-read budget, and exactly one warning above its own scaled budget.

The failed JavaScript/new display-size assertions are retained separately, not counted as calibration rows.

## Trace mode and files

Settings → About → Diagnostics → **Trace mode** enables local verbose output for fifteen minutes. A persistent indicator links back to the setting and offers Stop. The deadline is native and monotonic; the native timer notifies the UI, and the recorder checks the deadline on every event. Trace mode is never restored from disk after a restart. The injected-clock test checks output immediately before and at the fifteen-minute boundary, not an accelerated production deadline.

Normal app logs remain five files total, at most 5,000,000 bytes each. Failure and trace output each have a current and one previous file, also at most 5,000,000 bytes each: `flight.log`, `flight.previous.log`, `trace.log`, `trace.previous.log`. Those four names alone are admitted to Save diagnostics, alongside the existing app logs and local crash dumps. Symlinks are excluded. Newly created flight/trace files are owner-readable/writable only on Unix.

Save diagnostics includes exact file sizes in `manifest.json`, the configured ring/window values and current trace status. It does not write the unflushed RAM buffer just because the app is running normally. The native save dialog, archive readback and SHA-256 verification are unchanged.

## Checks

- `cargo test --lib diagnostics::`
- `cargo test --lib attachment_protocol::`
- `cargo test --lib vault_session::`

In debug builds or the explicit `diagnostics-test` feature, `diagnostics_test_recorder` supports `detail`, `error`, `fill` and `buffer` actions for isolated tests. `diagnostics_test_panic` still provides the real worker/UI-thread panic paths. Ordinary release builds reject these test actions. Do not run them against a real library.
