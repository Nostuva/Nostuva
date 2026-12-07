CREATE TABLE app_meta (
  key TEXT PRIMARY KEY,
  value TEXT
);

CREATE TABLE temporal_drafts (
  id TEXT PRIMARY KEY DEFAULT 'singleton',
  body TEXT,
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000)
);

CREATE TABLE model_versions (
  model_type TEXT PRIMARY KEY,
  version TEXT NOT NULL,
  model_path TEXT,
  downloaded_at INTEGER,
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000)
);

CREATE TABLE memories (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  type TEXT NOT NULL,
  title TEXT,
  body TEXT,
  description TEXT,
  source_url TEXT,
  source_kind TEXT,
  payload_json TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  deleted_at INTEGER,
  is_pinned INTEGER NOT NULL DEFAULT 0,
  date_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  date_source TEXT NOT NULL DEFAULT 'saved' CHECK (date_source IN ('saved', 'capture', 'hand'))
);

CREATE TABLE attachments (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  content_hash TEXT NOT NULL UNIQUE,
  mime_type TEXT NOT NULL,
  byte_size INTEGER NOT NULL,
  width INTEGER,
  height INTEGER,
  original_name TEXT,
  storage_relpath TEXT NOT NULL,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000)
);

CREATE TABLE attachment_thumbs (
  attachment_id TEXT PRIMARY KEY,
  mime_type TEXT NOT NULL,
  byte_size INTEGER NOT NULL,
  width INTEGER,
  height INTEGER,
  storage_relpath TEXT NOT NULL,
  content_sha256 TEXT,
  FOREIGN KEY (attachment_id) REFERENCES attachments(id) ON DELETE CASCADE
);

CREATE TABLE memory_attachments (
  memory_id TEXT NOT NULL,
  attachment_id TEXT NOT NULL,
  position INTEGER,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  PRIMARY KEY (memory_id, attachment_id),
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE,
  FOREIGN KEY (attachment_id) REFERENCES attachments(id) ON DELETE CASCADE
);

CREATE TABLE memory_links (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  source_memory_id TEXT NOT NULL,
  target_memory_id TEXT NOT NULL,
  link_type TEXT NOT NULL DEFAULT 'related',
  label TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  deleted_at INTEGER,
  FOREIGN KEY (source_memory_id) REFERENCES memories(id) ON DELETE CASCADE,
  FOREIGN KEY (target_memory_id) REFERENCES memories(id) ON DELETE CASCADE,
  UNIQUE (source_memory_id, target_memory_id)
);

CREATE TABLE memory_signals (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  memory_id TEXT NOT NULL,
  signal_type TEXT NOT NULL,
  producer TEXT NOT NULL,
  confidence REAL,
  data_json TEXT NOT NULL,
  version TEXT,
  model_id TEXT,
  dimension INTEGER,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE,
  CONSTRAINT memory_signals_vector_metadata CHECK (
    signal_type != 'embedding'
    OR (
      model_id IS NOT NULL
      AND length(trim(model_id)) > 0
      AND typeof(dimension) = 'integer'
      AND dimension > 0
      AND json_type(data_json, '$.embedding') IS 'array'
      AND json_array_length(data_json, '$.embedding') IS dimension
    )
  )
);

CREATE TABLE memory_colors (
  memory_id TEXT NOT NULL,
  signal_id TEXT NOT NULL,
  lab_l INTEGER NOT NULL,
  lab_a INTEGER NOT NULL,
  lab_b INTEGER NOT NULL,
  weight REAL NOT NULL,
  hex_color TEXT,
  PRIMARY KEY (memory_id, signal_id, lab_l, lab_a, lab_b),
  FOREIGN KEY (signal_id) REFERENCES memory_signals(id) ON DELETE CASCADE,
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE
);

CREATE TABLE tag_meta (
  tag_name TEXT PRIMARY KEY,
  color TEXT,
  icon TEXT,
  system_behavior TEXT,
  tag_key TEXT NOT NULL UNIQUE
);

