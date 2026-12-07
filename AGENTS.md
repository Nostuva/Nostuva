## What this is

Nostuva (formerly Nokozu): a local-first personal memory app on Tauri 2 + SvelteKit + SQLite. Everything is a **Memory**; behaviour comes from **tags**, **search** and **system rules**, not content types. Offline is the default, search is the primary navigation, one database and one user, no cloud dependency. Targets: macOS, Linux, Windows, Android, iOS.

## Where to look

Read the doc for the task before exploring, and fix the hand-written doc your change invalidates. The two generated indexes are rebuilt from the source; do not edit them by hand. Keep code comments to the technical reason, without issue numbers.

| Need | Doc |
|---|---|
| Find a command, event, table, or who uses it | `docs/agents/generated.md` (generated) |
| Find which file defines a symbol, file sizes | `docs/agents/files.generated.md` (generated) |
| How frontend/backend/DB fit; module ownership; change recipes | `docs/agents/architecture.md` |
| End-to-end flows (start, search, edit, import/enrich, locked spaces, schedules, backup, sync) | `docs/agents/flows.md` |
| Run, debug, logs, DB/log paths, Android emulator, known failures | `docs/agents/run-and-debug.md` |
| Drive the live app to verify a change (desktop `computer_use`, Android CDP + adb, iOS Xcode MCP + Appium WEBVIEW) | `docs/agents/run-and-debug.md` → "Driving the app" and "iOS simulator" |
| Seed a dev library, load a dev bridge plugin, set the build label | `docs/agents/run-and-debug.md` → "Dev plugin and build label" |
| Link saving, platform capture, analysis and prepared browsing | `docs/agents/links.md` |
| Counter scenes: renderer, packs, settings | `docs/agents/scene.md` |
| Crash reports (opt-in) and the diagnostics flight recorder | `docs/agents/crash-reports.md`, `docs/agents/flight-recorder.md` |
| Product intent / brand / UI system | `PRODUCT.md`, `DESIGN.md` |
| What is planned | `ROADMAP.md` |
| Current sync protocol and schema, vaults, conflicts | `docs/plans/sync-v2-schema.md` |
| Plans and contracts (a plan is not built unless the code or the flows say so) | `docs/plans/sync-and-sharing.md`, `docs/plans/export-import.md`, `docs/plans/link-browser-contract.md` |

## Commands

```bash
bun tauri dev             # desktop, in a GUI terminal (see run-and-debug.md, "Desktop")
bun run dev               # frontend only (no Tauri IPC: DB and invoke calls fail)
bun tauri android dev     # Android, with the SDK and NDK (see run-and-debug.md, "Android")
bun run tauri build

bun run check             # svelte-check
bun run lint              # prettier --check src, then every scripts/check-*.ts
bun run format            # prettier --write src
(cd src-tauri && cargo test <module>)                            # the Rust tests of the module you changed
(cd src-tauri && cargo check --features sync-probe --examples)   # sync probe harness
```

The full Rust suite is heavy: run it on a machine with headroom, one build at a time.

Use `bun`, never `npm` or `pnpm`.

## Stack

