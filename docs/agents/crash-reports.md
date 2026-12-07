# Crash reports

## Consent and data boundary

Settings → About → **Send crash reports** is a device-local opt-in, off by default. Rust owns it in `src-tauri/src/diagnostics/crash_reports.rs`; the independent `src-tauri/crates/crash-reports/` crate owns capture, the typed protocol, queue and transport. Consent is the literal `true` or `false` in `app_local_data_dir/crash-reports/consent`, not a synced preference. Missing or invalid consent means off. No HTTP client, sender thread or native crash handler is started while off. Error hooks are inert until consent is on.

Turning reporting off stops and joins the sender, detaches the native handler, kills and waits for its reporter, commits the off state, and deletes the entire queue and all retained local raw dumps. An already-running HTTP request can finish before the switch confirms off (timeout: 10 seconds); a received report cannot be recalled. No later queued report can be sent after disable returns. A failed deletion is reported, not presented as a successful save. The queue holds at most 20 events; one attempt is made every five seconds, failed connections/5xx/429 stay queued, and permanent 4xx rejections are discarded. Every queued file is decoded and validated again before sending. Reports are bounded to 128 KiB, 64 frames and 512 modules.

A new allowlisted DTO is the only network representation. It contains event ID, fixed crash class, frame addresses (with per-frame module bases), app bundle source locations for JavaScript, module basenames/build identities, architecture, app release and `dev`/`release` environment. Original panic/error messages and dynamic function names are deliberately discarded: home redaction alone cannot make arbitrary note text safe. JavaScript locations are accepted only from the app's immutable bundle directories; URL queries/fragments and absolute paths are removed. Test builds also accept relative Vite `src/` code locations. No note/title/query, personal attachment name, environment variables, thread names, registers, memory, logs, context, breadcrumb, request metadata or attachment can be serialized. Unknown fields are rejected at every nesting level. The separate debug-file upload can supply source names on the server; those files are build artifacts, never runtime memory.

The public client DSN lives in `src-tauri/crash-report-config.json`. Android uses the same bundled WebPKI roots as the app's existing HTTP client, avoiding the platform verifier's uninitialized JNI path. Only the fixed HTTPS origin `crash.nostuva.com` and numeric JSON store endpoint are permitted. Proxy inheritance and redirects are disabled. There is no envelope, minidump, log, metrics, session or performance sender. Only Sentry's non-client debug-image enumeration utility is linked, with default features off; no SDK transport or integration may be added.

## Native capture and local diagnostics

Desktop capture uses crash-handler 0.8.1 and minidumper 0.11.0. The same executable's `--nostuva-crash-reporter` mode runs before Tauri initialization, in a separate process. The fault callback only uses preconnected minidumper IPC; it never logs, allocates a report or performs HTTP. Linux explicitly grants ptrace access to that reporter PID, not to all processes. A heartbeat/disconnection timeout ends the reporter when its parent exits; disabling explicitly kills and waits for it.

The reporter writes a private local dump and immediately unwinds the crashing thread with rust-minidump 0.27.0 and `debuginfo-unwind`, using the local binaries' unwind tables. It projects only frames and module metadata into the validated queue, then exits. The main app sends that event on its next launch if consent is still on. A projection failure never falls back to uploading a dump. Keep matching local binaries available until projection has finished. Missing unwind data, damaged stacks, OOM and reporter failure can prevent a usable report.

Raw dumps stay in `app_local_data_dir/crash-reports/dumps/`, with at most three retained captures while reporting stays enabled; opting out deletes them. On Unix the directory is 0700 and files are 0600. **Save diagnostics** explicitly includes up to three local dumps (64 MiB each) alongside the existing logs and manifest. Its UI and manifest warn that dumps can contain private memory; the archive is saved locally and never automatically uploaded. This manual export is a different privacy boundary from automatic reporting.

| Platform | Captured | Not captured |
| --- | --- | --- |
| Linux | Rust panics, uncaught JavaScript errors/rejections, app-process native crashes; WebKitGTK process termination notification | Native stacks of separate renderer/GPU/helper processes |
| macOS | Same app-process capture using Mach/minidumper; WK navigation delegate termination is chained to record a notification | Helper stacks, OS-owned kills/OOM without a crash callback; native device runtime proof is separate from a compile check |
| Windows | Same app-process capture using Windows exception/minidump facilities; WebView2 ProcessFailed records exits (not mere renderer unresponsiveness) | Helper stacks; a cross-check does not prove packaged runtime/ACL behavior |
| Android | Rust panics and uncaught JavaScript errors/rejections | Native Android crashes/tombstones and renderer-native stacks; separate work |
| iOS | Bounded libSystem panic-address capture and the shared JavaScript hooks | Panic addresses lack image bases for GlitchTip symbolication. See [iOS simulator](run-and-debug.md#ios-simulator) |

GlitchTip 6.x requires module bases in each native frame, not just `debug_meta.images`. Its known cross-module resolver limitation can assign app names to system-library frames; do not treat those names as a correct complete stack. Native instructions from rust-minidump are already call-site adjusted and are not decremented again. Use `--remap-path-prefix` in release verification/builds so uploaded debug files do not disclose absolute build paths.

## Verification

```
cargo test --manifest-path src-tauri/crates/crash-reports/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml --lib diagnostics::
cargo run --manifest-path src-tauri/crates/crash-reports/Cargo.toml --example transport_probe
```

The loopback transport test captures an actual HTTP body, compares it byte-for-byte with the validated DTO, holds the response open to prove the capture lock is not held during HTTP, and verifies the queue drains. The health probe sends no event or credentials.

For controlled live verification use a private XDG profile and `bun tauri dev --release --features diagnostics-test --no-watch` on a dedicated Vite port. `diagnostics-test` is non-default and must never be shipped: it labels all events `dev`, uses the dev identifier, enables the debug-only panic/native triggers and captures outbound body bytes locally under `crash-reports/sent/`. Its only seed-control extension is the dev-directory **check** needed for the inspection bridge; release seeding remains refused. `NOSTUVA_CRASH_TEST_PAUSE_SEND=1` holds test reports in the queue for the disable check. The native SIGSEGV trigger is Linux x86_64 only. Save the exact binary/debug file and their build IDs, strip the test executable while stopped, restart without recompiling, and require a real signal exit plus server function/file/line readback. `diagnostics_test_panic` with `{mainThread:false}` tests a worker panic; `diagnostics_test_native_crash` faults in `known_native_crash`.

Live acceptance must check a canary placed in an actual note title, an active search, an imported file name, the controlled process environment and memory against the exact outbound bodies (raw, hex, base64, UTF-16LE/BE). Keep only the allowlisted bodies, API readbacks, screenshots and summarized assertions as shareable evidence, never a raw dump, browser session or entire app profile. Delete the test issues on the server afterwards.