CREATE TABLE memory_tags (
  memory_id TEXT NOT NULL,
  tag_name TEXT NOT NULL,
  tag_key TEXT NOT NULL,
  added_by TEXT NOT NULL DEFAULT 'user' CHECK (added_by IN ('user', 'auto')),
  explicit INTEGER NOT NULL DEFAULT 0 CHECK (explicit IN (0, 1)),
  confidence REAL,
  source TEXT,
  PRIMARY KEY (memory_id, tag_key),
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE memory_removed_tags (
  memory_id TEXT NOT NULL,
  tag_key TEXT NOT NULL,
  removed_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  PRIMARY KEY (memory_id, tag_key),
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE spaces (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  name TEXT,
  slug TEXT NOT NULL,
  query_string TEXT NOT NULL DEFAULT '',
  icon TEXT,
  image_attachment_id TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000), hide_from_dashboard INTEGER NOT NULL DEFAULT 0
  CHECK (hide_from_dashboard IN (0, 1)), is_automatic INTEGER GENERATED ALWAYS AS (
  CASE WHEN json_valid(query_string)
    THEN COALESCE(json_extract(query_string, '$.automatic'), 0) = 1
    ELSE 0 END
) VIRTUAL, backdrop TEXT NOT NULL DEFAULT 'field'
  CHECK (backdrop IN ('field', 'coast', 'library', 'kelp', 'station', 'wagon')),
  FOREIGN KEY (image_attachment_id) REFERENCES attachments(id) ON DELETE SET NULL
);

CREATE TABLE space_memories (
  space_id TEXT NOT NULL,
  memory_id TEXT NOT NULL,
  position INTEGER,
  added_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  PRIMARY KEY (space_id, memory_id),
  FOREIGN KEY (space_id) REFERENCES spaces(id) ON DELETE CASCADE,
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE
);

CREATE TABLE space_memory_layouts (
  space_id TEXT NOT NULL,
  memory_id TEXT NOT NULL,
  x REAL NOT NULL DEFAULT 0,
  y REAL NOT NULL DEFAULT 0,
  is_pinned INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  PRIMARY KEY (space_id, memory_id),
  FOREIGN KEY (space_id) REFERENCES spaces(id) ON DELETE CASCADE,
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE
);

CREATE TABLE space_locked_tags (
  space_id TEXT NOT NULL,
  tag_name TEXT NOT NULL,
  tag_key TEXT NOT NULL,
  PRIMARY KEY (space_id, tag_name),
  UNIQUE (space_id, tag_key),
  FOREIGN KEY (space_id) REFERENCES spaces(id) ON DELETE CASCADE
);

CREATE TABLE todo_meta (
  memory_id TEXT PRIMARY KEY,
  last_reset_at INTEGER,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE memory_task_items (
  id TEXT PRIMARY KEY,
  memory_id TEXT NOT NULL,
  position INTEGER NOT NULL,
  text TEXT,
  state TEXT NOT NULL DEFAULT 'pending' CHECK(state IN ('pending', 'completed', 'canceled')),
  comment TEXT,
  deleted_at INTEGER,
  last_transition_at INTEGER,
  last_reset_at INTEGER,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  completed_count INTEGER NOT NULL DEFAULT 0,
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE counter_meta (
  memory_id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK(kind IN ('increase_auto', 'increase_manual', 'decrease')),
  start_date TEXT NOT NULL,
  target_date TEXT,
  total_count INTEGER NOT NULL DEFAULT 0,
  days_count INTEGER NOT NULL DEFAULT 0,
  current_streak INTEGER NOT NULL DEFAULT 0,
  best_streak INTEGER NOT NULL DEFAULT 0,
  last_increment_date TEXT,
  timezone TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  text_color TEXT,
  glow_color TEXT,
  scene TEXT,
  continue_as_since INTEGER NOT NULL DEFAULT 1 CHECK(continue_as_since IN (0, 1)),
  origin_kind TEXT CHECK(origin_kind IS NULL OR origin_kind = 'decrease'),
  origin_start_date TEXT,
  origin_target_date TEXT,
  converted_at INTEGER,
  CHECK(
    (origin_kind IS NULL) = (origin_start_date IS NULL)
    AND (origin_kind IS NULL) = (origin_target_date IS NULL)
    AND (origin_kind IS NULL) = (converted_at IS NULL)
  ),
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE counter_entries (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  memory_id TEXT NOT NULL,
  entry_date TEXT NOT NULL,
  increment_count INTEGER NOT NULL DEFAULT 0,
  note TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  UNIQUE(memory_id, entry_date),
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE voice_meta (
  memory_id TEXT PRIMARY KEY,
  attachment_id TEXT,
  duration_ms INTEGER NOT NULL DEFAULT 0,
  sample_rate INTEGER NOT NULL,
  channels INTEGER NOT NULL DEFAULT 1,
  codec TEXT NOT NULL DEFAULT 'opus',
  source TEXT NOT NULL CHECK(source IN ('microphone', 'system')),
  transcript TEXT,
  transcript_status TEXT NOT NULL DEFAULT 'none',
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  waveform TEXT,
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE ON UPDATE CASCADE,
  FOREIGN KEY (attachment_id) REFERENCES attachments(id) ON DELETE SET NULL
);

CREATE TABLE memory_schedules (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  memory_id TEXT NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('reminder', 'todo_reset')),
  enabled INTEGER NOT NULL DEFAULT 1,
  mode TEXT NOT NULL CHECK(mode IN ('once', 'recurring')),
  once_at INTEGER,
  freq TEXT CHECK(freq IN ('weekly', 'monthly', 'yearly')),
  time_mode TEXT CHECK(time_mode IN ('exact', 'random')),
  hour INTEGER,
  minute INTEGER,
  day_section TEXT CHECK(day_section IN ('morning', 'afternoon', 'night')),
  timezone TEXT,
  content_mode TEXT NOT NULL DEFAULT 'auto' CHECK(content_mode IN ('auto', 'media_thumbnail', 'note_excerpt', 'custom')),
  custom_title TEXT,
  custom_body TEXT,
  channel TEXT NOT NULL,
  action_set TEXT,
  horizon_until INTEGER,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  repeat_unit TEXT CHECK(repeat_unit IN ('day', 'week', 'month', 'year')),
  repeat_interval INTEGER NOT NULL DEFAULT 1,
  anchor_at INTEGER,
  monthly_mode TEXT CHECK(monthly_mode IN ('monthdays', 'nth_weekday')),
  nth_week INTEGER CHECK(nth_week BETWEEN -1 AND 4),
  nth_weekday INTEGER CHECK(nth_weekday BETWEEN 1 AND 7),
  end_mode TEXT NOT NULL DEFAULT 'never' CHECK(end_mode IN ('never', 'date', 'count')),
  end_at INTEGER,
  end_count INTEGER,
  remind_before_minutes INTEGER,
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE schedule_days (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  schedule_id TEXT NOT NULL,
  weekday INTEGER CHECK(weekday BETWEEN 1 AND 7),
  month INTEGER CHECK(month BETWEEN 1 AND 12),
  monthday INTEGER CHECK(monthday BETWEEN 1 AND 31),
  FOREIGN KEY (schedule_id) REFERENCES memory_schedules(id) ON DELETE CASCADE
);

CREATE TABLE schedule_targets (
  schedule_id TEXT NOT NULL,
  target_scope TEXT NOT NULL CHECK(target_scope IN ('memory', 'tasks')),
  task_item_id TEXT,
  PRIMARY KEY (schedule_id, target_scope, task_item_id),
  FOREIGN KEY (schedule_id) REFERENCES memory_schedules(id) ON DELETE CASCADE,
  FOREIGN KEY (task_item_id) REFERENCES memory_task_items(id) ON DELETE CASCADE
);

CREATE TABLE schedule_occurrences (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  schedule_id TEXT NOT NULL,
  memory_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  fire_at INTEGER NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending', 'fired', 'cancelled')),
  attempts INTEGER NOT NULL DEFAULT 0,
  last_error TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  os_alarm_id INTEGER,
  FOREIGN KEY (schedule_id) REFERENCES memory_schedules(id) ON DELETE CASCADE,
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE
);

CREATE TABLE todo_reset_events (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  memory_id TEXT NOT NULL,
  target_scope TEXT NOT NULL CHECK(target_scope IN ('memory', 'tasks')),
  source TEXT NOT NULL CHECK(source IN ('manual', 'scheduled')),
  schedule_id TEXT,
  occurrence_id TEXT,
  reset_at INTEGER NOT NULL,
  comment TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE ON UPDATE CASCADE,
  FOREIGN KEY (schedule_id) REFERENCES memory_schedules(id) ON DELETE SET NULL,
  FOREIGN KEY (occurrence_id) REFERENCES schedule_occurrences(id) ON DELETE SET NULL
);

CREATE TABLE todo_reset_event_tasks (
  event_id TEXT NOT NULL,
  task_item_id TEXT NOT NULL,
  memory_id TEXT NOT NULL,
  previous_state TEXT NOT NULL CHECK(previous_state IN ('completed', 'canceled')),
  next_state TEXT NOT NULL DEFAULT 'pending' CHECK(next_state = 'pending'),
  task_comment TEXT,
  PRIMARY KEY (event_id, task_item_id),
  FOREIGN KEY (event_id) REFERENCES todo_reset_events(id) ON DELETE CASCADE,
  FOREIGN KEY (task_item_id) REFERENCES memory_task_items(id) ON DELETE CASCADE,
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE ON UPDATE CASCADE
);

CREATE TABLE enrichment_jobs (
  id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
  memory_id TEXT NOT NULL,
  job_type TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending',
  priority INTEGER DEFAULT 5,
  error TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  started_at INTEGER,
  completed_at INTEGER,
  FOREIGN KEY (memory_id) REFERENCES memories(id) ON DELETE CASCADE
);

CREATE TABLE sync_resource_versions (
  resource_kind TEXT NOT NULL CHECK (resource_kind IN ('memory', 'space', 'tag')),
  resource_id TEXT NOT NULL,
  local_revision INTEGER NOT NULL DEFAULT 1 CHECK (local_revision >= 1),
  committed_revision INTEGER NOT NULL DEFAULT 0,
  last_changed_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  is_dirty INTEGER GENERATED ALWAYS AS (local_revision > committed_revision) VIRTUAL,
  PRIMARY KEY (resource_kind, resource_id),
  CHECK (committed_revision >= 0 AND committed_revision <= local_revision)
) WITHOUT ROWID;

CREATE TABLE sync_tombstones (
  resource_kind TEXT NOT NULL CHECK (resource_kind IN ('memory', 'space', 'tag')),
  resource_id TEXT NOT NULL,
  deleted_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  PRIMARY KEY (resource_kind, resource_id)
) WITHOUT ROWID;

CREATE TABLE sync_receive_guard (
  resource_kind TEXT NOT NULL CHECK (resource_kind IN ('memory', 'space', 'tag')),
  resource_id TEXT NOT NULL,
  PRIMARY KEY (resource_kind, resource_id)
) WITHOUT ROWID;

CREATE TABLE sync_versions (
  version_id TEXT NOT NULL PRIMARY KEY CHECK (length(version_id) = 32),
  resource_kind TEXT NOT NULL CHECK (resource_kind IN ('memory', 'space', 'tag')),
  resource_id TEXT NOT NULL,
  origin_device TEXT NOT NULL CHECK (length(origin_device) BETWEEN 1 AND 64),
  dot INTEGER NOT NULL CHECK (dot >= 1),
  vector_json TEXT NOT NULL CHECK (json_valid(vector_json)),
  tombstone INTEGER NOT NULL CHECK (tombstone IN (0, 1)),
  content_hash TEXT CHECK (content_hash IS NULL OR length(content_hash) = 64),
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  CHECK ((tombstone = 1) = (content_hash IS NULL))
) WITHOUT ROWID;

CREATE TABLE sync_version_parents (
  version_id TEXT NOT NULL REFERENCES sync_versions (version_id),
  parent_version_id TEXT NOT NULL CHECK (length(parent_version_id) = 32),
  PRIMARY KEY (version_id, parent_version_id)
) WITHOUT ROWID;

CREATE TABLE sync_version_payloads (
  version_id TEXT NOT NULL PRIMARY KEY REFERENCES sync_versions (version_id),
  payload BLOB NOT NULL
) WITHOUT ROWID;

CREATE TABLE sync_local_heads (
  resource_kind TEXT NOT NULL CHECK (resource_kind IN ('memory', 'space', 'tag')),
  resource_id TEXT NOT NULL,
  version_id TEXT NOT NULL REFERENCES sync_versions (version_id),
  PRIMARY KEY (resource_kind, resource_id)
) WITHOUT ROWID;

CREATE TABLE sync_peer_heads (
  peer_device_id TEXT NOT NULL CHECK (length(peer_device_id) BETWEEN 1 AND 64),
  resource_kind TEXT NOT NULL CHECK (resource_kind IN ('memory', 'space', 'tag')),
  resource_id TEXT NOT NULL,
  version_id TEXT NOT NULL REFERENCES sync_versions (version_id),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  PRIMARY KEY (peer_device_id, resource_kind, resource_id, version_id)
) WITHOUT ROWID;

CREATE TABLE sync_conflicts (
  conflict_id TEXT NOT NULL PRIMARY KEY CHECK (length(conflict_id) = 32),
  resource_kind TEXT NOT NULL CHECK (resource_kind IN ('memory', 'space', 'tag')),
  resource_id TEXT NOT NULL,
  peer_device_id TEXT NOT NULL CHECK (length(peer_device_id) BETWEEN 1 AND 64),
  local_version_id TEXT NOT NULL REFERENCES sync_versions (version_id),
  remote_version_id TEXT NOT NULL REFERENCES sync_versions (version_id),
  reason TEXT NOT NULL CHECK (reason IN ('both_changed', 'local_deleted', 'remote_deleted')),
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'resolved')),
  resolved_by_version_id TEXT REFERENCES sync_versions (version_id),
  detected_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  resolved_at INTEGER,
  CHECK ((status = 'resolved') = (resolved_by_version_id IS NOT NULL)),
  CHECK ((status = 'resolved') = (resolved_at IS NOT NULL))
) WITHOUT ROWID;

CREATE TABLE sync_pending_references (
  memory_id TEXT NOT NULL PRIMARY KEY,
  version_id TEXT NOT NULL CHECK (length(version_id) = 32),
  missing_memories_json TEXT NOT NULL CHECK (json_valid(missing_memories_json)),
  missing_spaces_json TEXT NOT NULL CHECK (json_valid(missing_spaces_json))
) WITHOUT ROWID;

CREATE TABLE vault_spaces (
  space_id TEXT NOT NULL PRIMARY KEY CHECK (length(space_id) = 32),
  descriptor BLOB NOT NULL CHECK (length(descriptor) = 131),
  epoch INTEGER NOT NULL CHECK (epoch >= 1)
) WITHOUT ROWID;

CREATE TABLE vault_blobs (
  blob_id TEXT NOT NULL PRIMARY KEY CHECK (length(blob_id) = 32),
  space_id TEXT NOT NULL REFERENCES vault_spaces (space_id),
  padded_len INTEGER NOT NULL CHECK (padded_len >= 4096),
  bytes BLOB NOT NULL CHECK (length(bytes) = padded_len)
) WITHOUT ROWID;

CREATE TABLE vault_objects (
  object_id TEXT NOT NULL PRIMARY KEY CHECK (length(object_id) = 32),
  space_id TEXT NOT NULL REFERENCES vault_spaces (space_id),
  ciphertext_len INTEGER NOT NULL CHECK (ciphertext_len > 0),
  ciphertext_sha256 TEXT NOT NULL CHECK (length(ciphertext_sha256) = 64)
) WITHOUT ROWID;

CREATE TABLE vault_conflicts (
  conflict_id TEXT NOT NULL PRIMARY KEY CHECK (length(conflict_id) = 32),
  space_id TEXT NOT NULL REFERENCES vault_spaces (space_id),
  padded_len INTEGER NOT NULL CHECK (padded_len >= 4096),
  bytes BLOB NOT NULL CHECK (length(bytes) = padded_len)
) WITHOUT ROWID;

CREATE TABLE vault_conversions (
  vault_space_id TEXT NOT NULL PRIMARY KEY REFERENCES vault_spaces (space_id),
  stage TEXT NOT NULL CHECK (stage IN ('committed', 'complete')),
  converted_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000)
) WITHOUT ROWID;

CREATE TABLE vault_conversion_scrub (
  kind TEXT NOT NULL CHECK (kind IN ('file', 'opened_copy', 'image_caches')),
  target TEXT NOT NULL CHECK (length(target) > 0),
  PRIMARY KEY (kind, target)
) WITHOUT ROWID;

CREATE TABLE vault_conversion_guard (
  token INTEGER NOT NULL PRIMARY KEY CHECK (token = 1)
) WITHOUT ROWID;

CREATE TABLE sealed_resources (
  resource_kind TEXT NOT NULL CHECK (resource_kind IN ('memory', 'space', 'tag')),
  resource_digest TEXT NOT NULL CHECK (length(resource_digest) = 64),
  PRIMARY KEY (resource_kind, resource_digest)
) WITHOUT ROWID;

CREATE TABLE held_attachments (
  attachment_id TEXT NOT NULL REFERENCES attachments (id) ON DELETE CASCADE,
  vault_space_id TEXT NOT NULL REFERENCES vault_spaces (space_id),
  PRIMARY KEY (attachment_id, vault_space_id)
) WITHOUT ROWID;

CREATE TABLE device_identity (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  device_index INTEGER NOT NULL,
  device_name TEXT NOT NULL,
  device_platform TEXT NOT NULL,
  master_pub BLOB NOT NULL,
  device_pub BLOB NOT NULL,
  device_cert BLOB NOT NULL,
  x25519_pub BLOB NOT NULL,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  device_priv_enc BLOB,
  sync_enc_key_enc BLOB,
  key_wrapping_method TEXT DEFAULT 'keyring_v1'
);

CREATE TABLE account_devices (
  device_index INTEGER PRIMARY KEY,
  device_name TEXT NOT NULL,
  device_platform TEXT NOT NULL,
  device_pub BLOB NOT NULL,
  device_cert BLOB NOT NULL,
  last_seen_at INTEGER,
  added_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000)
);

CREATE TABLE first_sync_backup (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  archive_path TEXT NOT NULL,
  archive_sha256 TEXT NOT NULL CHECK (length(archive_sha256) = 64),
  archive_bytes INTEGER NOT NULL CHECK (archive_bytes > 0),
  schema_version INTEGER NOT NULL CHECK (schema_version >= 1),
  validated_at INTEGER NOT NULL
);

CREATE VIRTUAL TABLE memories_fts
USING fts5(memory_id UNINDEXED, title, body, description, derived_text, prefix='1 2 3');

CREATE TABLE memory_fts_keys (
  fts_rowid INTEGER PRIMARY KEY,
  memory_id TEXT NOT NULL UNIQUE
);

CREATE TABLE memory_pdf_annotations (
  memory_id TEXT NOT NULL,
  original_attachment_id TEXT NOT NULL,
  layer_attachment_id TEXT NOT NULL REFERENCES attachments(id),
  PRIMARY KEY (memory_id, original_attachment_id),
  FOREIGN KEY (memory_id, original_attachment_id) REFERENCES memory_attachments(memory_id, attachment_id) ON DELETE CASCADE
);

CREATE TABLE link_capture_jobs (
  memory_id TEXT PRIMARY KEY REFERENCES memories(id) ON DELETE CASCADE,
  job_id TEXT NOT NULL UNIQUE,
  source_url TEXT NOT NULL,
  fetch_generation TEXT NOT NULL,
  capture_generation TEXT NOT NULL,
  fetch_state TEXT NOT NULL CHECK(fetch_state IN ('pending', 'ready', 'retry', 'disabled')),
  capture_state TEXT NOT NULL CHECK(capture_state IN ('pending', 'ready', 'retry', 'disabled')),
  attempts INTEGER NOT NULL DEFAULT 0 CHECK(attempts >= 0),
  retry_at INTEGER,
  last_error TEXT
, disabled_reason TEXT
CHECK(disabled_reason IN ('privacy', 'private_address', 'non_html', 'too_large', 'unsupported_platform')), expected_details_json TEXT);

CREATE TABLE link_creation_receipts (
  request_id TEXT PRIMARY KEY,
  memory_id TEXT NOT NULL,
  source_url TEXT NOT NULL,
  space_id TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000)
);