- **Frontend**: SvelteKit (static adapter, SPA) + Svelte 5 runes + TailwindCSS v4 + Tiptap 3.
- **Backend**: Tauri 2 (Rust), called via `invoke()` wrappers in `src/lib/commands/`.
- **Database**: one SQLite file used by both sides. The frontend still uses `@tauri-apps/plugin-sql` (`src/lib/db/`) for some CRUD; Rust uses `sqlx`. The schema is the numbered migrations in `src-tauri/migrations/` (the baseline is `001_schema.sql`), listed in order in the `REGISTRY` in `src-tauri/src/migrations.rs` (read by the SQL plugin setup, backup and test helpers).
- **Storage**: content-addressed attachments in `app_local_data_dir/attachments/`, served via `attachment://<hex id>` (Android and Windows use `http://attachment.localhost/<hex id>`, same handler). The original is the file as the user chose to keep it: a photo with a location is stored only after the user, or the stored Privacy default, chose Keep or Remove (`src-tauri/src/privacy.rs`); Remove rewrites the bytes in `src-tauri/src/media/location/` before hashing. After that the stored file changes only through Details → Remove metadata, which replaces a photo or video's original through the content-addressed store and sync capture while keeping the memory date. HEIC, HEIF, AVIF (where the WebView lacks it) and TIFF (except macOS and iOS) also get a decoded sRGB JPEG display copy at import (`attachments/display/`), which `attachment://` serves; code that needs decoded pixels goes through `media::display`, never `image::open` on the original.
- **On-device models**: search and auto-tags use EmbeddingGemma 2 (q4, 512 d; one shared space for images and text). Text in images is read by PP-OCRv6 small through `media::ocr::read_text` (Apple Vision on macOS and iOS). Model files are pinned to a revision and sha256 in `src-tauri/src/commands/models/manifest.rs`. Local captions (LFM2.5-VL) exist only behind the cargo feature `captions` (`--features captions --config src-tauri/tauri.captions.conf.json`). Changing the embedding model, soft-token budget or dimensions needs a new `MODEL_VERSION` in `src-tauri/src/media/embeddings.rs`, which re-queues every embedding.
- **Secrets**: provider API keys and the sync wrapping key live in the OS keychain (Android Keystore) via `src-tauri/src/secrets/`, never in SQLite.

## Rules that bite

