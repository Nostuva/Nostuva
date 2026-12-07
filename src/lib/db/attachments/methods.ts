import { getDb } from "../index";
import {
  getAttachmentQuery,
  getAttachmentByHashQuery,
  deleteAttachmentQuery,
  listAttachmentsQuery,
  createThumbQuery,
  getThumbsForAttachmentQuery,
  deleteThumbsForAttachmentQuery,
  getAttachmentsForMemoryQuery,
} from "./sql";
import type { Attachment, AttachmentThumb } from "$types";

export async function getAttachment(id: string): Promise<Attachment | null> {
  const db = await getDb();
  const result = await db.select<Attachment[]>(getAttachmentQuery, [id]);
  return result[0] || null;
}

export async function getAttachmentByHash(
  contentHash: string,
): Promise<Attachment | null> {
  const db = await getDb();
  const result = await db.select<Attachment[]>(getAttachmentByHashQuery, [
    contentHash,
  ]);
  return result[0] || null;
}

export async function deleteAttachment(id: string): Promise<void> {
  const db = await getDb();
  await db.execute(deleteThumbsForAttachmentQuery, [id]);
  await db.execute(deleteAttachmentQuery, [id]);
}

export async function listAttachments(
  limit: number = 50,
  offset: number = 0,
): Promise<Attachment[]> {
  const db = await getDb();
  return await db.select<Attachment[]>(listAttachmentsQuery, [limit, offset]);
}

export async function getThumbsForAttachment(
  attachmentId: string,
): Promise<AttachmentThumb[]> {
  const db = await getDb();
  return await db.select<AttachmentThumb[]>(getThumbsForAttachmentQuery, [
    attachmentId,
  ]);
}

export async function getAttachmentsForMemory(
  memoryId: string,
): Promise<Attachment[]> {
  const db = await getDb();
  return await db.select<Attachment[]>(getAttachmentsForMemoryQuery, [
    memoryId,
  ]);
}

export function getMemoryTypeFromMime(
  mimeType: string,
): "image" | "video" | "file" {
  if (mimeType.startsWith("image/")) return "image";
  if (mimeType.startsWith("video/")) return "video";
  return "file";
}