CREATE TABLE automatic_space_matches (
  space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
  memory_id TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
  added_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  PRIMARY KEY (space_id, memory_id)
);

CREATE TABLE automatic_space_memory_queue (
  memory_id TEXT PRIMARY KEY,
  revision INTEGER NOT NULL DEFAULT 1,
  failure_revision INTEGER,
  failure_count INTEGER NOT NULL DEFAULT 0,
  retry_after_ms INTEGER
);

CREATE TABLE automatic_space_query_queue (
  space_id TEXT PRIMARY KEY REFERENCES spaces(id) ON DELETE CASCADE,
  revision INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE space_memory_removals (
  space_id TEXT NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
  memory_id TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
  removed_at INTEGER NOT NULL DEFAULT (unixepoch() * 1000),
  PRIMARY KEY (space_id, memory_id)
);

CREATE TABLE vault_format_requirements (
    feature TEXT PRIMARY KEY NOT NULL CHECK (feature = 'private_membership')
);

CREATE TABLE vault_restore_journal (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    vault_space_id TEXT NOT NULL CHECK (length(vault_space_id) = 32),
    plain_space_id TEXT,
    attachment_id TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('original', 'thumbnail')),
    object_id TEXT NOT NULL,
    object_ref_json TEXT NOT NULL CHECK (json_valid(object_ref_json)),
    relpath TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    width INTEGER,
    height INTEGER,
    placed INTEGER NOT NULL DEFAULT 0 CHECK (placed IN (0, 1, 2)),
    placed_sha256 TEXT,
    UNIQUE (attachment_id, role)
);