- Desktop `tauri dev` runs as `com.nostuva.app.dev` with its own data dir, keychain service and updater disabled. Inspect databases with `sqlite3 -readonly`. For incompatible disposable test libraries, follow [Fresh-library recovery](docs/agents/run-and-debug.md#fresh-library-recovery).
- An agent shell on macOS usually runs outside the GUI session, so a plain `bun tauri dev` there gets no window: start it from Terminal in the GUI session (run-and-debug.md, "Desktop"). Capture the Nostuva window only, never the full screen.
- Debug builds run no analysis (no enrichment loop, no queued jobs) unless launched with `NOSTUVA_DEV_ANALYSIS=1`. Set it only when the work is about enrichment.
- Rust owns all functionality, including the DB connection. New features go behind Rust commands; add no frontend SQL in `src/lib/db/`.
- `invoke()` args are a JSON object with camelCase keys. A new command must be added to `generate_handler!` in `src-tauri/src/lib.rs`, or it fails only at runtime.
- People's libraries and backups are real data. A shipped migration is frozen: never edit, rename or renumber it (`scripts/check-shipped-migrations.ts`, part of `bun run lint`, compares every migration in every release tag (`vX.Y.Z`) with the working tree). A schema change is a new numbered migration in `src-tauri/migrations/`, appended to the `REGISTRY`. Every release must open each library and restore each backup made from the baseline schema (version 1) on, so a migration keeps existing rows instead of dropping and re-seeding them; extend `src-tauri/src/migrations/upgrade_tests.rs` with what it changes. Dev libraries stay disposable seeded data (the dev bridge's `seed`).
- Renaming or removing a `preferences.json` key loses that setting for everyone who has it: migrate the stored key to the new one.
- Bumping either sync `PROTOCOL_VERSION` (the wire frames' in `src-tauri/src/sync/protocol/frames.rs`, the transport handshake's in `src-tauri/src/sync/transport/handshake.rs`) stops sync between updated devices and those not yet updated: ask the maintainer first.
- A new import path goes through `privacy::prepare_for_storage` (plain attachments; `ingest_bytes` already does) or `reviewImport` / `applyReviewTo` (`src/lib/privacy/`; protected uploads and every batch entry point). With the default "Ask", Rust refuses a geotagged photo (`location_decision_required`) until the caller passes the user's choice.
- A file format the WebViews cannot show is converted once at import into a display copy: add it to `media::display::needs_display_copy` and its decoder to `src-tauri/src/media/display/`. Linux loads the system libheif at run time (dynamic only, never statically linked: LGPL); macOS and iOS use ImageIO, Windows WIC, Android `ImageDecoder`.
- Every write to a synced content table is captured by SQL triggers (`001_schema.sql`, "Change capture" in the schema doc). A new synced table needs its triggers, in the migration that adds it, and a case in `src-tauri/src/sync/capture/table_cases.rs`. Code applying data from a peer writes through `sync::capture::ReceiveTransaction`, never a global switch.
- Sync versions are immutable and decided by version vectors, never wall clocks or scalar revision counts. A received version goes through `sync::versions::accept_remote` inside the receive transaction (`sync/exchange/`: one `BEGIN IMMEDIATE` per batch, `synchronous = FULL`, acknowledged only after commit). A new version exists only when the canonical package content changed.
- `memories.deleted_at` puts a memory in Trash for 30 days; filter it in every query. A `memories` row is removed only by `trash::delete_permanently` (Delete now, Empty trash, the purge), by a peer's tombstone in `sync/exchange/receive_plain.rs`, and by sealing into a vault (`commands/spaces/protect/commit.rs`, used by protect and move in).
- Protecting a space (`commands/spaces/protect/`, command `lock_space`) seals the Space profile and its memories into vault blobs and removes the protected memories and all their child rows from the plain tables (`docs/plans/sync-v2-schema.md`, "Protect"), so a protected memory is never in a plaintext table. An unlocked protected space is a RAM projection (`src-tauri/src/vault_session/`): never write its plaintext to a table, FTS row or file, and add no plaintext cache for its media. Changes to a protected space go through `src-tauri/src/vault_write/` (one new sealed version per write), never SQL or the plain `memories` commands.
- A protected space has its own Trash and no `deleted_at` column: deleting seals a new version with `memory.deleted_at` set (`vault_write/trash.rs`: `trash_memories`, `restore_memories`, `delete_trashed`), readable only while unlocked (`/vault/<space id>/trash`, `session_trash_list`). Only `delete_trashed` and the 30-day purge in `tidy_after_unlock` seal a tombstone for good. Trashed memories still hold their files: use `Projection::including_trashed`, not `Projection::list`, when asking which files a vault references.
- Conflict choices go through `sync::resolution` (plain) or `vault_write::resolve_protected` (protected), never by editing `sync_conflicts` / `vault_conflicts` rows or writing the other branch by hand. A protected conflict exists only while its space is unlocked on this device; a locked device never decrypts to look for one.
- System-tag side effects (the `todo` behaviour) run in the frontend (`attachTags` in `src/lib/db/tags.ts`), not in Rust.
- The Android project is versioned in `src-tauri/gen/android/`. Edit its files directly and never run `bun tauri android init` over it: the manifest, `MainActivity.kt`, signing, ONNX Runtime wiring, launch screen and launcher icon live there. App icons come from `icons/app-icon.json` (recipe in run-and-debug.md, "App icon and launch screen"); `icons/lotus.svg` is the one source.

## Code style

- `function foo()` over `const foo = () =>`; named exports only.
- Comment only what the code cannot say.
- Svelte 5 runes (`$state`, `$derived`, `$props`), no stores; `.svelte.ts` files may export reactive state.
- URL query parameters for state that must survive navigation.
- Tailwind classes first; theme colours live in `@theme` in `src/app.css`.
- Icons: SVGs in `src/lib/assets/icons/`, rendered with `src/lib/components/Icon.svelte`.
- Shared types: `src/lib/types/` (TS), `src-tauri/src/structs/` (Rust).
- Logging: `@tauri-apps/plugin-log` in JS (`error/warn/info/debug/trace`), the `log` crate in Rust; output goes to stdout, the WebView console and `app.log` in the OS log dir.
