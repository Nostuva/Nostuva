---
verified: 9b7f37f
---

# Run and debug

## Gates

```bash
bun run lint        # scripts/lint.ts: prettier --check src, then every scripts/check-*.ts
bun run check       # svelte-kit sync + svelte-check
bun run build       # vite build (static adapter → build/)
bun run format      # prettier --write src
(cd src-tauri && cargo test <module>)                            # the Rust tests of the module you changed
(cd src-tauri && cargo check --features sync-probe --examples)   # the sync probe harness is not part of `cargo test`; check it after sync or Cargo changes
```

On macOS with CMake 4, export `CMAKE_POLICY_VERSION_MINIMUM=3.5` before the desktop Rust gates. The bundled `audiopus_sys` Opus sources otherwise fail CMake's removed pre-3.5 policy compatibility check. This is CMake's documented external setting; no registry edit is needed. On an 8 GB Mac, run cargo commands one at a time with `CARGO_BUILD_JOBS=4` and stop the simulator/dev app first.

## Parallel dev apps and test libraries

- **Every dev server uses a strict port.** Vite binds `NOKOZU_DEV_PORT` (default 1420) with `strictPort`, so a second dev app on a taken port fails instead of drifting. Check `ss -ltn | grep :14` (Linux) or `lsof -iTCP -sTCP:LISTEN | grep :14` (macOS) and pick a free port: `env NOKOZU_DEV_PORT=<port> bun tauri dev --config '{"build":{"devUrl":"http://localhost:<port>"}}'`.
- Each worktree's Rust `target` directory is about 4 GB; see [Rust build output and disk](#rust-build-output-and-disk). Treat swap as a safety net, not capacity: a build that swaps stalls everything else on the machine. An Android emulator holds about 3 GB RSS.
- **Seeding.** Give each dev app its own worktree, port and disposable test library. A dev build seeds and inspects its library through the dev bridge (see [Dev plugin and build label](#dev-plugin-and-build-label)): once a bridge plugin is loaded, `src/lib/dev/agent.ts` answers `seed`: the `parity` set, or for a repeatable mixed library the `scale` set (notes, images, videos, PDFs, links, counters, to-dos, voice and file-chip notes), and removes a set again. Set `NOSTUVA_DEV_ANALYSIS=1` for feature checks that need enrichment in dev. The release app ignores that toggle.

## Rust build output and disk

Every worktree has its own `src-tauri/target/`. A clean `cargo build` plus `cargo test --no-run` leaves about 4 GB there, and the largest single rustc or linker process peaks near 1.2 GB RSS. On an 8 GB machine run one cargo build at a time, and `cargo clean` a worktree when you are done with it.

- **iOS needs `staticlib`.** `[lib] crate-type` in `src-tauri/Cargo.toml` includes `"staticlib"`, `"cdylib"` and `"rlib"`: iOS links the staticlib, Android loads the cdylib, desktop links the rlib. Keep the archive for the committed iOS project; it increases disk usage (the earlier desktop-only archive was about 1 GB).
- **Lean dev profile.** `[profile.dev]` sets `debug = "line-tables-only"` and `[profile.dev.package."*"]` sets `debug = false`. Backtraces and breakpoints in our crate keep file and line; locals are not inspectable, and dependencies carry no debug info. For a debugger session on our crate: `CARGO_PROFILE_DEV_DEBUG=true cargo build`.
- **sccache (user-level, not in the repo).** `brew install sccache`, then in `~/.cargo/config.toml`:
  ```toml
  [build]
  rustc-wrapper = "/opt/homebrew/bin/sccache"

  [env]
  SCCACHE_CACHE_SIZE = "10G"
  ```
  The cache lives in `~/Library/Caches/Mozilla.sccache`; `sccache --show-stats` shows the hit rate. A rebuild after `cargo clean` in the same path hits 100% and takes about half as long. A new worktree path hits about 75% (crates whose build script writes `OUT_DIR` hash the absolute path, so they miss) and is not noticeably faster. The workspace crate, proc-macros and linking are never cached. Under sccache the cached compilations run inside the sccache server, outside cargo's process tree, so `/usr/bin/time -l` under-reports memory; measure with `RUSTC_WRAPPER= cargo build`. The Android cross build also runs under sccache (tested on Linux with `RUSTC_WRAPPER` pointing at a Linux sccache binary: APK built, `libapp_lib.so` inside).

## Desktop (`bun tauri dev`)

On macOS 15 and later, nearby-device discovery needs Local Network access for the app bundle. The macOS `src-tauri/Info.plist` declares `NSLocalNetworkUsageDescription` and `_nostuva-sync._udp` in `NSBonjourServices`. The user must allow the Local Network prompt; the declaration alone does not grant access. In a packaged Mac check, mDNS sends failed while the prompt was pending, then became direct authenticated discovery after the user clicked Allow, on the same binary without restarting the transport. Check the app's own entry under System Settings → Privacy & Security → Local Network when mDNS discovery fails; `No route to host (os error 65)` from the discovery socket is consistent with denied access, but is not a diagnosis by itself. Launch packaged checks through LaunchServices so permission belongs to the bundle. iOS declarations and multicast entitlement remain unverified.

**Agents on macOS: start the app in the GUI session.** Agent shells often run in launchd's `Background` session (`launchctl managername` prints `Background`). A GUI app started there runs, but gets **no window**: AppleEvents time out and `screencapture` shows only wallpaper. Write the commands below into a `.command` file and `open -a Terminal` it, so `tauri dev` runs in the user's GUI session, and tee its output to a log. Poll the log for `LAUNCH`. A fresh Terminal shell does not inherit your environment, so export `NOSTUVA_DEV_PLUGIN` and `NOSTUVA_BUILD_LABEL` in that file when you use them.

In a GUI terminal:

```bash
export PATH=/opt/homebrew/opt/rustup/bin:$PATH   # with Homebrew rustup, which is keg-only; cargo is not on PATH otherwise
bun tauri dev
```

- **No `--config` override is needed.** Debug builds skip the updater plugin (`src-tauri/tauri.conf.json` ships `plugins.updater` without `pubkey`; CI injects it for release builds), so `setup()` never hits the missing-pubkey panic. The updater commands are absent in dev, so update checks fail and are logged.
- `beforeDevCommand` runs `bun run dev` (Vite on `:1420`, or `NOKOZU_DEV_PORT` with a matching `--config '{"build":{"devUrl":"http://localhost:<port>"}}'` to run a second dev app beside another; HMR on `:1421` when `TAURI_DEV_HOST` is set; see `vite.config.js`). Tauri then runs `cargo run --no-default-features --features audio-capture`.
- A warm rebuild takes seconds. A cold build compiles about 970 crates.
- **Healthy startup log:**
  ```
  2026-10-30T12:34:56.789Z [INFO][app_lib::diagnostics] [launch=12345678] [v=2026.12.1] LAUNCH {"version":"…","git_commit":"…","channel":"dev","os":"…","os_version":"…","architecture":"…","webview":"…","webview_version":"…","launch_id":"…"}
  ```
- **Expected noise on desktop (not bugs to chase):**
  - `update check failed`: the updater plugin is not registered in debug builds.
  - Svelte warning `state_referenced_locally` in `src/lib/components/MemoryDetail/backgrounds/MemoryBackground.svelte`.
- **Linux under Xvfb:** use the default WebKit renderer. WebKitGTK 2.52.6 crashes in the View Transition snapshot path when `WEBKIT_DISABLE_DMABUF_RENDERER` is set to anything except `0`. Linux main-window startup records that condition in `window.__NOSTUVA_DISABLE_VIEW_TRANSITIONS__`, and navigation then skips only `document.startViewTransition`; normal rendering, Field/GhostField and other environments retain their existing behavior. Startup logs read back the selected condition. The dev bridge action `no-view-transitions` remains a manual diagnostic for the current page load (`POST /__nostuva_agent/run` with the token from `node_modules/.cache/nostuva-agent.json`); `attach-fixture` (`selector`, `path` = a fixture image such as `screenshot.jpg`) fills a file input. `age-trash` (`text` = a title or body fragment, `step` = days, default 31) moves the `deleted_at` of matching plain memories in Trash back in time, to prove the 30-day purge: protect the space afterwards and the aged memory is purged on the next unlock. Start one app per data dir: a leftover `target/debug/nostuva` keeps polling the same bridge and answers in place of the new one.
- **Frontend only** (`bun run dev`, open `http://localhost:1420`): the UI shell renders, but every `$lib/db` and `invoke` call fails because there is no Tauri IPC. Use it for pure layout work only.
- **WebView devtools** (humans): debug builds enable the inspector. Right-click → Inspect Element, or on macOS use Safari → Develop → *your Mac* → Nostuva. WKWebView exposes no CDP, so agents drive the desktop app with `computer_use` (below).

### Desktop paths (identifier `com.nostuva.app`; `com.nostuva.app.dev` in debug)

Debug builds (`tauri dev`) override the identifier at startup (`DEV_IDENTIFIER` in `src-tauri/src/lib.rs`), so they use their own data dir and keychain service and never touch a release install. `src-tauri/tauri.conf.json` keeps `com.nostuva.app` because the release scripts check it. In the table below, replace `com.nostuva.app` with `com.nostuva.app.dev` for a dev build. A dev build starts with a fresh seeded library. Open DBs with `sqlite3 -readonly`.

One desktop process per library on Linux, and per identifier on Windows and macOS (`tauri-plugin-single-instance`, registered first in `src-tauri/src/lib.rs`): a second launch focuses the running window and exits 0 before it opens the library. On Linux the lock is a D-Bus name hashed from the app config directory (`src-tauri/src/single_instance_linux.rs`), so dev apps with different `XDG_CONFIG_HOME` run side by side on one session bus, and a second app on the same directory exits. On Windows and macOS a second dev app only focuses the first. `macos-fixture` Cargo builds leave the plugin out.

| What | macOS | Linux | Windows (from the `dirs` crate, never run) |
|---|---|---|---|
| DB (`app_config_dir`) | `~/Library/Application Support/com.nostuva.app/memories.db` | `~/.config/com.nostuva.app/memories.db` | `%APPDATA%\com.nostuva.app\memories.db` (Roaming) |
| Attachments (`app_local_data_dir`) | `~/Library/Application Support/com.nostuva.app/` | `~/.local/share/com.nostuva.app/` | `%LOCALAPPDATA%\com.nostuva.app\attachments\` |
| Models (`app_data_dir`) | `~/Library/Application Support/com.nostuva.app/` | `~/.local/share/com.nostuva.app/` | `%APPDATA%\com.nostuva.app\models\` (Roaming) |
| Log file (`app.log`) | `~/Library/Logs/com.nostuva.app/app.log` | `~/.local/share/com.nostuva.app/logs/app.log` | `%LOCALAPPDATA%\com.nostuva.app\logs\app.log` |
| WebView cache | `~/Library/Caches/com.nostuva.app/` | (not verified) | (not verified) |

### Fresh-library recovery

For an incompatible test library, stop the app and delete its old test config and data directories. Use the installed identifier in the paths above (`com.nostuva.app.dev` for dev builds). Launch and reseed the fresh library. On Android firmware that disables `pm clear` for the app (OxygenOS 16 does), uninstall and reinstall the build to reset the library.

### macOS synthetic fixture (debug only)

For Countdown native proof without the existing library, use the explicit `macos-fixture` Cargo feature (`src-tauri/src/macos_fixture/`). The feature is unavailable in release/non-macOS builds and mandatory fail-closed when compiled in. A fixture executable requires `NOSTUVA_MACOS_FIXTURE_ROOT`, an existing absolute directory named `nostuva-macos-fixture-*` with the `.nostuva-fixture` marker; it validates that private root before Tauri/logging/database startup, overrides all app roots, disables keychain access, uses nonpersistent WebKit and installs a kernel write boundary, and refuses with exit 78 (`FIXTURE_REFUSED`) otherwise. Normal builds/launches are unchanged. A non-GUI preflight does not prove the native window.

### Logging

The `tracing` pipeline lives in `src-tauri/src/diagnostics/`, installed before the other plugins by `lib.rs`. The log facade and frontend plugin-log calls feed that subscriber; the plugin remains the Stdout, Webview console and LogDir (`app.log`) sink. Info and above reach those ordinary sinks; app/ONNX Debug and Trace stay in the byte-bounded RAM flight recorder until a failure or explicit trace mode. `RUST_LOG` is not read. Every new record is one physical line: `2026-10-30T12:34:56.789Z [LEVEL][target] [launch=12345678] [v=2026.12.1] message`. New structured string/debug fields are replaced with `[redacted]` before buffering. Legacy log and webview error messages/stacks are preserved under the existing home redaction, escaped newlines and 64 KiB message bound; do not interpolate user content at a log callsite. Frontend plugin-log calls have target `webview`. See [flight-recorder.md](flight-recorder.md) for privacy, performance-budget boundaries, trace mode and calibration.

One `LAUNCH` JSON header identifies the app version, git commit, dev/release channel, OS and version, CPU architecture, webview and version, and random full launch id. `build.rs` records the current git commit and watches Git's HEAD log so a commit-only change refreshes it. Routine startup messages are Debug rather than repeated Info lines.

Rotation uses the plugin's `KeepSome(5)` at 5,000,000 bytes. The plugin counts **archives**, excluding `app.log`; the diagnostics logger serializes writes/snapshots and trims archives after each record to keep **five files total**, including the current log. It never deletes `app.log`. It counts the plugin's timestamped `.log.bak` collision files too. The plugin dates archives to the second; repeated rollovers within one second can replace an older `.bak`.

Rust panics retain the parent logger’s message, location, thread and forced backtrace, flush the flight recorder, then chain the previous panic hook. In a debug app, invoke `diagnostics_test_panic` with `{ mainThread: false }` to panic a named worker, or `{ mainThread: true }` for the actual UI thread (the latter can terminate the app). Ordinary release builds compile out both panic paths and return an error; the non-default `diagnostics-test` feature enables controlled release-profile verification with dev-only data and events. Use only an isolated dev data directory. `src/hooks.client.ts` installs `window.error` and `unhandledrejection` capture before the layout loads, plus SvelteKit's unknown-error hook. The shared limit is 20 errors per minute and one suppression line; IPC logging failures are swallowed to avoid recursion.

Settings → About → **Save diagnostics** uses the native save dialog (Android `ACTION_CREATE_DOCUMENT`) to write `nostuva-diagnostics.zip`. It contains recognized app logs, the bounded failure-context and trace files, up to three local native crash dumps and `manifest.json` (current launch fields, UTC generation time and included file sizes), with another home-path redaction pass on logs. No database, media or note file is opened, but raw dumps can contain private memory. The written archive is read back and SHA-256 checked before success is shown; cancellation is not an error. Desktop also offers **Open logs folder**. Nothing is uploaded by Save diagnostics. Review the archive before sharing it. Automatic **Send crash reports** is a separate off-by-default setting that sends only validated stacks/modules, never these dumps or logs; see [crash-reports.md](crash-reports.md) for consent, platform coverage, transport privacy and the release-profile proof recipe. Regression checks: `cargo test --lib diagnostics::`.

## Linux packaged media

Release packages use `bash scripts/linux-build.sh --config <build-config.json>`, not a bare `bun tauri build`. The public wrapper compiles with `--no-bundle`, builds the checksum-pinned, dynamically linked FFmpeg/gst-libav sources in `scripts/linux-media.json`, stages only its explicit GStreamer allowlist, bundles with `--no-sign`, prunes the AppDir to the reachable ELF closure plus declared dynamic modules, audits every shipped plugin with `gst-inspect-1.0`, then repacks the audited AppImage. Only the later release signing step signs it; the wrapper never receives signing credentials. The release job builds in Ubuntu 24.04, the Linux floor (glibc 2.39), so a package built there runs on distributions based on Ubuntu 24.04 and newer but not on Ubuntu 22.04 or Debian 12. Python 3.12 extracts the checksum-pinned archives through tarfile's `data` filter. The job explicitly installs GStreamer inspection tools and the compiler, Meson/Ninja/NASM, ELF, package-query and GLib schema tools that these scripts call. Unknown transitive libraries fail closed against the same policy. `bundleMediaFramework` stays enabled so linuxdeploy carries the selected plugins and helper. The deb is not repacked and still declares distribution base/good/bad/libav dependencies.

The linuxdeploy GStreamer plugin requires `patchelf` on PATH and exits 2 with `Error: patchelf not found` when it is absent. A bare Tauri bundle can hide that detail behind `failed to run linuxdeploy`; put `patchelf` on PATH first. The spelling command lists Enchant dictionaries installed on the host; absence of provider and dictionary files in an AppDir alone does not establish whether the packaged checker can use them. Verify a completed AppImage with native marked text and suggestions.

FFmpeg 6.1.6 is configured without GPL, nonfree, external-codec auto-detection, encoders, muxers, devices, filters or networking. Its exported licence/configuration and encoder inventory are checked on the **bundled** library, not just the build prefix. gst-libav 1.24.13 builds against Ubuntu 24.04's GStreamer 1.24. VP8/VP9/Opus encoders come from LGPL/BSD GStreamer plugins, not FFmpeg. Copyright notices for every bundled shared library, package versions, plugin inspections, dependency graph, exact upstream source hashes and configure arguments ship under `usr/share/doc/nostuva-third-party/`. Corresponding source must be made available when distributing; codec-patent clearance is a separate question, not implied by the LGPL configuration.

The allowlist also bounds GTK's dynamically loaded modules so optional host image loaders cannot pull GPL WMF/JBIG/x265 libraries into the AppImage. `libatomic.so.1` stays a host runtime dependency rather than shipping a GPL-with-runtime-exception library. A dependency-policy failure must be reviewed, not bypassed by allowing a whole host directory. The GStreamer hook reuses its scanner: changing FUSE mount paths may invalidate the registry, but must not spawn a scanner for each plugin. Verify two **ordinary FUSE launches** with the same XDG profile; `--appimage-extract-and-run` has a stable path and alone cannot prove startup behavior. `NOSTUVA_LINUX_MEDIA_BUILD` can relocate the source-build cache; local extracted development headers can use `NOSTUVA_GSTREAMER_SYSTEM_PLUGINS` to point staging at the actual installed plugin directory.

Linux camera capture currently opens the file picker deliberately (`CaptureHost.svelte`); it does not enter the desktop MediaRecorder workflow. A plugin/factory capability check is not proof of a camera recording through that UI.

Verify packaged playback on the native desktop with a working PipeWire/PulseAudio sink and capture that sink's monitor. To avoid speaker output, create a card-private PulseAudio null sink, select it with `PULSE_SINK`, and record its monitor; this still exercises the real audio server. Do not substitute `pcm.!default { type null }` plus an unreachable `PULSE_SERVER`: Ubuntu 24.04's GStreamer 1.24.2 ALSA fallback can loop while probing DSD rates on that unbounded null device, hanging the WebKit renderer before metadata loads. For an AppImage isolation check, start with both `GST_PLUGIN_SYSTEM_PATH` and `GST_PLUGIN_PATH` pointing at an empty directory, then retain its actual runtime environment and mapped plugin paths.

## Windows installer (cross-compiled from Linux)

The Windows x64 build is cross-compiled for `x86_64-pc-windows-msvc` with `cargo-xwin`, which bundles the NSIS installer plus its updater signature. Installers have run on a Windows 11 VM, including the app-local C++ runtime. VM checks do not establish physical GPU, audio or release-signing behavior.

On Windows, audio detail uses `preload="auto"` and waits for `canplay` before enabling Play or seeking. Metadata-only preload can report a fully buffered file while WebView2 has suspended the pipeline before creating its decoder; the first Play then pays that cold initialization cost. The UI reports playing only on `playing`, and an intentional pause that cancels a pending play is not reported as a bad recording. Other platforms keep metadata-only preload.

The composer's native-close listener must be removed on both Svelte unmount and document `pagehide`. A registration that resolves after either cleanup removes itself immediately. This prevents old JavaScript close guards from surviving navigation or a WebView reload; normal close still flushes the draft before destroying the window.

`src-tauri/src/shutdown_log.rs` adds observational close-requested, window-destroyed and process-exiting Info records with epoch milliseconds. Its read-only WebView sampler reports only an allowlisted route category and the number of main-window close guards, every 100 ms when either changes; route paths, queries, content and identifiers are never sent. This sampled context can lag a route/listener change by one sampling interval and is not an exact close-time inventory. It never installs a close listener or changes draft flushing, close prevention or teardown.

On Windows, `src-tauri/src/lib.rs` hides the main native window before Tauri creates it, then shows it once, on the first finished page load. This avoids exposing the initial native white surface before the dark document is ready; setting WebView2's early background environment variable alone did not remove that surface. The native `backgroundColor` in `src-tauri/tauri.conf.json` and inline dark ground in `src/app.html` remain in place. A launch geometry override must copy the existing window entry rather than replace it with a minimal entry that loses its background. Later page loads never re-show a minimized window.

WebView2 keeps a Chromium browsing history in `%LOCALAPPDATA%\<id>\EBWebView\Default\History` and `Favicons` (every app URL and page title; older builds also kept search words in `?b=` and space names in titles and slugs), and Edge form autofill in `Web Data` (typed field values such as a space's name). The main window sets `generalAutofillEnabled: false`, `document.title` stays "Nostuva", library search keeps its text in memory behind an opaque `?s=` token (`src/lib/utils/searchQuery.ts`) and new space slugs are `space-<id8>`, so the history holds only opaque ids. `src-tauri/src/webview_history.rs` clears history, autofill and saved passwords at startup, whenever a protected session is released (`Sessions::release_if_current`/`release_all`), and after protect, delete, remove protection and move-in. Clears are single-flight: one clear covers every request made before it started. Closing the window does not clear, so the last session's opaque addresses stay until the next start; a space created before slugs became opaque keeps its name-based slug, so visiting it puts its name into History until the next start too. Deleting history also drops WebView2's back/forward entries: the `webview-history-cleared` event resets the back navigator so Back falls back to the parent page. Never clear per navigation. Don't switch the main window to InPrivate instead: `localStorage` (scene state) and site permissions live in the same profile. The macOS, Android and Linux web views were checked and keep no such file.


## iOS simulator

iOS builds and runs in the Simulator. Physical iPhone signing and installation need their own setup. Panic addresses without image bases leave iOS crash-report symbolication incomplete.

Run on a Mac with Xcode. Pick one simulator and export its UDID (`xcrun simctl list devices`). Xcode 27.1 uses **DeviceHub.app**. The simulator package uses unsigned development settings.

A `--no-sign` build has no Keychain entitlement, so sync shows "Sync needs a system keyring". For any sync check, build without `--no-sign` (Xcode "Sign to Run Locally").

### Start, build and run

**Media must be verified in the bundled app, not only Vite dev.** Dev content skips the shipped CSP and can hide an attachment host mismatch. Use the standalone simulator build below, install `src-tauri/gen/apple/build/arm64-sim/Nostuva.app` with `xcrun simctl install "$UDID" <app-path>`, then check eager image decoding, video playback and a new stored poster while recording `securitypolicyviolation` events. Apple/Linux URLs use `attachment://localhost/<id>` to match the unchanged CSP; Android keeps its HTTP form.

Run from your worktree. Keep **one build and one simulator** at a time on an 8 GB Mac. Check `memory_pressure` first; use `CARGO_BUILD_JOBS=4` (lower if under pressure). A saturated build plus simulator can stall the whole machine, not just the app.

```bash
export PATH="$HOME/.bun/bin:$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH"
export CARGO_BUILD_JOBS=4
# The CLI caches must be active while Xcode builds; no generated credentials are tracked.
export UDID=<simulator-udid>
memory_pressure
bun install
# The generated Xcode project is committed. Do NOT run init on an existing project.
# ExportOptions.plist is tracked with method=debugging only (no team/profile).
# First-time generation was: bunx tauri ios init --ci
bun tauri ios build --debug --target aarch64-sim --no-sign --ci
# Ready: exit 0, src-tauri/gen/apple/build/arm64-sim/Nostuva.app exists.
# This standalone CLI build uses com.nostuva.app; the dev workflow below uses .dev.
xcrun simctl boot "$UDID"   # omit if already Booted
python3 -c 'import os,subprocess; subprocess.run(["xcrun","simctl","bootstatus",os.environ["UDID"],"-b"],timeout=120,check=True)'
open /Applications/Xcode.app/Contents/Applications/DeviceHub.app
bun tauri ios dev --open --no-watch
```

The last command stays **foreground** in terminal A. Ready: Vite listens on `http://localhost:1420`, Tauri prints `Opening Xcode`. No `--host` is needed: the simulator shares the host network. Tauri's mobile proxy shows **`tauri://localhost`** in the WebView while serving Vite's dev modules; that URL does not mean bundled release content. Keep the dev process alive for Xcode's Rust build-phase CLI-options server, not just Vite.

In terminal B, after `Opening Xcode`:

```bash
(cd src-tauri/gen/apple && xcodegen generate)
open src-tauri/gen/apple/nostuva.xcodeproj
```

**Order matters.** Tauri's CLI rewrites the pbx bundle identifier and build command when preparing dev/build. `project.yml` is the source of truth: regenerate **after** Tauri preparation to restore the debug bundle identifier `com.nostuva.app.dev` and the headless PATH (`bun --bun tauri …` needs no nvm Node). Externals are linked, not resources; `project.yml` excludes their `.a` files to avoid duplicate-resource errors. Do not commit the CLI's temporary rewrites, `.tauri`, assets, Pods, Externals, build output or xcuserdata. Re-running `ios init` would lose the project customization.

In Xcode choose scheme `nostuva_iOS` and your simulator as the destination, then Run. Or use Apple's MCP workflow below. Startup logs a `LAUNCH` header. Wait for the library or composer before driving the UI. First run asks for notification permission. Recapture after activating the system dialog, then tap its current hitPoint.

### Drive with Apple's Xcode MCP

These are MCP tool calls, not shell commands:

1. `XcodeOpenWorkspace(path: "<worktree>/src-tauri/gen/apple/nostuva.xcodeproj")` → workspace identifier.
2. `DeviceInteractionStartWorkspaceSession(deviceIdentifier: "<simulator UDID>", sessionIdentifier: "<unique name>", workspaceIdentifier: "<returned id>")`.
3. `DeviceInteractionInstallAndRun(interactionSessionKey: "<session>")` builds, installs and runs. Leave terminal A running.
4. `DeviceInteractionSynthesize(interactSessionKey: "<session>")` captures native PNG, hierarchy and logs. Read the hierarchy; use **its hitPoints**, not estimated coordinates.
5. Commands: `t <x> <y>` tap; `t 200 650 f 200 300 0.4` swipe; `b h` Home (not `b home`); `orientation landscapeLeft` rotate. Relaunch with `activationBundleId: "com.nostuva.app.dev"`. Recapture after every action. `sender keyboard kbd <text>` is last in the command chain.
6. `GetBuildLog` and `GetConsoleOutput` supply build/runtime evidence. `DeviceInteractionEndSession(interactionSessionKey: "<session>")` when finished.

**Known tool limit:** at 528 seeded memories, whole-app accessibility snapshots returned `kAXErrorIPCTimeout` (automation-support code 5). The app stayed live, screenshots and DOM inspection worked. Native hitPoint memory open/back, swipe, Home and reactivate worked on the small library **before** seeding. Try one recapture, then keep the logs and use the DOM tools below for content.

### DOM: Appium's standard hybrid WEBVIEW context

Tested: **Appium 3.8.0 + XCUITest driver 12.19.1**, using WebKit remote inspection through the existing driver, not CDP or a custom harness. Tauri/Wry debug builds are already inspectable; no release inspector was enabled. Use an isolated tools directory outside the repo, with Node LTS via nvm for Appium (the repo itself still uses Bun):

```bash
mkdir -p "$TMPDIR/nostuva-ios-dom"
cd "$TMPDIR/nostuva-ios-dom"
bun add --exact appium@3.8.0
export APPIUM_HOME="$PWD/appium-home"
source "$HOME/.nvm/nvm.sh"
nvm use --lts
node node_modules/appium/build/lib/main.js driver install xcuitest@12.19.1
node node_modules/appium/build/lib/main.js --address 127.0.0.1 --port 4723
# Ready: Appium REST listener started; keep this foreground in terminal C.
```

In terminal D (same `APPIUM_HOME` only needed by the server), while the dev app is foreground:

```bash
CAPS='{"capabilities":{"alwaysMatch":{"platformName":"iOS","appium:automationName":"XCUITest","appium:udid":"'"$UDID"'","appium:bundleId":"com.nostuva.app.dev","appium:noReset":true,"appium:newCommandTimeout":600,"appium:showXcodeLog":true,"appium:skipLogCapture":true,"appium:additionalWebviewBundleIds":["process-Nostuva"]}}}'
curl --fail --max-time 180 -s -H 'Content-Type: application/json' -d "$CAPS" http://127.0.0.1:4723/session > "$TMPDIR/ios-appium-session.json"
SESSION=$(jq -r '.value.sessionId' "$TMPDIR/ios-appium-session.json")
curl --fail --max-time 30 -s "http://127.0.0.1:4723/session/$SESSION/contexts"
# Choose the returned WEBVIEW_<pid>.<page>; never hardcode a previous PID.
WEBVIEW=$(curl --fail --max-time 30 -s "http://127.0.0.1:4723/session/$SESSION/contexts" | jq -r '[.value[] | select(startswith("WEBVIEW_"))][0]')
test "$WEBVIEW" != null
curl --fail --max-time 30 -s -H 'Content-Type: application/json' -d "{\"name\":\"$WEBVIEW\"}" "http://127.0.0.1:4723/session/$SESSION/context"
curl --fail --max-time 30 -s -H 'Content-Type: application/json' -d '{"script":"return document.querySelector(\"[aria-label=\\\"Search memories\\\"]\").getAttribute(\"placeholder\")","args":[]}' "http://127.0.0.1:4723/session/$SESSION/execute/sync"
# Verified response: Search memories…
curl --fail --max-time 30 -s -H 'Content-Type: application/json' -d '{"script":"document.querySelector(\"button[aria-label=Spaces]\").click(); return true","args":[]}' "http://127.0.0.1:4723/session/$SESSION/execute/sync"
curl --fail --max-time 30 -s -H 'Content-Type: application/json' -d '{"script":"return document.body.innerText","args":[]}' "http://127.0.0.1:4723/session/$SESSION/execute/sync"
# Verified after click: All memories / No spaces yet (before seeding).
curl --fail --max-time 30 -s -X DELETE "http://127.0.0.1:4723/session/$SESSION"
```

Re-query contexts after an app restart. A stale context yielded a disconnected inspector, not missing DOM support. Appium can reactivate the app: ensure the Tauri dev server is still alive before doing so. Stop Appium with Ctrl-C after deleting its session. Do not run two native XCTest drivers at once; end the Apple device session before starting Appium.

### Seed, inspect and data paths

With **only the intended simulator app** connected to this worktree's Vite dev bridge, seed it through the bridge (`seed`, then `seed` of the `scale` set with a count), then inspect from the worktree:

```bash
DATA=$(xcrun simctl get_app_container "$UDID" com.nostuva.app.dev data)
DB="$DATA/Library/Application Support/com.nostuva.app.dev/memories.db"
sqlite3 -readonly "$DB" 'select type,count(*) from memories where deleted_at is null group by type;'
```

No iOS extension to seeding was needed: the bridge invokes the real dev WebView over the authenticated Vite bridge, checks `com.nostuva.app.dev`, and creates fixtures/attachments via app APIs. It produced **528 owned memories**: 315 notes, 55 images, 46 links, 33 counters, 31 documents, 31 videos, 16 voice, one file (todos/file-chip notes are note bodies). Review notes add to those counts. Native container UUIDs change on reinstall; always ask `get_app_container`, never hardcode the sample UUID.

- DB, attachments and model folders: `$DATA/Library/Application Support/com.nostuva.app.dev/`.
- App log: `$DATA/Library/Application Support/com.nostuva.app.dev/logs/app.log` (verified on the simulator); Apple MCP console also captures startup output.
- The bridge plugin keeps the worktree-local bridge URL/token in `node_modules/.cache/nostuva-agent.json`. Do not attach or commit it. Do not have desktop apps poll that bridge at the same time.
- iOS, macOS and Linux use `attachment://localhost/<id>` (the Rust handler reads the path); Android and Windows (WebView2 serves a custom scheme as `http://<scheme>.localhost`) use `http://attachment.localhost/<id>`. The HTTP form does not reach the iOS custom-scheme handler. Do not regress to `attachment://<id>`: it loads in Vite dev but violates the bundled CSP host-source. In a bundled iOS check every eager original loads, with zero img-src/media-src violations, full-size photo detail and readyState 4 video playback. Lazy/unrequested zero-width images and inert back-swipe clones must not be counted as completed failures: force eager loading and await decode; use visible/active-surface selectors for detail measurements.
- Video **poster generation** requires explicit `load()` after assigning a detached video's `src`, with the `loadeddata` listener registered first. Otherwise WebKit can stall at HAVE_METADATA. A bundled check imported a uniquely hashed MP4 through the shell file input and stored/decoded its 640×480 JPEG poster in 499 ms; verify a newly imported file, not only an existing cached poster.
- iOS alone adds `maximum-scale=1` to its runtime viewport meta without changing field font sizes. Real-touch composer focus must retain scale 1 and show the entire dock above the native floating keyboard accessory; the dock uses the visual viewport offset and retains safe-area clearance. Android/desktop viewport content and dock behavior are unchanged. iOS hides Only on Wi-Fi in the palette, settings search and Devices because native detection is unavailable.
- `loadVoicePlayback` fetches the same Apple path-form URL to a blob. The seeded Ogg/Opus fixture returns 200 / 58,421 B and decodes natively on iOS 27.0 (`canPlayType` = `probably`, readyState 4, duration 6.02 s). This does not certify older iOS or other codecs.
- Native cpal/Opus capture is desktop-only. iOS's runtime stub reports **Voice recording is not available on iPhone yet.** Android's MediaRecorder backend is unchanged. Sync and analysis build on iOS, but their full iOS behavior is not verified.

### Stop and verify

1. End every Apple device interaction session. Delete Appium's WebDriver session, then Ctrl-C its server.
2. Stop the Xcode run and Ctrl-C `tauri ios dev` in terminal A; Vite is its child. Stop any recorder with SIGINT so its MP4 finalizes.
3. Shut down only the simulator this run booted with `xcrun simctl shutdown "$UDID"`. Close the DeviceHub instance if this run started it.
4. Check `ps -axo pid,ppid,command` for this worktree's tauri/Vite/Appium/xcodebuild/DeviceHub processes, and `xcrun simctl list devices booted`. Nothing from the run should remain. A leftover process is not permission to launch a second dev session on the same data.

Native screenshots/recordings need no extra harness: `xcrun simctl io "$UDID" screenshot <file.png>` and `xcrun simctl io "$UDID" recordVideo <file.mp4>` (foreground, stop with SIGINT).

## Android (`bun tauri android dev`)

Build on a Linux or macOS host with the Android SDK, NDK 29.0.14206865 (the CI version) and a JDK. Export `ANDROID_HOME` and `NDK_HOME` (on Linux the default SDK is `~/Android/Sdk`, so `NDK_HOME=$HOME/Android/Sdk/ndk/29.0.14206865`), put `platform-tools` on `PATH`, and run `bun tauri android dev` in the foreground.

```bash
emulator -avd Nokozu_Agent_API_36_wv -read-only &   # or attach one physical phone with USB debugging
adb -s emulator-5554 wait-for-device; until [ "$(adb -s emulator-5554 shell getprop sys.boot_completed | tr -d '\r')" = 1 ]; do sleep 3; done
bun tauri android dev                               # foreground
```

- **AVD `Nokozu_Agent_API_36_wv`** is the reference emulator: with one emulator running, Tauri picks it automatically. It's android-36.1 google_apis_playstore x86_64 with `disk.dataPartition.size=16G` and Android System WebView 155.0.8059.43 stored in the image (see [Emulator WebView](#emulator-webview)). A stock `Medium_Phone_API_36.1` has about 1.5 GB free, and the 457 MB debug APK fails there with `INSTALL_FAILED_INSUFFICIENT_STORAGE`. `-read-only` keeps the base image clean and makes every boot identical. Create it with `avdmanager create avd -n Nokozu_Agent_API_36_wv -k "system-images;android-36.1;google_apis_playstore;x86_64" -d medium_phone`, then set `disk.dataPartition.size=16G`, `hw.gpu.enabled=yes`, `hw.gpu.mode=auto` and `hw.keyboard=yes` in `~/.android/avd/Nokozu_Agent_API_36_wv.avd/config.ini`, and do the writable boot from [Emulator WebView](#emulator-webview).
- **A running emulator may belong to someone else.** Stop only emulators your run started.
- Measured on a 31 GB Linux host: a windowed read-only emulator holds 3.0–3.1 GB RSS, a headless swiftshader one 3.9 GB. Two emulators plus parallel Gradle and cargo builds left 6.7–10 GB available; a third caused an OOM.

### Emulator WebView

**Cause of "Browser context management is not supported".** Playwright's `connectOverCDP` sends `Browser.setDownloadBehavior` to the default context. WebView 134 rejects it with "Browser context management is not supported"; WebView 154 and 155 accept it. Attach with `noDefaults: true` and no WebView version fails.

**Why the emulator showed 134.** The system image ships WebView 134 as a stub. About a minute after every boot Play (Finsky) auto-updates it, with no account, to the current build (155.0.8059.43 at the time of writing) and kills the app using it. `-read-only` throws that update away at exit, so each boot restarted at 134. Persist it once:

```bash
cp -a ~/.android/avd/Nokozu_Agent_API_36.avd ~/.android/avd/Nokozu_Agent_API_36_wv.avd     # or reuse the AVD you refresh
sed 's/Nokozu_Agent_API_36.avd/Nokozu_Agent_API_36_wv.avd/' ~/.android/avd/Nokozu_Agent_API_36.ini > ~/.android/avd/Nokozu_Agent_API_36_wv.ini
rm -rf ~/.android/avd/Nokozu_Agent_API_36_wv.avd/{hardware-qemu.ini,snapshots,read-snapshot.txt}   # an old quickboot snapshot restores the old WebView state
emulator -avd Nokozu_Agent_API_36_wv -port 5560 -no-snapshot -no-window -gpu swiftshader_indirect -no-audio &   # WITHOUT -read-only
adb -s emulator-5560 shell dumpsys webviewupdate | sed -n 2p      # repeat until it shows the new version (about a minute after boot)
adb -s emulator-5560 emu kill                                     # wait for the process to exit so userdata is flushed
```

Then boot it `-read-only` again and check `dumpsys webviewupdate` right after `sys.boot_completed`: the version is there immediately, with no download. Repeat the writable boot to refresh. Only Google's own update path is used; never sideload WebView APKs from mirrors, and never sign an account into the emulator. To reproduce 134 for a test, boot the old `Nokozu_Agent_API_36` read-only with `-dns-server 192.0.2.1` so Play cannot download.

### Sync probe

`--features sync-probe` adds a probe to the real app: the production sync engine, transport host, exchange, vault and conflict code run against a throwaway library chosen with `--dir`, never a real library. Commands: `seed`, `edit`, `delete`, `tag --memory ID --name SPELLING` and `lock-tag --space ID --name SPELLING` (write the rows an app edit writes), `report` (digest, conflicts split into memory and tag, the tag tables and their digest, sentinel scan of the whole data folder, attachment hashes), `resolve --memory ID --choice mine|theirs|both`, `corrupt --kind original|thumbnail|sealed-blob|sealed-object`, `verify --password` (opens every stored sealed blob), the sealed authoring commands `protect --space PLAIN_SPACE --password P` (turns a plain space into a protected one through the real protect path), `vault-create --title --body`, `vault-edit --memory --body`, `vault-delete --memory`, `vault-resolve --memory --choice mine|theirs|both` and `vault-state` (memory ids, SHA-256 of title and body, open protected conflicts; it never prints plaintext). Each `vault-*` command takes `--password P` and `--space ID` (optional when the library holds one protected space), unlocks the space in its own process and writes through `vault_write`, never SQL. `run` (options: `--dial-addr ID@IP:PORT`, `--discovery`, `--pin ID`, `--relay-url URL`, `--relay-only`, `--unlock PASSWORD` (opens the protected spaces of the library as real `vault_session::SESSIONS` sessions at start and after every sync that changed data, passes `SessionVaults` to the exchange like the app does, and looks for protected conflicts after each sync), `--disk-reserve-mib N`, `--kill-at POINT`, `--future-aggregate-format N`). Each command prints one JSON line; `run` prints events (status, listening, applied, peer-rejected, blob-opened).

- **Linux**: the cargo example (`cargo build --features sync-probe --example sync_probe`) or the packaged AppImage built with `CARGO_TARGET_DIR=src-tauri/target-pkg bun tauri build --features sync-probe --bundles appimage --config <override with a throwaway updater pubkey and createUpdaterArtifacts=false>`; run it with `NOSTUVA_SYNC_PROBE=1 Nostuva.AppImage <command> ...`. Without the variable it is the normal app.
- **Android**: `JAVA_HOME=$HOME/android-studio/jbr bun tauri android build --debug --apk --target aarch64 --features sync-probe`. The probe APK skips the database, scheduler and enrichment at startup and serves command files from `<app data>/probe-control/` (`<id>.req` with `{"argv": [...]}`, answered by `<id>.out`; events in `events.jsonl`). The transport follows the Activity lifecycle and takes the multicast lock exactly like the app. It is debuggable, so `adb shell run-as com.nostuva.app.dev` reaches it.

### Testing "Only on Wi-Fi"

- Emulator: `adb shell svc wifi disable` makes the mobile network (`eth0`, metered, `MOBILE[NR]`) the default network, `svc wifi enable` brings Wi-Fi back about 5 s later. Per-app mobile bytes: `adb shell 'dumpsys netstats --poll >/dev/null; dumpsys netstats --uid --full'`, then sum the `rb`/`tb` rows under the `ident=[{type=0 …}] uid=<app uid>` entries (type 0 is mobile, 1 is Wi-Fi); `/proc/net/xt_qtaguid` does not exist on API 36. `dumpsys netstats` only moves after the forced poll.
- Network policy over CDP: `window.__TAURI_INTERNALS__.invoke('get_network_state')`, `invoke('set_only_on_wifi', { onlyOnWifi: false })` and, for a waiting download, `invoke('use_mobile_data_once', { kind: 'modelDownload' })`.
- Linux desktop dev builds: set `NOSTUVA_DEBUG_NETWORK_FILE=/path/to/file` and write `cellular`, `wifi`, `offline` and so on into it to flip the detected network without touching the host's connection.

### Dev plugin and build label

`vite.config.js` reads two optional variables; without them dev and build run as an ordinary checkout:

- `NOSTUVA_DEV_PLUGIN` names a Vite plugin outside the repository by absolute path (its default export is a plugin or a function returning one), for example a dev automation bridge. `src/lib/dev/agent.ts` polls such a bridge only when the plugin defines `__NOSTUVA_AGENT_TOKEN__` and `__NOSTUVA_AGENT_ORIGIN__`, and serves `/__nostuva_agent/poll` and `/__nostuva_agent/reply` with that bearer token; it runs the requested action (`dispatch` there: `seed`, `eval`, `navigate`, `invalidate`, `click`, `type` and more) in the real dev WebView.
- `NOSTUVA_BUILD_LABEL` is the label shown beside the version in About and the settings status line (at most 300 characters, empty by default), for example `2026.11.3 · pdf · b43` for a preview build.

A bridge exists only while a Vite dev server runs. To reach one from an Android device, serve on loopback and forward the ports:

```bash
# 1. Android host: dev server on loopback (Vite binds [::1]:1420 and :1421) and the app installed on one device.
#    A physical phone: Tauri names it by model.
TAURI_DEV_HOST=localhost bun tauri android dev --no-watch <device-model>
# Emulators have the same AVD name, so Tauri cannot pick one: install a built APK on the serial instead
bun tauri android build --debug --apk --target x86_64 && adb -s <serial> install -r src-tauri/gen/android/app/build/outputs/apk/x86_64/debug/app-x86_64-debug.apk   # embeds the frontend; no Vite, no bridge

# 2. Android host: make the device's localhost:1420/1421 reach Vite (adb reverse reaches both 127.0.0.1 and ::1 listeners; remove them when done).
adb -s <serial> reverse tcp:1420 tcp:1420; adb -s <serial> reverse tcp:1421 tcp:1421
adb -s <serial> reverse --remove tcp:1420; adb -s <serial> reverse --remove tcp:1421   # cleanup
```

- **One dev server per port.** Vite listens on `NOKOZU_DEV_PORT` (default 1420) and HMR on 1421. A second `bun tauri android dev` fails with "Port 1420 is already in use" while another dev server runs on the same address. Give it its own port as described under [Parallel dev apps and test libraries](#parallel-dev-apps-and-test-libraries) (`NOKOZU_DEV_PORT` plus a matching `devUrl` `--config`) and use that port in the `adb reverse` lines. HMR stays on 1421, so two dev servers started with `TAURI_DEV_HOST` also need different addresses. An embedded-frontend APK needs no dev server at all.
- Never touch `com.nostuva.app` (release). `pm clear`, seeding and data resets on a phone's dev app need to be said in your summary.

### App icon and launch screen

`icons/lotus.svg` is the app's lotus, the one source (`static/favicon.svg` is a copy). `icons/app-icon.svg` is the master: the lotus at 62 % of the square, centred on `#09090b`, opaque. `icons/app-icon.json` feeds `tauri icon` the Android layers: `android-foreground.svg` (the lotus alone, inside the 66/108 safe zone), `android-monochrome.svg` (themed icons) and the `#09090b` background. `icons/app-icon-macos.svg` is the same tile at 824 of 1024, Apple's grid, for `icon.icns` only. Regenerate everything after changing a master (`tauri icon` writes `icon.icns` from the full-bleed master, so the second command replaces it; the ICNS bytes differ between runs, the PNGs do not):

```bash
bunx tauri icon icons/app-icon.json
bunx tauri icon icons/app-icon-macos.svg -o "$TMPDIR/macos-icons" && cp "$TMPDIR/macos-icons/icon.icns" src-tauri/icons/icon.icns
for f in src-tauri/icons/ios/*.png; do convert "$f" -strip -background '#09090b' -alpha remove -alpha off PNG24:"$f"; done
```

The last line removes the alpha channel the iOS icons need gone (App Store). `drawable/splash_lotus.xml` in `src-tauri/gen/android/app/src/main/res/` is the same lotus as an Android vector at the foreground's scale; redo it by hand if `android-foreground.svg` changes.

### What needs which device

- **Desktop:** UI and layout, copy, Rust commands, database and scheduler behaviour, anything the desktop app shows. This is most changes.
- **Real phone:** final rendering on the phone's WebView, performance numbers and timings, touch feel and scrolling, camera, microphone and voice recording, share sheet, keyboard behaviour.
  - **Pinch and video on a locked-down phone (OxygenOS 16).** `adb shell input` is one finger, SELinux denies `sendevent` writes to `/dev/input/event7`, and `adb shell screenrecord` fails with `Permission denied` for every path. Pinch with real trusted two-finger input (an injector run through `app_process`) and record with scrcpy; a CDP-synthesised pinch is not evidence that the page does or does not zoom, and screencap filmstrips are no longer the fallback.
- **Emulator:** parallel agents, a clean and resettable state (read-only boots discard data), other screen sizes and other API levels, destructive data tests. Emulator timings are not phone timings.

- **Don't pass a device argument** (`bun tauri android dev emulator-5554` hangs silently after the NDK line). With one emulator running, it is auto-detected.
- **Rust edits are not picked up by the dev watcher on Android** (CLI 2.11.5). The running `tauri android dev` holds no inotify handle and ignores `src-tauri` edits. After a Rust edit, stop and re-run `bun tauri android dev` (about 10 s incremental build plus install). Frontend edits reach the running app through Vite HMR.
- Remote `pkill -f` patterns match the ssh command line itself. Bracket the first letter: `pkill -f "[b]un tauri android"`.
- **The Android project is versioned in `src-tauri/gen/android/`**, so a fresh checkout or worktree builds after `bun install` with no init step. Edit its files directly; never run `bun tauri android init` over it. It carries release signing (read from `gen/android/keystore.properties` only when that file exists, so a checkout without secrets still builds a debug APK), the ONNX Runtime AAR wiring (`src-tauri/models/onnxruntime-android-1.24.3.aar`, referenced from `app/build.gradle.kts`), the system-bar/cutout inset bridge and permission-result hook in `MainActivity.kt`, `VoiceRecorder.kt`, `NetworkMonitor.kt`, the manifest permissions, `network_security_config.xml` (loopback-only in `main`, everything in `debug`), the ProGuard keep rule for `com.nostuva.app`, and the launcher icon and launch screen. Build output, `keystore.properties`, `jniLibs`, generated assets and the Tauri-written `tauri.*` files are gitignored.
- **Launch screen:** `Theme.app.Starting` (`res/values*/themes.xml`) uses `androidx.core:core-splashscreen`: the lotus (`drawable/splash_lotus.xml`) on `#09090b`, then `Theme.app`, whose window background is also `#09090b`. `MainActivity` calls `installSplashScreen()` before `super.onCreate`.
- **Status bar:** `MainActivity` passes `SystemBarStyle.dark(Color.TRANSPARENT)` to `enableEdgeToEdge`, keeping light status icons over the near-black app even when Android uses Light mode. Navigation-bar styling retains the AndroidX default.
- **Build time**: first Rust build for the emulator about 2–3 min, incremental about 10 s plus install. Success markers: `Performing Streamed Install: Success`, `Starting: Intent { cmp=com.nostuva.app.dev/com.nostuva.app.MainActivity }`.
- **First launch**: an Android notification-permission dialog over an empty dashboard, with missing models offered only as the first needs row in the lotus panel, never as a pill or badge. The row downloads them with the existing mobile-data policy; Settings → Analysis also has the download controls.
- **App id** is `com.nostuva.app.dev` in debug (`debugApplicationIdSuffix` in `src-tauri/tauri.conf.json`), so it never touches a release install.

| What | Command |
|---|---|
| App data (DB, `logs/app.log`) | `adb shell run-as com.nostuva.app.dev ls -la` → `/data/user/0/com.nostuva.app.dev/` |
| Read log file | `adb shell run-as com.nostuva.app.dev cat logs/app.log` |
| Live Rust logs | `adb logcat \| grep -E 'app_lib\|RustStdoutStderr\|Tauri'` |
| Copy DB out (read-only inspection) | `adb exec-out run-as com.nostuva.app.dev cat memories.db > /tmp/m.db` (WAL may hold recent writes; also copy `memories.db-wal`) |
| WebView devtools | Chrome on the Android host → `chrome://inspect/#devices` (debug WebView is inspectable) |
| Screenshot | `adb exec-out screencap -p > shot.png` |
| Notifications/permissions reset | `adb shell pm clear com.nostuva.app.dev` (**wipes app data**) |

On Android, auto-enrichment on import is compiled out (`cfg(target_os = "android")` in `src-tauri/src/commands/ingest.rs`), and voice recording uses `src-tauri/src/audio/android.rs` (`VoiceRecorder.kt`, `RECORD_AUDIO` and the permission-result hook live in `src-tauri/gen/android/`); `src-tauri/src/audio/stub.rs` serves only desktop builds with `audio-capture` off.

## Driving the app (automated verification)

Both recipes below were run end to end: create a note, see the card ("Note saved" enters activity history silently), confirm the row in the DB, then open the detail view.

### Desktop (macOS): `computer_use`

1. Launch `bun tauri dev` in the GUI session (see [Desktop](#desktop-bun-tauri-dev)), then wait for `LAUNCH` in its log.
2. Find the window. `computer_use list_windows` / `capture app=…` **do not find it**: the dev binary has no bundle id, and `alwaysOnTop: true` (in `src-tauri/tauri.conf.json`) puts it on window layer 5. Get pid + window id from CoreGraphics:
   ```bash
   osascript -l JavaScript -e 'ObjC.import("CoreGraphics"); const l=ObjC.castRefToObject($.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly,0)); const r=[]; for(let i=0;i<l.count;i++){const w=l.objectAtIndex(i); if(w.valueForKey("kCGWindowOwnerName").js==="nostuva") r.push(w.valueForKey("kCGWindowOwnerPID").js+" "+w.valueForKey("kCGWindowNumber").js)} r.join("\n")'
   ```
3. `computer_use capture mode=som pid=<pid> window_id=<id>`. The WebView DOM comes through as AX elements (`AXTextArea` composer, `AXButton 'SAVE'`, `AXLink` per card, `AXTextField 'Search your mind…'`).
4. `click element=N`, `type text=…`, `capture_after=true` to verify. Results report `effect: unverifiable`, so always re-capture.
5. Assert in the DB: `sqlite3 -readonly "$HOME/Library/Application Support/com.nostuva.app.dev/memories.db" "select type, body from memories order by created_at desc limit 1"`.
6. **Never capture `app=screen`**: it grabs every window, including password managers. Always target the Nostuva window.
7. Stop: `pkill -f target/debug/nostuva; pkill -f "tauri dev"; pkill -f "vite dev"`. The Terminal.app window stays open; that's harmless.

### Android: CDP for the WebView, adb for native

```bash
# on the Android host, after the app launched (log shows "Starting: Intent …MainActivity")
adb -s emulator-5554 shell pm grant com.nostuva.app.dev android.permission.POST_NOTIFICATIONS   # removes the first-launch dialog that blocks input
s=$(adb -s emulator-5554 shell cat /proc/net/unix | grep -o 'webview_devtools_remote_[0-9]*' | head -1)
adb -s emulator-5554 forward tcp:9222 localabstract:$s
# from another machine only: tunnel it (in the background), then drive the real WebView
ssh -N -o ExitOnForwardFailure=yes -L 9222:127.0.0.1:9222 <android-host>
bun scripts/cdp.ts eval 'document.querySelector(".tiptap").focus()'
bun scripts/cdp.ts type 'hello from an agent'
bun scripts/cdp.ts eval 'document.querySelector("[data-composer] .save-btn").click()'
bun scripts/cdp.ts eval 'document.body.innerText'
```

- `scripts/cdp.ts` (no deps): `eval` runs JS in the page and prints the JSON result; `type` sends real input events (`Input.insertText`, works with Tiptap). Use `eval` for DOM queries, clicks, `location.pathname`, and calling app code.
- Native layer: `adb shell input tap X Y` / `input swipe …` / `input keyevent KEYCODE_BACK` use device pixels (1080×2400). `adb shell uiautomator dump /sdcard/ui.xml && adb shell cat /sdcard/ui.xml` lists native and WebView nodes with bounds.
- Screenshot: `adb -s emulator-5554 exec-out screencap -p > shot.png`. CDP `Page.captureScreenshot` hangs on this WebView.
- Assert in the DB: copy `memories.db` and `memories.db-wal` out with `run-as` (table below), then `sqlite3 -readonly`.
- Teardown: kill the tunnel and the dev process, `adb forward --remove-all`, `adb -s emulator-5554 emu kill`. Remove throwaway worktrees with `git worktree remove --force <dir>`.

### Checking reminders while the app is closed (Android)

```bash
adb -s <serial> shell cmd appops set com.nostuva.app.dev SCHEDULE_EXACT_ALARM allow   # without it alarms are inexact windows of several minutes
adb -s <serial> shell dumpsys alarm | grep -A2 'Alarm{.*com.nostuva.app.dev'            # one RTC_WAKEUP alarm per upcoming reminder: origWhen, window=0 when exact
adb -s <serial> shell run-as com.nostuva.app.dev cat shared_prefs/nostuva_reminder_store.xml # the stored alarms (with thumbnail path), what boot and app-update restore from
adb -s <serial> shell dumpsys notification --noredact | grep -E 'NotificationRecord.*nostuva|android.title='
```

Create the reminder with `upsert_memory_schedule` (same command as the schedule sheet), swipe the app away from recents (never `am force-stop`: it clears every alarm of the package), then read the notification list at the due time. `install -r` of the same APK and `adb reboot` must leave the alarm in `dumpsys alarm` without launching the app (the boot receiver can take a minute on a loaded emulator). Reinstalling resets the exact-alarm grant.  The permission and the two receivers live in `src-tauri/gen/android/app/src/main/AndroidManifest.xml`; `ReminderAlarms.kt` and `ReminderReceivers.kt` sit beside `MainActivity.kt`.

## Known failures → fix

| Symptom | Cause | Fix |
|---|---|---|
| `failed to run 'cargo metadata' … No such file or directory` | cargo not on PATH (Mac: keg-only rustup) | `export PATH=/opt/homebrew/opt/rustup/bin:$PATH` |
| Desktop app runs (logs fine) but no window, AppleEvent timeouts | launched from the agent's Background launchd session | start `bun tauri dev` from Terminal in the GUI session |
| `computer_use` can't find the Nostuva window | no bundle id + always-on-top layer | capture with `pid` + `window_id` (CoreGraphics one-liner above) |
| `bun tauri android dev <device>` stalls after "Using installed NDK" | device argument | omit it |
| `INSTALL_FAILED_INSUFFICIENT_STORAGE` | an AVD with a small `/data` (e.g. a stock `Medium_Phone_API_36.1`) | boot `Nokozu_Agent_API_36_wv` |
| `Browser context management is not supported` from Playwright `connectOverCDP` | the default context's download behaviour, on WebView 134 | attach with `noDefaults: true`; see [Emulator WebView](#emulator-webview) |
| `bun tauri android build` in a new worktree with a `CARGO_TARGET_DIR` taken from another worktree fails in Kotlin with `Unresolved reference 'TauriActivity'` | Cargo reuses the `tauri` crate build, so its build script does not write the generated Kotlin into the new `gen/android` | copy `src-tauri/gen/android/app/src/main/java/com/nostuva/app/generated/` and `app/proguard-tauri.pro` from the worktree that owns the target dir, and set `JAVA_HOME=$HOME/android-studio/jbr` |
| Dev app dies at start with `PluginInitialization("sql", "migration N was previously applied but is missing …")` | the installed APK is older than the dev DB on that device | use a build from the current branch and follow Fresh-library recovery above |
| SQL plugin startup fails with `VersionMismatch` after an interim annotation build | The interim `com.nostuva.app.dev` build edited baseline migrations in place | follow Fresh-library recovery above; old preview and dev databases are unsupported after compaction |
| Rust edit not picked up on Android | dev watcher inactive on Android | stop and re-run `bun tauri android dev` |
| Enrichment stops after "ONNX Runtime initialized", 0% CPU | Old APK missing `lib/<abi>/libonnxruntime.so`; ORT rc.12's loader error recursively re-enters its API OnceLock | Rebuild the APK; `app/build.gradle.kts` packages the AAR's `libonnxruntime.so`. `media/ort_runtime.rs` now loads and validates the native API before ORT, returning loader failures as strings and logging initialization only after the environment exists |
| Android dev reloads after a file picker or Home, losing an in-progress import | Vite HMR disconnects while the app is backgrounded | verify imports in a packaged build; release builds have no Vite |
| Android voice note stuck loading (`<audio>` readyState 0, networkState 2 then 3, MediaError 4) | WebView fails every Range request above byte 0 on `http://attachment.localhost` with `net::ERR_FAILED`; Ogg duration probing and seeking issue one whenever the file is not fully buffered, so it is intermittent below ~1 MB and constant above it | Never point a media element at the protocol URL: `loadVoicePlayback` fetches the bytes and plays a blob. To see it, open a CDP session and `Media.enable` + `Network.enable`; the failing requests carry `Range: bytes=<n>-` |
| Android protected-space video never loads (`<video>` on `attachment.localhost/<media id>`: `loadstart` and nothing else, `networkState` 2; the poster fails with `Video loadeddata timed out`) for a file over about 64 KiB, while a small clip loads | Chromium asks for a tail range (`Range: bytes=<size - 25 KiB>-`) of the not-cacheable (`no-store`) sealed answer, and the WebView fails every range above byte 0 (row above) | Protected video no longer uses the protocol URL. `session_media_url` (`vault_session/http_media.rs`) hands out `http://127.0.0.1:<port>/m/<token>/<media id>`, a loopback server that answers `Range` (206/416), `HEAD` and the CORS preflight from the RAM projection, `Cache-Control: no-store`. The token belongs to one session epoch and dies on relock (410). The vault detail player and `captureVideoPoster` use it on every platform. Android needs cleartext to `127.0.0.1`: `src-tauri/gen/android/app/src/{main,debug}/res/xml/network_security_config.xml` (loopback only in release, everything in debug) and the CSP `media-src` allows `http://127.0.0.1:*`. A failure that returns means the manifest lost `android:networkSecurityConfig` |
| Android input/screenshot blocked by "Allow Nostuva to send notifications?" | first-launch permission dialog | `adb shell pm grant com.nostuva.app.dev android.permission.POST_NOTIFICATIONS` |
| `Android NDK invalid. Make sure the NDK_HOME…` | `NDK_HOME` unset, or holds several paths (fish config once listed every NDK) | `export NDK_HOME=$HOME/Android/Sdk/ndk/29.0.14206865` (the CI version) |
| `tauri: command not found` in a new worktree | `node_modules` missing | `bun install` |
| Android dev asks to init / `src-tauri/gen/android` is missing | the checkout lost the tracked project | `git checkout -- src-tauri/gen/android` |
