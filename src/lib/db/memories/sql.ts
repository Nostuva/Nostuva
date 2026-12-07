export const createMemoryQuery = `
INSERT INTO memories (type, title, body, description, source_url, source_kind, payload_json)
VALUES ($1, $2, $3, $4, $5, $6, $7);
`;

export const updateMemoryQuery = (params: string[]) => `
UPDATE memories SET ${params.join(", ")} WHERE id = $${params.length + 1}
`;

export const getMemoryQuery = `
SELECT * FROM memories WHERE id = $1;
`;

// JSON aggregation for attachments
const attachmentsJsonAggregation = `
  COALESCE(
    json_group_array(
      CASE WHEN a.id IS NOT NULL THEN
        json_object(
          'id', a.id,
          'content_hash', a.content_hash,
          'mime_type', a.mime_type,
          'byte_size', a.byte_size,
          'width', a.width,
          'height', a.height,
          'original_name', a.original_name,
          'storage_relpath', a.storage_relpath,
          'created_at', a.created_at,
          'held_by', json((SELECT json_group_array(h.vault_space_id) FROM held_attachments h WHERE h.attachment_id = a.id))
        )
      END
    ) FILTER (WHERE a.id IS NOT NULL),
    '[]'
  ) as attachments_json
`;

// Dominant color palette aggregated as a correlated subquery so it does not
// interfere with the attachments GROUP BY. Ordered by weight (heaviest first).
const colorsJsonSubquery = `
  (
    SELECT COALESCE(
      json_group_array(json_object('hex', c.hex_color, 'weight', c.weight)),
      '[]'
    )
    FROM (
      SELECT hex_color, weight
      FROM memory_colors
      WHERE memory_id = m.id AND hex_color IS NOT NULL
      ORDER BY weight DESC
    ) c
  ) as colors_json
`;

export const getMemoryWithAttachmentsQuery = `
  SELECT
    m.*,
    ${attachmentsJsonAggregation},
    ${colorsJsonSubquery}
  FROM memories m
  LEFT JOIN memory_attachments ma ON ma.memory_id = m.id
  LEFT JOIN attachments a ON a.id = ma.attachment_id
  WHERE m.id = $1 AND m.deleted_at IS NULL
  GROUP BY m.id
`;

export const listMemoriesWithAttachmentsQuery = `
  SELECT
    m.*,
    ${attachmentsJsonAggregation}
  FROM memories m
  LEFT JOIN memory_attachments ma ON ma.memory_id = m.id
  LEFT JOIN attachments a ON a.id = ma.attachment_id
  WHERE m.deleted_at IS NULL
  GROUP BY m.id
  ORDER BY m.date_at DESC, m.id DESC
`;

/** One lean row per live memory, in dashboard order: enough to lay out cards. */
export const listMemoryIndexQuery = `
  SELECT
    m.id,
    m.type,
    m.date_at,
    m.created_at,
    m.updated_at,
    m.is_pinned,
    (SELECT a.width FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id
      WHERE ma.memory_id = m.id ORDER BY ma.attachment_id LIMIT 1) AS width,
    (SELECT a.height FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id
      WHERE ma.memory_id = m.id ORDER BY ma.attachment_id LIMIT 1) AS height,
    (SELECT count(*) FROM memory_attachments ma WHERE ma.memory_id = m.id) AS attachment_count
  FROM memories m
  WHERE m.deleted_at IS NULL
  ORDER BY m.date_at DESC, m.id DESC
`;

/** Top-level note blocks a card can show; one more marks the note as cut. */
export const CARD_NOTE_BLOCKS = 15;

/** A note body cut to the blocks a card shows; other bodies unchanged. */
export function cardBodyOf(table: string): string {
  return `CASE
      WHEN ${table}.type = 'note' AND json_valid(${table}.body)
        AND json_type(${table}.body, '$.content') = 'array'
        AND json_array_length(${table}.body, '$.content') > ${CARD_NOTE_BLOCKS}
      THEN json_set(${table}.body, '$.content', json((
        SELECT json_group_array(json(block.value))
        FROM (SELECT value FROM json_each(${table}.body, '$.content') ORDER BY key LIMIT ${CARD_NOTE_BLOCKS}) block
      )))
      ELSE ${table}.body
    END`;
}

/** A voice memory's length and waveform for its card; null for other kinds. */
export function voiceCardOf(table: string): string {
  return `(SELECT json_object('duration_ms', v.duration_ms, 'waveform', v.waveform)
      FROM voice_meta v WHERE v.memory_id = ${table}.id)`;
}

/** A link payload without its page text; other payloads unchanged. */
export function cardPayloadOf(table: string): string {
  return `CASE
      WHEN ${table}.type = 'link' AND json_valid(${table}.payload_json)
      THEN json_remove(${table}.payload_json, '$.readableText')
      ELSE ${table}.payload_json
    END`;
}

/**
 * Card rows for the given ids (a JSON array in $1). A note keeps only its
 * first blocks and a link drops its page text, so a screenful of cards
 * stays small however long the memories are.
 */
export const listMemoryCardsQuery = `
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
    m.date_at,
    m.date_source,
    ${voiceCardOf("m")} AS voice_card_json,
    ${attachmentsJsonAggregation}
  FROM memories m
  LEFT JOIN memory_attachments ma ON ma.memory_id = m.id
  LEFT JOIN attachments a ON a.id = ma.attachment_id
  WHERE m.id IN (SELECT value FROM json_each($1)) AND m.deleted_at IS NULL
  GROUP BY m.id
`;

/** Card rows for the newest live memories, for the first screen. ($1 = count) */
export const listRecentMemoryCardsQuery = listMemoryCardsQuery.replace(
  "WHERE m.id IN (SELECT value FROM json_each($1)) AND m.deleted_at IS NULL",
  `WHERE m.id IN (
    SELECT id FROM memories WHERE deleted_at IS NULL
    ORDER BY date_at DESC, id DESC LIMIT $1
  )`,
);
