# Export/import: current contract and deferred work

## Current contract

Settings → Backup exports a complete SQLite snapshot with the required app-managed attachments and sealed vault objects. API credentials, device identity, per-device sync state and redownloadable models stay device-local. An archive with protected Spaces requires a backup password. See [Backup / restore](../agents/flows.md#7-backup--restore).

Before staging for restart, restore checks archive format, integrity and files. Both schema versions (manifest and snapshot) must be equal and between 1, the baseline, and the app's latest; restore then runs the later migrations over the snapshot and validates it at the latest version. A backup from a newer schema is refused with a message to update the app. An archive whose applied migrations have a different checksum from the registry's fails. See `src-tauri/src/commands/backup/mod.rs`.

## Goals and later compatibility

- One compressed archive containing a consistent SQLite snapshot and required app-managed attachments, preserving IDs, types, fields, and relationships. Do not project only known memory types. Export stops on missing referenced files or invalid database integrity.
- Stored API keys, OS-keychain secrets, device identity and per-device sync state are not portable. The user must re-enter credentials and reinitialize device sync after recovery; redownloadable models are excluded.
- Protected Spaces stay sealed. Whole-archive encryption is mandatory with protected Spaces and optional otherwise. An archive's existence and approximate size remain observable.
- Restore a whole archive into an empty app or replace current data after explicit confirmation, with a recoverable rollback copy. Restore migrates an archive from any schema version since the baseline (above). When a release adds a migration, check upgrade and recovery against a real library and backup from an earlier signed release.
- For future recovery of user-owned Android data, preserve the installed identifier until verified export and restore. Changing the app ID, uninstalling, or clearing storage can strand that data. Verify recovery in a separately identified installation before retiring the old one.

## Earlier locked-space privacy rationale

The earlier password-lock implementation encrypted selected memory fields and attachment bytes while names/slugs, membership, tags and derived/search data could still reveal meaning. That motivated the whole-archive encryption requirement and a password-assisted move to sealed vaults. The current model seals the profile and content and opens a RAM-only projection. Opaque vault records can still reveal the existence of a vault. The archive password requirement remains. See [Sealed vault](sync-v2-schema.md#sealed-vault) and [Protect](sync-v2-schema.md#protect).

## Deferred: selective export and guided import

- Export selection by memory type, date ranges (older than a duration, recent week/month, explicit dates), then optional item-level inspection. A selected memory must include its attachments and related record data. A selected space must bring **all** members, including members outside the filter; show dependency expansion before confirmation. A memory-only subset must not be advertised as a complete space backup. For locked spaces, offer opaque, indivisible selection while locked rather than leaking content through filters.
- Import preview with counts, accessible-space list and indication that protected Spaces require their original passwords. Define selection, mapping, bulk operations and explicit conflict choices. For Keep both, specify ID remapping for foreign keys, inline attachments, causal packages and graph links. Ensure an interrupted import is resumable or rolled back and never produces partially linked data.
- Decide semantics for partial memory-to-memory links, deleted records, device sync changes, and unsupported future object types before shipping partial transfers.

## Deferred: portability and resilience

- Provide a self-service "undo last restore" UI, retention and storage controls for the app-private `restore-previous` copy. The first release retains that copy but does not expose a one-tap undo; recover it manually or with a later app update. Do not overwrite the only known-good copy during recovery.
- Cross-platform end-to-end recovery tests (Android, macOS, Linux, Windows, iOS), including large binary attachments, provider-backed Android document URIs, interrupted writes, wrong passwords, missing/corrupt files, disk-full recovery, WAL-mode writes during backup, and old-version archives. Automate fixture round trips and assert preservation of relationships and locked/unlocked behavior.
- Examine schema evolution at every migration: distinguish portable user data from device-local state. Add version gates and migration fixtures for new tables/columns; preserve unknown content when exporting even if current UI does not understand it. Consider a richer, versioned logical interchange only when full-snapshot backup can no longer provide the required cross-version compatibility.
- Consider opt-in automatic/off-device backup, retention, verification reminders and password recovery guidance separately. Do not make cloud services a prerequisite for the local-first app.