CREATE TABLE vault_restore_runs (
    vault_space_id TEXT PRIMARY KEY CHECK (length(vault_space_id) = 32),
    plain_space_id TEXT
);

CREATE TABLE vault_retired (
    space_id TEXT PRIMARY KEY NOT NULL CHECK (length(space_id) = 32)
) WITHOUT ROWID;

CREATE TABLE vault_pending_links (
    id TEXT PRIMARY KEY NOT NULL,
    source_memory_id TEXT NOT NULL,
    target_memory_id TEXT NOT NULL,
    link_type TEXT NOT NULL,
    label TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER
) WITHOUT ROWID;

CREATE TABLE automatic_space_pending_receives (
    memory_id TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
    peer_id TEXT NOT NULL,
    PRIMARY KEY (memory_id, peer_id)
);

CREATE TABLE automatic_space_library_clock (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    revision INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_memories_visible_date ON memories(date_at DESC, id DESC) WHERE deleted_at IS NULL;

CREATE INDEX idx_memories_visible_type_date ON memories(type, date_at DESC, id DESC) WHERE deleted_at IS NULL;

CREATE INDEX idx_attachments_hash ON attachments(content_hash);

CREATE INDEX idx_memory_attachments_attachment ON memory_attachments(attachment_id);

CREATE INDEX idx_memory_attachments_memory ON memory_attachments(memory_id);

CREATE INDEX idx_memory_links_source ON memory_links(source_memory_id);

CREATE INDEX idx_memory_links_target ON memory_links(target_memory_id);

CREATE INDEX idx_signals_memory ON memory_signals(memory_id);

CREATE INDEX idx_signals_producer ON memory_signals(producer);

CREATE INDEX idx_signals_type ON memory_signals(signal_type);

CREATE INDEX idx_colors_lab ON memory_colors(lab_l, lab_a, lab_b);

CREATE INDEX idx_colors_weight ON memory_colors(weight DESC);

CREATE INDEX idx_memory_tags_tag_key ON memory_tags(tag_key);

CREATE INDEX idx_memory_tags_tag_name ON memory_tags(tag_name);

CREATE INDEX idx_memory_tags_added_by ON memory_tags(added_by);

CREATE INDEX idx_spaces_image_attachment_id ON spaces(image_attachment_id);

CREATE UNIQUE INDEX idx_spaces_slug ON spaces(slug);

CREATE INDEX idx_spaces_updated_at ON spaces(updated_at DESC);

CREATE INDEX idx_space_memories_memory_id ON space_memories(memory_id);

CREATE INDEX idx_space_memories_space_id ON space_memories(space_id);

CREATE INDEX idx_space_locked_tags_space_id ON space_locked_tags(space_id);

CREATE INDEX idx_space_locked_tags_tag_key ON space_locked_tags(tag_key);

CREATE INDEX idx_space_locked_tags_tag_name ON space_locked_tags(tag_name);

CREATE INDEX idx_memory_task_items_active_state
ON memory_task_items(state)
WHERE deleted_at IS NULL;

CREATE INDEX idx_memory_task_items_memory_position
ON memory_task_items(memory_id, position);

CREATE INDEX idx_memory_schedules_enabled_kind
ON memory_schedules(enabled, kind);

CREATE INDEX idx_memory_schedules_memory_id
ON memory_schedules(memory_id);

CREATE INDEX idx_schedule_days_schedule_id
ON schedule_days(schedule_id);

CREATE INDEX idx_schedule_targets_schedule_id
ON schedule_targets(schedule_id);

CREATE INDEX idx_schedule_occurrences_fire_at
ON schedule_occurrences(fire_at);

CREATE INDEX idx_schedule_occurrences_memory_fire_at
ON schedule_occurrences(memory_id, fire_at);

CREATE INDEX idx_schedule_occurrences_schedule_id
ON schedule_occurrences(schedule_id);

CREATE INDEX idx_schedule_occurrences_schedule_kind_status
ON schedule_occurrences(schedule_id, kind, status);

CREATE INDEX idx_schedule_occurrences_status_fire_at
ON schedule_occurrences(status, fire_at);

CREATE INDEX idx_schedule_occurrences_os_alarm_id
ON schedule_occurrences(os_alarm_id)
WHERE os_alarm_id IS NOT NULL;

CREATE INDEX idx_todo_reset_events_memory_reset_at
ON todo_reset_events(memory_id, reset_at);

CREATE INDEX idx_jobs_memory ON enrichment_jobs(memory_id);

CREATE INDEX idx_jobs_status ON enrichment_jobs(status, priority);

CREATE INDEX idx_jobs_type ON enrichment_jobs(job_type);

CREATE INDEX idx_sync_resource_versions_dirty
  ON sync_resource_versions (last_changed_at, resource_kind, resource_id)
  WHERE is_dirty = 1;

CREATE INDEX idx_sync_versions_resource ON sync_versions (resource_kind, resource_id);

CREATE UNIQUE INDEX idx_sync_conflicts_open_branch
  ON sync_conflicts (resource_kind, resource_id, remote_version_id)
  WHERE status = 'open';

CREATE INDEX idx_sync_conflicts_open_resource
  ON sync_conflicts (resource_kind, resource_id)
  WHERE status = 'open';

CREATE INDEX idx_vault_blobs_space ON vault_blobs (space_id);

CREATE INDEX idx_vault_objects_space ON vault_objects (space_id);

CREATE INDEX idx_vault_conflicts_space ON vault_conflicts (space_id);

CREATE INDEX idx_held_attachments_vault ON held_attachments (vault_space_id);

CREATE INDEX idx_pdf_annotations_layer ON memory_pdf_annotations(layer_attachment_id);

CREATE INDEX automatic_space_matches_memory ON automatic_space_matches(memory_id);

CREATE INDEX space_memory_removals_memory ON space_memory_removals(memory_id);

CREATE VIEW sync_mark AS
  SELECT '' AS resource_kind, '' AS resource_id WHERE 0;

CREATE VIEW memory_derived_text AS
SELECT memory_id, text
FROM (
  SELECT s.memory_id, json_extract(s.data_json, '$.text') AS text
  FROM memory_signals s
  WHERE s.signal_type IN ('ocr', 'caption')
    AND (json_extract(s.data_json, '$.linkRole') IS NULL OR EXISTS (
      SELECT 1 FROM memories m,
        json_each(CASE WHEN json_valid(m.payload_json) THEN m.payload_json ELSE '{}' END, '$.screenshots') shot
      WHERE m.id = s.memory_id AND shot.type = 'object'
        AND CASE WHEN shot.type = 'object' THEN json_extract(shot.value, '$.role') END = json_extract(s.data_json, '$.linkRole')
        AND CASE WHEN shot.type = 'object' THEN json_extract(shot.value, '$.contentHash') END = json_extract(s.data_json, '$.contentHash')
    ))
  UNION ALL
  SELECT id AS memory_id,
    CASE WHEN json_valid(payload_json)
      THEN trim(
        CASE WHEN json_type(payload_json, '$.title') = 'text' THEN json_extract(payload_json, '$.title') ELSE '' END || ' ' ||
        CASE WHEN json_type(payload_json, '$.description') = 'text' THEN json_extract(payload_json, '$.description') ELSE '' END || ' ' ||
        CASE WHEN json_type(payload_json, '$.readableText') = 'text' THEN json_extract(payload_json, '$.readableText') ELSE '' END
      )
    END AS text
  FROM memories
  WHERE type = 'link'
);

CREATE VIEW effective_space_memories AS
SELECT sm.space_id, sm.memory_id, sm.position, sm.added_at
FROM space_memories sm
WHERE NOT EXISTS (
  SELECT 1 FROM space_memory_removals r WHERE r.space_id = sm.space_id AND r.memory_id = sm.memory_id
)
UNION ALL
SELECT am.space_id, am.memory_id, NULL, am.added_at
FROM automatic_space_matches am JOIN spaces s ON s.id = am.space_id
WHERE s.is_automatic AND NOT EXISTS (
  SELECT 1 FROM space_memories sm WHERE sm.space_id = am.space_id AND sm.memory_id = am.memory_id
) AND NOT EXISTS (
  SELECT 1 FROM space_memory_removals r WHERE r.space_id = am.space_id AND r.memory_id = am.memory_id
);

CREATE TRIGGER counter_meta_kind_guard
BEFORE UPDATE OF kind ON counter_meta
WHEN OLD.kind <> NEW.kind AND (OLD.kind = 'increase_manual' OR NEW.kind = 'increase_manual')
BEGIN
  SELECT RAISE(ABORT, 'a streak counter keeps its kind');
END;

CREATE TRIGGER memories_ai
AFTER INSERT ON memories
BEGIN
  INSERT OR IGNORE INTO memory_fts_keys (memory_id) VALUES (new.id);
  INSERT INTO memories_fts (rowid, memory_id, title, body, description, derived_text)
  VALUES (
    (SELECT k.fts_rowid FROM memory_fts_keys k WHERE k.memory_id = new.id),
    new.id,
    new.title,
    CASE
      WHEN json_valid(new.body) AND json_type(new.body) IN ('object', 'array')
      THEN COALESCE(
        (SELECT group_concat(w.words, ' ' ORDER BY w.id)
         FROM (
           SELECT n.id AS id,
             CASE
               WHEN json_type(n.value, '$.text') = 'text'
               THEN json_extract(n.value, '$.text')
               WHEN json_extract(n.value, '$.type') = 'fileAttachment'
                AND json_type(n.value, '$.attrs.fileName') = 'text'
               THEN json_extract(n.value, '$.attrs.fileName')
               WHEN json_extract(n.value, '$.type') = 'tagChip'
                AND json_type(n.value, '$.attrs.name') = 'text'
               THEN json_extract(n.value, '$.attrs.name')
               WHEN json_extract(n.value, '$.type') = 'dateChip'
               THEN COALESCE(
                 CASE WHEN json_type(n.value, '$.attrs.label') = 'text'
                      THEN NULLIF(json_extract(n.value, '$.attrs.label'), '') END,
                 CASE WHEN json_type(n.value, '$.attrs.date') = 'text'
                      THEN json_extract(n.value, '$.attrs.date') END
               )
             END AS words
           FROM json_tree(new.body) n
           WHERE n.type = 'object'
             AND replace(n.fullkey, '.content', '') NOT GLOB '*[^]0-9[$]*'
         ) w
         WHERE w.words IS NOT NULL),
        ''
      )
      ELSE new.body
    END,
    new.description,
    (SELECT group_concat(d.text, ' ') FROM memory_derived_text d
     WHERE d.memory_id = new.id)
  );
END;

CREATE TRIGGER memories_ad
AFTER DELETE ON memories
BEGIN
  DELETE FROM memories_fts
  WHERE rowid = (SELECT k.fts_rowid FROM memory_fts_keys k WHERE k.memory_id = old.id);
  DELETE FROM memory_fts_keys WHERE memory_id = old.id;
END;

CREATE TRIGGER memories_au
AFTER UPDATE OF id, type, title, body, description, payload_json ON memories
BEGIN
  DELETE FROM memories_fts
  WHERE rowid = (SELECT k.fts_rowid FROM memory_fts_keys k WHERE k.memory_id = old.id);
  DELETE FROM memory_fts_keys WHERE memory_id = old.id;
  INSERT OR IGNORE INTO memory_fts_keys (memory_id) VALUES (new.id);

  INSERT INTO memories_fts (rowid, memory_id, title, body, description, derived_text)
  VALUES (
    (SELECT k.fts_rowid FROM memory_fts_keys k WHERE k.memory_id = new.id),
    new.id,
    new.title,
    CASE
      WHEN json_valid(new.body) AND json_type(new.body) IN ('object', 'array')
      THEN COALESCE(
        (SELECT group_concat(w.words, ' ' ORDER BY w.id)
         FROM (
           SELECT n.id AS id,
             CASE
               WHEN json_type(n.value, '$.text') = 'text'
               THEN json_extract(n.value, '$.text')
               WHEN json_extract(n.value, '$.type') = 'fileAttachment'
                AND json_type(n.value, '$.attrs.fileName') = 'text'
               THEN json_extract(n.value, '$.attrs.fileName')
               WHEN json_extract(n.value, '$.type') = 'tagChip'
                AND json_type(n.value, '$.attrs.name') = 'text'
               THEN json_extract(n.value, '$.attrs.name')
               WHEN json_extract(n.value, '$.type') = 'dateChip'
               THEN COALESCE(
                 CASE WHEN json_type(n.value, '$.attrs.label') = 'text'
                      THEN NULLIF(json_extract(n.value, '$.attrs.label'), '') END,
                 CASE WHEN json_type(n.value, '$.attrs.date') = 'text'
                      THEN json_extract(n.value, '$.attrs.date') END
               )
             END AS words
           FROM json_tree(new.body) n
           WHERE n.type = 'object'
             AND replace(n.fullkey, '.content', '') NOT GLOB '*[^]0-9[$]*'
         ) w
         WHERE w.words IS NOT NULL),
        ''
      )
      ELSE new.body
    END,
    new.description,
    (SELECT group_concat(d.text, ' ') FROM memory_derived_text d
     WHERE d.memory_id = new.id)
  );
END;

CREATE TRIGGER memory_signals_derived_ai
AFTER INSERT ON memory_signals
WHEN new.signal_type IN ('ocr', 'caption')
BEGIN
  UPDATE memories_fts
  SET derived_text = (
    SELECT group_concat(d.text, ' ') FROM memory_derived_text d
    WHERE d.memory_id = new.memory_id
  )
  WHERE rowid = (SELECT k.fts_rowid FROM memory_fts_keys k WHERE k.memory_id = new.memory_id);
END;

CREATE TRIGGER memory_signals_derived_ad
AFTER DELETE ON memory_signals
WHEN old.signal_type IN ('ocr', 'caption')
BEGIN
  UPDATE memories_fts
  SET derived_text = (
    SELECT group_concat(d.text, ' ') FROM memory_derived_text d
    WHERE d.memory_id = old.memory_id
  )
  WHERE rowid = (SELECT k.fts_rowid FROM memory_fts_keys k WHERE k.memory_id = old.memory_id);
END;

CREATE TRIGGER memory_signals_derived_au
AFTER UPDATE OF memory_id, signal_type, data_json ON memory_signals
WHEN old.signal_type IN ('ocr', 'caption') OR new.signal_type IN ('ocr', 'caption')
BEGIN
  UPDATE memories_fts
  SET derived_text = (
    SELECT group_concat(d.text, ' ') FROM memory_derived_text d
    WHERE d.memory_id = new.memory_id
  )
  WHERE rowid = (SELECT k.fts_rowid FROM memory_fts_keys k WHERE k.memory_id = new.memory_id);
  UPDATE memories_fts
  SET derived_text = (
    SELECT group_concat(d.text, ' ') FROM memory_derived_text d
    WHERE d.memory_id = old.memory_id
  )
  WHERE old.memory_id <> new.memory_id
    AND rowid = (SELECT k.fts_rowid FROM memory_fts_keys k WHERE k.memory_id = old.memory_id);
END;

CREATE TRIGGER memory_tags_spelling_ai
AFTER INSERT ON memory_tags
WHEN new.added_by = 'user'
BEGIN
  INSERT OR IGNORE INTO tag_meta (tag_name, tag_key) VALUES (new.tag_name, new.tag_key);
  UPDATE memory_tags
  SET tag_name = (SELECT tm.tag_name FROM tag_meta tm WHERE tm.tag_key = new.tag_key)
  WHERE rowid = new.rowid
    AND tag_name IS NOT (SELECT tm.tag_name FROM tag_meta tm WHERE tm.tag_key = new.tag_key);
  DELETE FROM memory_removed_tags WHERE memory_id = new.memory_id AND tag_key = new.tag_key;
END;

CREATE TRIGGER memory_tags_spelling_au
AFTER UPDATE OF added_by ON memory_tags
WHEN new.added_by = 'user' AND old.added_by IS NOT 'user'
BEGIN
  INSERT OR IGNORE INTO tag_meta (tag_name, tag_key) VALUES (new.tag_name, new.tag_key);
  UPDATE memory_tags
  SET tag_name = (SELECT tm.tag_name FROM tag_meta tm WHERE tm.tag_key = new.tag_key)
  WHERE rowid = new.rowid
    AND tag_name IS NOT (SELECT tm.tag_name FROM tag_meta tm WHERE tm.tag_key = new.tag_key);
  DELETE FROM memory_removed_tags WHERE memory_id = new.memory_id AND tag_key = new.tag_key;
END;

CREATE TRIGGER space_locked_tags_spelling_ai
AFTER INSERT ON space_locked_tags
BEGIN
  INSERT OR IGNORE INTO tag_meta (tag_name, tag_key) VALUES (new.tag_name, new.tag_key);
  UPDATE space_locked_tags
  SET tag_name = (SELECT tm.tag_name FROM tag_meta tm WHERE tm.tag_key = new.tag_key)
  WHERE rowid = new.rowid
    AND tag_name IS NOT (SELECT tm.tag_name FROM tag_meta tm WHERE tm.tag_key = new.tag_key);
END;

CREATE TRIGGER tag_meta_spelling_au
AFTER UPDATE OF tag_name ON tag_meta
WHEN new.tag_name IS NOT old.tag_name
BEGIN
  UPDATE memory_tags SET tag_name = new.tag_name
  WHERE tag_key = new.tag_key AND added_by = 'user' AND tag_name IS NOT new.tag_name;
  UPDATE space_locked_tags SET tag_name = new.tag_name
  WHERE tag_key = new.tag_key AND tag_name IS NOT new.tag_name;
END;

CREATE TRIGGER sync_capture_memories_d BEFORE DELETE ON memories BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.id;
  INSERT INTO sync_tombstones (resource_kind, resource_id)
    VALUES ('memory', OLD.id)
    ON CONFLICT (resource_kind, resource_id) DO UPDATE SET deleted_at = excluded.deleted_at;
END;

CREATE TRIGGER sync_capture_memories_i AFTER INSERT ON memories BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.id;
  DELETE FROM sync_tombstones WHERE resource_kind = 'memory' AND resource_id = NEW.id;
END;

CREATE TRIGGER sync_capture_memories_u BEFORE UPDATE ON memories BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.id
    UNION
    SELECT 'memory', NEW.id;
  INSERT INTO sync_tombstones (resource_kind, resource_id)
    SELECT 'memory', OLD.id WHERE OLD.id IS NOT NEW.id
    ON CONFLICT (resource_kind, resource_id) DO UPDATE SET deleted_at = excluded.deleted_at;
  DELETE FROM sync_tombstones WHERE resource_kind = 'memory' AND resource_id = NEW.id;
END;

CREATE TRIGGER sync_capture_attachment_thumbs_d BEFORE DELETE ON attachment_thumbs BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_attachments WHERE attachment_id = OLD.attachment_id
    UNION
    SELECT 'memory', memory_id FROM voice_meta WHERE attachment_id = OLD.attachment_id
    UNION
    SELECT 'space', id FROM spaces WHERE image_attachment_id = OLD.attachment_id;
END;

CREATE TRIGGER sync_capture_attachment_thumbs_i AFTER INSERT ON attachment_thumbs BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_attachments WHERE attachment_id = NEW.attachment_id
    UNION
    SELECT 'memory', memory_id FROM voice_meta WHERE attachment_id = NEW.attachment_id
    UNION
    SELECT 'space', id FROM spaces WHERE image_attachment_id = NEW.attachment_id;
END;

CREATE TRIGGER sync_capture_attachment_thumbs_u BEFORE UPDATE ON attachment_thumbs
WHEN OLD.attachment_id IS NOT NEW.attachment_id
  OR OLD.mime_type IS NOT NEW.mime_type
  OR OLD.byte_size IS NOT NEW.byte_size
  OR OLD.width IS NOT NEW.width
  OR OLD.height IS NOT NEW.height
BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_attachments WHERE attachment_id = OLD.attachment_id
    UNION
    SELECT 'memory', memory_id FROM voice_meta WHERE attachment_id = OLD.attachment_id
    UNION
    SELECT 'space', id FROM spaces WHERE image_attachment_id = OLD.attachment_id
    UNION
    SELECT 'memory', memory_id FROM memory_attachments WHERE attachment_id = NEW.attachment_id
    UNION
    SELECT 'memory', memory_id FROM voice_meta WHERE attachment_id = NEW.attachment_id
    UNION
    SELECT 'space', id FROM spaces WHERE image_attachment_id = NEW.attachment_id;
END;

CREATE TRIGGER sync_capture_memory_attachments_d BEFORE DELETE ON memory_attachments BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_memory_attachments_i AFTER INSERT ON memory_attachments BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_attachments_u BEFORE UPDATE ON memory_attachments BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_links_d BEFORE DELETE ON memory_links BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.source_memory_id;
END;

CREATE TRIGGER sync_capture_memory_links_i AFTER INSERT ON memory_links BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.source_memory_id;
END;

CREATE TRIGGER sync_capture_memory_links_u BEFORE UPDATE ON memory_links BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.source_memory_id
    UNION
    SELECT 'memory', NEW.source_memory_id;
END;

CREATE TRIGGER sync_capture_memory_signals_d BEFORE DELETE ON memory_signals BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_memory_signals_i AFTER INSERT ON memory_signals BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_signals_u BEFORE UPDATE ON memory_signals BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_colors_d BEFORE DELETE ON memory_colors BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_memory_colors_i AFTER INSERT ON memory_colors BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_colors_u BEFORE UPDATE ON memory_colors BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_tag_meta_d BEFORE DELETE ON tag_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'tag', OLD.tag_key;
  INSERT INTO sync_tombstones (resource_kind, resource_id)
    VALUES ('tag', OLD.tag_key)
    ON CONFLICT (resource_kind, resource_id) DO UPDATE SET deleted_at = excluded.deleted_at;
END;

CREATE TRIGGER sync_capture_tag_meta_i AFTER INSERT ON tag_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'tag', NEW.tag_key;
  DELETE FROM sync_tombstones WHERE resource_kind = 'tag' AND resource_id = NEW.tag_key;
END;

CREATE TRIGGER sync_capture_tag_meta_u BEFORE UPDATE ON tag_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'tag', OLD.tag_key
    UNION
    SELECT 'tag', NEW.tag_key;
  INSERT INTO sync_tombstones (resource_kind, resource_id)
    SELECT 'tag', OLD.tag_key WHERE OLD.tag_key IS NOT NEW.tag_key
    ON CONFLICT (resource_kind, resource_id) DO UPDATE SET deleted_at = excluded.deleted_at;
  DELETE FROM sync_tombstones WHERE resource_kind = 'tag' AND resource_id = NEW.tag_key;
END;

CREATE TRIGGER sync_capture_memory_tags_d BEFORE DELETE ON memory_tags BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_memory_tags_i AFTER INSERT ON memory_tags BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_tags_u BEFORE UPDATE ON memory_tags
WHEN OLD.memory_id IS NOT NEW.memory_id
  OR OLD.tag_key IS NOT NEW.tag_key
  OR OLD.added_by IS NOT NEW.added_by
  OR OLD.explicit IS NOT NEW.explicit
  OR OLD.confidence IS NOT NEW.confidence
  OR OLD.source IS NOT NEW.source
  OR (NEW.added_by = 'auto' AND OLD.tag_name IS NOT NEW.tag_name)
BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_removed_tags_d BEFORE DELETE ON memory_removed_tags BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_memory_removed_tags_i AFTER INSERT ON memory_removed_tags BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_removed_tags_u BEFORE UPDATE ON memory_removed_tags
WHEN OLD.memory_id IS NOT NEW.memory_id
  OR OLD.tag_key IS NOT NEW.tag_key
  OR OLD.removed_at IS NOT NEW.removed_at
BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_spaces_d BEFORE DELETE ON spaces BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'space', OLD.id;
  INSERT INTO sync_tombstones (resource_kind, resource_id)
    VALUES ('space', OLD.id)
    ON CONFLICT (resource_kind, resource_id) DO UPDATE SET deleted_at = excluded.deleted_at;
END;

CREATE TRIGGER sync_capture_spaces_i AFTER INSERT ON spaces BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'space', NEW.id;
  DELETE FROM sync_tombstones WHERE resource_kind = 'space' AND resource_id = NEW.id;
END;

CREATE TRIGGER sync_capture_spaces_u BEFORE UPDATE ON spaces BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'space', OLD.id
    UNION
    SELECT 'space', NEW.id;
  INSERT INTO sync_tombstones (resource_kind, resource_id)
    SELECT 'space', OLD.id WHERE OLD.id IS NOT NEW.id
    ON CONFLICT (resource_kind, resource_id) DO UPDATE SET deleted_at = excluded.deleted_at;
  DELETE FROM sync_tombstones WHERE resource_kind = 'space' AND resource_id = NEW.id;
END;

CREATE TRIGGER sync_capture_space_memories_d BEFORE DELETE ON space_memories BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_space_memories_i AFTER INSERT ON space_memories BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_space_memories_u BEFORE UPDATE ON space_memories BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_space_memory_layouts_d BEFORE DELETE ON space_memory_layouts BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_space_memory_layouts_i AFTER INSERT ON space_memory_layouts BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_space_memory_layouts_u BEFORE UPDATE ON space_memory_layouts BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_space_locked_tags_d BEFORE DELETE ON space_locked_tags BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'space', OLD.space_id;
END;

CREATE TRIGGER sync_capture_space_locked_tags_i AFTER INSERT ON space_locked_tags BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'space', NEW.space_id;
END;

CREATE TRIGGER sync_capture_space_locked_tags_u BEFORE UPDATE ON space_locked_tags
WHEN OLD.space_id IS NOT NEW.space_id
  OR OLD.tag_key IS NOT NEW.tag_key
BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'space', OLD.space_id
    UNION
    SELECT 'space', NEW.space_id;
END;

CREATE TRIGGER sync_capture_todo_meta_d BEFORE DELETE ON todo_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_todo_meta_i AFTER INSERT ON todo_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_todo_meta_u BEFORE UPDATE ON todo_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_task_items_d BEFORE DELETE ON memory_task_items BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_memory_task_items_i AFTER INSERT ON memory_task_items BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_task_items_u BEFORE UPDATE ON memory_task_items BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_counter_meta_d BEFORE DELETE ON counter_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_counter_meta_i AFTER INSERT ON counter_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_counter_meta_u BEFORE UPDATE ON counter_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_counter_entries_d BEFORE DELETE ON counter_entries BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_counter_entries_i AFTER INSERT ON counter_entries BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_counter_entries_u BEFORE UPDATE ON counter_entries BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_voice_meta_d BEFORE DELETE ON voice_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_voice_meta_i AFTER INSERT ON voice_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_voice_meta_u BEFORE UPDATE ON voice_meta BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_schedules_d BEFORE DELETE ON memory_schedules BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_memory_schedules_i AFTER INSERT ON memory_schedules BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_schedules_u BEFORE UPDATE ON memory_schedules BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_schedule_days_d BEFORE DELETE ON schedule_days BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_schedules WHERE id = OLD.schedule_id;
END;

CREATE TRIGGER sync_capture_schedule_days_i AFTER INSERT ON schedule_days BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_schedules WHERE id = NEW.schedule_id;
END;

CREATE TRIGGER sync_capture_schedule_days_u BEFORE UPDATE ON schedule_days BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_schedules WHERE id = OLD.schedule_id
    UNION
    SELECT 'memory', memory_id FROM memory_schedules WHERE id = NEW.schedule_id;
END;

CREATE TRIGGER sync_capture_schedule_targets_d BEFORE DELETE ON schedule_targets BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_schedules WHERE id = OLD.schedule_id;
END;

CREATE TRIGGER sync_capture_schedule_targets_i AFTER INSERT ON schedule_targets BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_schedules WHERE id = NEW.schedule_id;
END;

CREATE TRIGGER sync_capture_schedule_targets_u BEFORE UPDATE ON schedule_targets BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_schedules WHERE id = OLD.schedule_id
    UNION
    SELECT 'memory', memory_id FROM memory_schedules WHERE id = NEW.schedule_id;
END;

CREATE TRIGGER sync_capture_schedule_occurrences_d BEFORE DELETE ON schedule_occurrences BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_schedule_occurrences_i AFTER INSERT ON schedule_occurrences BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_schedule_occurrences_u BEFORE UPDATE ON schedule_occurrences BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_todo_reset_events_d BEFORE DELETE ON todo_reset_events BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_todo_reset_events_i AFTER INSERT ON todo_reset_events BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_todo_reset_events_u BEFORE UPDATE ON todo_reset_events BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_todo_reset_event_tasks_d BEFORE DELETE ON todo_reset_event_tasks BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER sync_capture_todo_reset_event_tasks_i AFTER INSERT ON todo_reset_event_tasks BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_todo_reset_event_tasks_u BEFORE UPDATE ON todo_reset_event_tasks BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', OLD.memory_id
    UNION
    SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_versions_immutable_delete BEFORE DELETE ON sync_versions
WHEN NOT EXISTS (SELECT 1 FROM vault_conversion_guard)
BEGIN
  SELECT RAISE(ABORT, 'sync_versions rows are immutable');
END;

CREATE TRIGGER sync_versions_immutable_update BEFORE UPDATE ON sync_versions BEGIN
  SELECT RAISE(ABORT, 'sync_versions rows are immutable');
END;

CREATE TRIGGER sync_version_parents_immutable_delete BEFORE DELETE ON sync_version_parents
WHEN NOT EXISTS (SELECT 1 FROM vault_conversion_guard)
BEGIN
  SELECT RAISE(ABORT, 'sync_version_parents rows are immutable');
END;

CREATE TRIGGER sync_version_parents_immutable_update BEFORE UPDATE ON sync_version_parents BEGIN
  SELECT RAISE(ABORT, 'sync_version_parents rows are immutable');
END;

CREATE TRIGGER sync_mark_record INSTEAD OF INSERT ON sync_mark BEGIN
  INSERT INTO sync_resource_versions (resource_kind, resource_id)
  SELECT NEW.resource_kind, NEW.resource_id
  WHERE NEW.resource_id IS NOT NULL
    AND NOT EXISTS (
      SELECT 1 FROM sync_receive_guard guard
      WHERE guard.resource_kind = NEW.resource_kind AND guard.resource_id = NEW.resource_id
    )
  ON CONFLICT (resource_kind, resource_id) DO UPDATE SET
    local_revision = local_revision + 1,
    last_changed_at = excluded.last_changed_at;
END;

CREATE TRIGGER sync_capture_attachments_d BEFORE DELETE ON attachments BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_attachments WHERE attachment_id = OLD.id
    UNION
    SELECT 'memory', memory_id FROM voice_meta WHERE attachment_id = OLD.id
    UNION
    SELECT 'memory', memory_id FROM memory_pdf_annotations WHERE layer_attachment_id = OLD.id
    UNION
    SELECT 'space', id FROM spaces WHERE image_attachment_id = OLD.id;
END;

CREATE TRIGGER sync_capture_attachments_i AFTER INSERT ON attachments BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_attachments WHERE attachment_id = NEW.id
    UNION
    SELECT 'memory', memory_id FROM voice_meta WHERE attachment_id = NEW.id
    UNION
    SELECT 'memory', memory_id FROM memory_pdf_annotations WHERE layer_attachment_id = NEW.id
    UNION
    SELECT 'space', id FROM spaces WHERE image_attachment_id = NEW.id;
END;

CREATE TRIGGER sync_capture_attachments_u BEFORE UPDATE ON attachments BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id)
    SELECT 'memory', memory_id FROM memory_attachments WHERE attachment_id = OLD.id
    UNION
    SELECT 'memory', memory_id FROM voice_meta WHERE attachment_id = OLD.id
    UNION
    SELECT 'memory', memory_id FROM memory_pdf_annotations WHERE layer_attachment_id = OLD.id
    UNION
    SELECT 'space', id FROM spaces WHERE image_attachment_id = OLD.id
    UNION
    SELECT 'memory', memory_id FROM memory_attachments WHERE attachment_id = NEW.id
    UNION
    SELECT 'memory', memory_id FROM voice_meta WHERE attachment_id = NEW.id
    UNION
    SELECT 'memory', memory_id FROM memory_pdf_annotations WHERE layer_attachment_id = NEW.id
    UNION
    SELECT 'space', id FROM spaces WHERE image_attachment_id = NEW.id;
