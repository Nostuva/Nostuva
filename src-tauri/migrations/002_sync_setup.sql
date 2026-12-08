-- Device state for sync setup. None of these tables is synced or exported.

-- The account signing key, sealed with the device wrapping key like device_priv_enc.
-- NULL on a device set up before it was kept: "Add a device" asks for the phrase once.
ALTER TABLE device_identity ADD COLUMN master_priv_enc BLOB;

-- A copy of the library taken before this device first synced with another device.
-- The database lives in app_local_data_dir/<relpath>; rows expire 30 days after created_at.
CREATE TABLE sync_snapshots (
  id TEXT PRIMARY KEY,
  device_pub BLOB NOT NULL,
  device_name TEXT NOT NULL,
  relpath TEXT NOT NULL,
  database_bytes INTEGER NOT NULL CHECK (database_bytes >= 0),
  created_at INTEGER NOT NULL
);

-- The library files a safety copy's database names, under attachments/. While a row names a
-- key (the content hash a file name starts with, or a sealed object id), no cleanup removes
-- a file with that key, so the copy itself is only its database. A copy holds its files
-- before its sync_snapshots row exists; the next copy drops holds no row claims.
CREATE TABLE sync_snapshot_files (
  snapshot_id TEXT NOT NULL,
  file_key TEXT NOT NULL,
  relpath TEXT NOT NULL,
  PRIMARY KEY (snapshot_id, relpath)
) WITHOUT ROWID;

CREATE INDEX idx_sync_snapshot_files_key ON sync_snapshot_files (file_key);

-- One row per other device once this device has prepared to merge with it.
-- snapshot: taken | skipped (no room, the person chose to sync anyway) |
--           not_needed (this library was empty) | before_update (synced before this table existed)
CREATE TABLE sync_device_merges (
  device_pub BLOB PRIMARY KEY,
  snapshot TEXT NOT NULL
    CHECK (snapshot IN ('taken', 'skipped', 'not_needed', 'before_update')),
  merged_at INTEGER,
  review_state TEXT NOT NULL DEFAULT 'none' CHECK (review_state IN ('none', 'pending', 'done'))
);

INSERT INTO sync_device_merges (device_pub, snapshot, merged_at)
SELECT device_pub, 'before_update', COALESCE(last_seen_at, added_at)
FROM account_devices
WHERE device_pub NOT IN (SELECT device_pub FROM device_identity);
