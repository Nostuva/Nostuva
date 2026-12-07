import { cardBodyOf, cardPayloadOf, voiceCardOf } from "../memories/sql";

export const listSpacesQuery = `
SELECT
  s.id,
  s.name,
  s.slug,
  s.query_string,
  s.is_automatic,
  s.hide_from_dashboard,
  s.backdrop,
  s.icon,
  s.image_attachment_id,
  s.created_at,
  s.updated_at,
  (
    SELECT COUNT(*)
    FROM effective_space_memories sm
    JOIN memories m ON m.id = sm.memory_id
    WHERE sm.space_id = s.id AND m.deleted_at IS NULL
  ) AS memory_count,
  (
    SELECT COUNT(*)
    FROM space_locked_tags slt
    WHERE slt.space_id = s.id
  ) AS locked_tag_count
FROM spaces s
ORDER BY s.updated_at DESC
`;

export const getSpaceSummaryByIdQuery = `
SELECT
  s.id,
  s.name,
  s.slug,
  s.query_string,
  s.is_automatic,
  s.hide_from_dashboard,
  s.backdrop,
  s.icon,
  s.image_attachment_id,
  s.created_at,
  s.updated_at,
  (
    SELECT COUNT(*)
    FROM effective_space_memories sm
    JOIN memories m ON m.id = sm.memory_id
    WHERE sm.space_id = s.id AND m.deleted_at IS NULL
  ) AS memory_count
FROM spaces s
WHERE s.id = $1
LIMIT 1
`;

export const getSpaceBySlugQuery = `
SELECT
  s.id,
  s.name,
  s.slug,
  s.query_string,
  s.is_automatic,
  s.hide_from_dashboard,
  s.backdrop,
  s.icon,
  s.image_attachment_id,
  s.created_at,
  s.updated_at,
  (
    SELECT COUNT(*)
    FROM effective_space_memories sm
    JOIN memories m ON m.id = sm.memory_id
    WHERE sm.space_id = s.id AND m.deleted_at IS NULL
  ) AS memory_count
FROM spaces s
WHERE s.slug = $1
LIMIT 1
`;

export const getSpaceLockedTagsQuery = `
SELECT tag_name
FROM space_locked_tags
WHERE space_id = $1
ORDER BY tag_name ASC
`;

export const getSpaceMemoriesQuery = `
SELECT
  m.id,
  m.type,
  m.title,
  m.body,
  m.description,
  m.source_url,
  m.source_kind,
  m.payload_json,
  m.created_at,
  m.updated_at,
  m.deleted_at,
  m.is_pinned
FROM memories m
JOIN effective_space_memories sm ON sm.memory_id = m.id
WHERE sm.space_id = $1 AND m.deleted_at IS NULL
ORDER BY m.created_at DESC, m.id DESC
`;

export const getSpaceDetailBySlugQuery = `
SELECT
  s.id,
  s.name,
  s.slug,
  s.query_string,
  s.is_automatic,
  s.hide_from_dashboard,
  s.backdrop,
  s.icon,
  s.image_attachment_id,
  s.created_at,
  s.updated_at,
  (
    SELECT COUNT(*)
    FROM effective_space_memories sm
    JOIN memories m ON m.id = sm.memory_id
    WHERE sm.space_id = s.id AND m.deleted_at IS NULL
  ) AS memory_count,
  COALESCE(
    (
      SELECT json_group_array(tag_name)
      FROM (
        SELECT slt.tag_name
        FROM space_locked_tags slt
        WHERE slt.space_id = s.id
        ORDER BY slt.tag_name ASC
      )
    ),
    '[]'
  ) AS locked_tags_json,
  COALESCE(
    (
      SELECT json_group_array(
        json_object(
          'id', memory_rows.id,
          'type', memory_rows.type,
          'title', memory_rows.title,
          'body', memory_rows.body,
          'description', memory_rows.description,
          'source_url', memory_rows.source_url,
          'source_kind', memory_rows.source_kind,
          'payload_json', memory_rows.payload_json,
          'created_at', memory_rows.created_at,
          'updated_at', memory_rows.updated_at,
          'deleted_at', memory_rows.deleted_at,
          'is_pinned', memory_rows.is_pinned,
          'voice_card', json(memory_rows.voice_card_json),
          'attachments', json(memory_rows.attachments_json)
        )
      )
      FROM (
        SELECT
          m.id,
          m.type,
          m.title,
          ${cardBodyOf("m")} AS body,
          m.description,
          m.source_url,
          m.source_kind,
          ${cardPayloadOf("m")} AS payload_json,
          m.created_at,
          m.updated_at,
          m.deleted_at,
          m.is_pinned,
          ${voiceCardOf("m")} AS voice_card_json,
          COALESCE(
            (
              SELECT json_group_array(
                json_object(
                  'id', a.id,
                  'content_hash', a.content_hash,
                  'mime_type', a.mime_type,
                  'byte_size', a.byte_size,
                  'width', a.width,
                  'height', a.height,
                  'original_name', a.original_name,
                  'storage_relpath', a.storage_relpath,
                  'created_at', a.created_at
                )
              )
              FROM (
                SELECT
                  a.id,
                  a.content_hash,
                  a.mime_type,
                  a.byte_size,
                  a.width,
                  a.height,
                  a.original_name,
                  a.storage_relpath,
                  a.created_at
                FROM memory_attachments ma
                JOIN attachments a ON a.id = ma.attachment_id
                WHERE ma.memory_id = m.id
                ORDER BY COALESCE(ma.position, 2147483647) ASC, ma.created_at ASC
              ) AS a
            ),
            '[]'
          ) AS attachments_json
        FROM memories m
        JOIN effective_space_memories sm ON sm.memory_id = m.id
        WHERE sm.space_id = s.id AND m.deleted_at IS NULL
        ORDER BY m.created_at DESC, m.id DESC
      ) AS memory_rows
    ),
    '[]'
  ) AS memories_json
FROM spaces s
WHERE s.slug = $1
LIMIT 1
`;

export const deleteSpaceQuery = `
DELETE FROM spaces WHERE id = $1
`;

export const updateSpaceMetaQuery = `
UPDATE spaces
SET name = $1, updated_at = $2
WHERE id = $3
`;

export const updateSpaceVisualsQuery = `
UPDATE spaces
SET icon = $1, image_attachment_id = $2, updated_at = $3
WHERE id = $4
`;

export const updateSpaceTimestampQuery = `
UPDATE spaces
SET updated_at = $1
WHERE id = $2
`;

export const validateAttachmentQuery = `
SELECT mime_type
FROM attachments
WHERE id = $1
LIMIT 1
`;

export const deleteLockedTagsQuery = `
DELETE FROM space_locked_tags
WHERE space_id = $1
`;

export const insertLockedTagQuery = `
INSERT OR IGNORE INTO space_locked_tags (space_id, tag_name, tag_key)
VALUES ($1, $2, $3)
`;

export function insertLockedTagsBulkQuery(valueCount: number): string {
  const values = Array.from({ length: valueCount }, (_, index) => {
    const base = index * 3;
    return `($${base + 1}, $${base + 2}, $${base + 3})`;
  }).join(",\n");

  return `
INSERT OR IGNORE INTO space_locked_tags (space_id, tag_name, tag_key)
VALUES
${values}
`;
}

export const listMemorySpaceIdsQuery = `
SELECT space_id
FROM effective_space_memories
WHERE memory_id = $1
ORDER BY added_at ASC
`;