END;

CREATE TRIGGER sync_capture_memory_pdf_annotations_i AFTER INSERT ON memory_pdf_annotations BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id) VALUES ('memory', NEW.memory_id);
END;

CREATE TRIGGER sync_capture_memory_pdf_annotations_u BEFORE UPDATE ON memory_pdf_annotations BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id) SELECT 'memory', OLD.memory_id UNION SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_memory_pdf_annotations_d BEFORE DELETE ON memory_pdf_annotations BEGIN
  INSERT INTO sync_mark (resource_kind, resource_id) VALUES ('memory', OLD.memory_id);
END;

CREATE TRIGGER automatic_space_query_i AFTER INSERT ON spaces WHEN NEW.is_automatic BEGIN
  INSERT INTO automatic_space_query_queue(space_id) VALUES (NEW.id)
  ON CONFLICT(space_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_space_query_u AFTER UPDATE OF query_string ON spaces
WHEN OLD.is_automatic IS NOT NEW.is_automatic
  OR (NEW.is_automatic AND CASE WHEN json_valid(OLD.query_string)
    THEN json_extract(OLD.query_string, '$.query') ELSE NULL END IS NOT json_extract(NEW.query_string, '$.query')) BEGIN
  INSERT INTO automatic_space_query_queue(space_id) SELECT NEW.id WHERE NEW.is_automatic
  ON CONFLICT(space_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memories_insert AFTER INSERT ON memories
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memories_update AFTER UPDATE ON memories
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memories_delete AFTER DELETE ON memories
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_tags_insert AFTER INSERT ON memory_tags
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_tags_update AFTER UPDATE ON memory_tags
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_tags_delete AFTER DELETE ON memory_tags
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_signals_insert AFTER INSERT ON memory_signals
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_signals_update AFTER UPDATE ON memory_signals
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_signals_delete AFTER DELETE ON memory_signals
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_colors_insert AFTER INSERT ON memory_colors
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_colors_update AFTER UPDATE ON memory_colors
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_colors_delete AFTER DELETE ON memory_colors
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_attachments_insert AFTER INSERT ON memory_attachments
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_attachments_update AFTER UPDATE ON memory_attachments
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_attachments_delete AFTER DELETE ON memory_attachments
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_task_items_insert AFTER INSERT ON memory_task_items
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_task_items_update AFTER UPDATE ON memory_task_items
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_task_items_delete AFTER DELETE ON memory_task_items
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_schedules_insert AFTER INSERT ON memory_schedules
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_schedules_update AFTER UPDATE ON memory_schedules
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_memory_schedules_delete AFTER DELETE ON memory_schedules
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_attachments_update BEFORE UPDATE ON attachments
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id)
  SELECT memory_id FROM memory_attachments WHERE attachment_id = OLD.id
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_attachments_delete BEFORE DELETE ON attachments
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id)
  SELECT memory_id FROM memory_attachments WHERE attachment_id = OLD.id
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_holds_insert AFTER INSERT ON held_attachments BEGIN
  INSERT INTO automatic_space_query_queue(space_id) SELECT id FROM spaces WHERE is_automatic
  ON CONFLICT(space_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_holds_update AFTER UPDATE ON held_attachments BEGIN
  INSERT INTO automatic_space_query_queue(space_id) SELECT id FROM spaces WHERE is_automatic
  ON CONFLICT(space_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_holds_delete AFTER DELETE ON held_attachments BEGIN
  INSERT INTO automatic_space_query_queue(space_id) SELECT id FROM spaces WHERE is_automatic
  ON CONFLICT(space_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER sync_capture_space_memory_removals_insert BEFORE INSERT ON space_memory_removals BEGIN
  INSERT INTO sync_mark(resource_kind, resource_id) SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_space_memory_removals_update BEFORE UPDATE ON space_memory_removals BEGIN
  INSERT INTO sync_mark(resource_kind, resource_id) SELECT 'memory', OLD.memory_id;
  INSERT INTO sync_mark(resource_kind, resource_id) SELECT 'memory', NEW.memory_id;
END;

CREATE TRIGGER sync_capture_space_memory_removals_delete BEFORE DELETE ON space_memory_removals BEGIN
  INSERT INTO sync_mark(resource_kind, resource_id) SELECT 'memory', OLD.memory_id;
END;

CREATE TRIGGER automatic_spaces_voice_meta_insert AFTER INSERT ON voice_meta
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_voice_meta_update AFTER UPDATE ON voice_meta
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (NEW.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_spaces_voice_meta_delete AFTER DELETE ON voice_meta
WHEN EXISTS (SELECT 1 FROM spaces WHERE is_automatic) BEGIN
  INSERT INTO automatic_space_memory_queue(memory_id) VALUES (OLD.memory_id)
  ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1;
END;

CREATE TRIGGER automatic_space_clock_memories_insert AFTER INSERT ON memories BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memories_update AFTER UPDATE ON memories BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memories_delete AFTER DELETE ON memories BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_tags_insert AFTER INSERT ON memory_tags BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_tags_update AFTER UPDATE ON memory_tags BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_tags_delete AFTER DELETE ON memory_tags BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_signals_insert AFTER INSERT ON memory_signals BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_signals_update AFTER UPDATE ON memory_signals BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_signals_delete AFTER DELETE ON memory_signals BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_colors_insert AFTER INSERT ON memory_colors BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_colors_update AFTER UPDATE ON memory_colors BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_colors_delete AFTER DELETE ON memory_colors BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_attachments_insert AFTER INSERT ON memory_attachments BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_attachments_update AFTER UPDATE ON memory_attachments BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_attachments_delete AFTER DELETE ON memory_attachments BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_task_items_insert AFTER INSERT ON memory_task_items BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_task_items_update AFTER UPDATE ON memory_task_items BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_task_items_delete AFTER DELETE ON memory_task_items BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_schedules_insert AFTER INSERT ON memory_schedules BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_schedules_update AFTER UPDATE ON memory_schedules BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_schedules_delete AFTER DELETE ON memory_schedules BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_held_attachments_insert AFTER INSERT ON held_attachments BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_held_attachments_update AFTER UPDATE ON held_attachments BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_held_attachments_delete AFTER DELETE ON held_attachments BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_voice_meta_insert AFTER INSERT ON voice_meta BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_voice_meta_update AFTER UPDATE ON voice_meta BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_voice_meta_delete AFTER DELETE ON voice_meta BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_attachments_insert AFTER INSERT ON attachments BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_attachments_update AFTER UPDATE ON attachments BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_attachments_delete AFTER DELETE ON attachments BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_attachment_thumbs_insert AFTER INSERT ON attachment_thumbs BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_attachment_thumbs_update AFTER UPDATE ON attachment_thumbs BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_attachment_thumbs_delete AFTER DELETE ON attachment_thumbs BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_counter_meta_insert AFTER INSERT ON counter_meta BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_counter_meta_update AFTER UPDATE ON counter_meta BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_counter_meta_delete AFTER DELETE ON counter_meta BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_links_insert AFTER INSERT ON memory_links BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_links_update AFTER UPDATE ON memory_links BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_links_delete AFTER DELETE ON memory_links BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_todo_meta_insert AFTER INSERT ON todo_meta BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_todo_meta_update AFTER UPDATE ON todo_meta BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_todo_meta_delete AFTER DELETE ON todo_meta BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_todo_reset_events_insert AFTER INSERT ON todo_reset_events BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_todo_reset_events_update AFTER UPDATE ON todo_reset_events BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_todo_reset_events_delete AFTER DELETE ON todo_reset_events BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_todo_reset_event_tasks_insert AFTER INSERT ON todo_reset_event_tasks BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_todo_reset_event_tasks_update AFTER UPDATE ON todo_reset_event_tasks BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_todo_reset_event_tasks_delete AFTER DELETE ON todo_reset_event_tasks BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_pdf_annotations_insert AFTER INSERT ON memory_pdf_annotations BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_pdf_annotations_update AFTER UPDATE ON memory_pdf_annotations BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_pdf_annotations_delete AFTER DELETE ON memory_pdf_annotations BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_removed_tags_insert AFTER INSERT ON memory_removed_tags BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_removed_tags_update AFTER UPDATE ON memory_removed_tags BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

CREATE TRIGGER automatic_space_clock_memory_removed_tags_delete AFTER DELETE ON memory_removed_tags BEGIN
  UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1;
END;

INSERT INTO automatic_space_library_clock(singleton,revision) VALUES(1,0);
INSERT INTO tag_meta(tag_name,tag_key,system_behavior) VALUES ('todo','todo','todo'),('reminder','reminder','reminder');
