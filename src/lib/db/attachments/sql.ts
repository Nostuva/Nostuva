// SQL queries for attachment operations

export const getAttachmentQuery = `
  SELECT * FROM attachments WHERE id = $1
`;

export const getAttachmentByHashQuery = `
  SELECT * FROM attachments WHERE content_hash = $1
`;

export const deleteAttachmentQuery = `
  DELETE FROM attachments WHERE id = $1
`;

export const listAttachmentsQuery = `
  SELECT * FROM attachments ORDER BY created_at DESC LIMIT $1 OFFSET $2
`;

// Thumbnail queries
export const createThumbQuery = `
  INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, storage_relpath)
  VALUES ($1, $2, $3, $4)
`;

export const getThumbsForAttachmentQuery = `
  SELECT * FROM attachment_thumbs WHERE attachment_id = $1
`;

export const deleteThumbsForAttachmentQuery = `
  DELETE FROM attachment_thumbs WHERE attachment_id = $1
`;

// Query attachments for a memory via the join table
export const getAttachmentsForMemoryQuery = `
  SELECT a.* FROM attachments a
  JOIN memory_attachments ma ON ma.attachment_id = a.id
  WHERE ma.memory_id = $1
  ORDER BY ma.position, ma.created_at
`;
