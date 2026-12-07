import { invoke } from "@tauri-apps/api/core";
import {
  addSpaceMemoriesByHand,
  removeSpaceMemoriesByHand,
} from "../../commands/automaticSpaces";
import type {
  CreateSpaceInput,
  LockedSpaceCandidate,
  Space,
  SpaceDetail,
  SpaceMemory,
} from "$lib/types";
import { tagKey, uniqueTagsByKey } from "../../utils/tagName";
import { getDb } from "../index";
import {
  deleteLockedTagsQuery,
  deleteSpaceQuery,
  getSpaceDetailBySlugQuery,
  getSpaceSummaryByIdQuery,
  insertLockedTagsBulkQuery,
  listSpacesQuery,
  listMemorySpaceIdsQuery,
  updateSpaceMetaQuery,
  updateSpaceTimestampQuery,
  updateSpaceVisualsQuery,
  validateAttachmentQuery,
} from "./sql";

// ── Helpers ────────────────────────────────────────────────────────────────

function normalizeOptionalText(value?: string | null): string | null {
  const trimmed = value?.trim();
  return trimmed ? trimmed : null;
}

function normalizeTagNames(tagNames: string[]): string[] {
  return uniqueTagsByKey(tagNames.map(tag => tag.trim()).filter(Boolean));
}

function parseJsonArray<T>(value: string | null | undefined): T[] {
  if (!value) return [];
  try {
    const parsed = JSON.parse(value);
    return Array.isArray(parsed) ? (parsed as T[]) : [];
  } catch {
    return [];
  }
}

async function validateSpaceImageAttachment(
  id?: string | null,
): Promise<string | null> {
  const normalized = normalizeOptionalText(id);
  if (!normalized) return null;

  const db = await getDb();
  const rows = await db.select<{ mime_type: string }[]>(
    validateAttachmentQuery,
    [normalized],
  );
  if (rows.length === 0) throw new Error("Can't find that image");
  if (!rows[0].mime_type.startsWith("image/"))
    throw new Error("Choose an image file for the space");

  return normalized;
}

export async function getSpaceSummaryById(id: string): Promise<Space> {
  const db = await getDb();
  const rows = await db.select<Space[]>(getSpaceSummaryByIdQuery, [id]);
  if (rows.length === 0) throw new Error("Can't find that space");
  return rows[0];
}

type SpaceDetailRow = Space & {
  locked_tags_json: string | null;
  memories_json: string | null;
};

function mapSpaceDetailRow(row: SpaceDetailRow): SpaceDetail {
  return {
    id: row.id,
    name: row.name,
    slug: row.slug,
    query_string: row.query_string ?? "",
    is_automatic: row.is_automatic ?? 0,
    hide_from_dashboard: row.hide_from_dashboard ?? 0,
    backdrop: row.backdrop ?? "field",
    icon: row.icon,
    image_attachment_id: row.image_attachment_id,
    memory_count: row.memory_count,
    created_at: row.created_at,
    updated_at: row.updated_at,
    locked_tags: parseJsonArray<string>(row.locked_tags_json),
    memories: parseJsonArray<SpaceMemory>(row.memories_json),
  };
}

// ── Exported functions ──────────────────────────────────────────────────────

export async function listSpaces(): Promise<Space[]> {
  const db = await getDb();
  return await db.select<Space[]>(listSpacesQuery);
}

export async function createSpace(input: CreateSpaceInput): Promise<Space> {
  const spaceId = await invoke<string>("create_space", {
    name: input.name,
    memoryIds: input.memory_ids,
    backdrop: input.backdrop,
  });
  return getSpaceSummaryById(spaceId);
}

export async function deleteSpace(spaceId: string): Promise<void> {
  const db = await getDb();
  await db.execute(deleteSpaceQuery, [spaceId]);
}

export async function updateSpaceMeta(
  spaceId: string,
  name: string,
): Promise<Space> {
  const db = await getDb();
  const result = await db.execute(updateSpaceMetaQuery, [
    normalizeOptionalText(name),
    Date.now(),
    spaceId,
  ]);
  if (result.rowsAffected === 0) throw new Error("Can't find that space");
  return getSpaceSummaryById(spaceId);
}

export async function updateSpaceVisuals(
  spaceId: string,
  icon: string,
  imageAttachmentId?: string,
): Promise<Space> {
  const db = await getDb();
  const nextIcon = normalizeOptionalText(icon);
  const nextImageId = await validateSpaceImageAttachment(imageAttachmentId);

  await db.execute(updateSpaceVisualsQuery, [
    nextIcon,
    nextImageId,
    Date.now(),
    spaceId,
  ]);
  return getSpaceSummaryById(spaceId);
}

export async function addMemoriesToSpace(
  spaceId: string,
  memoryIds: string[],
): Promise<void> {
  if (!memoryIds.length) return;

  await addSpaceMemoriesByHand(spaceId, memoryIds);
}

export async function listMemorySpaceIds(memoryId: string): Promise<string[]> {
  const db = await getDb();
  const rows = await db.select<{ space_id: string }[]>(
    listMemorySpaceIdsQuery,
    [memoryId],
  );
  return rows.map(row => row.space_id);
}

export async function removeMemoryFromSpace(
  spaceId: string,
  memoryId: string,
): Promise<void> {
  await removeSpaceMemoriesByHand(spaceId, [memoryId]);
}

export async function setLockedTags(
  spaceId: string,
  tagNames: string[],
): Promise<void> {
  const db = await getDb();
  const normalizedTags = normalizeTagNames(tagNames);

  await db.execute(deleteLockedTagsQuery, [spaceId]);

  if (normalizedTags.length > 0) {
    await db.execute(
      insertLockedTagsBulkQuery(normalizedTags.length),
      normalizedTags.flatMap(tag => [spaceId, tag, tagKey(tag)]),
    );
  }

  await db.execute(updateSpaceTimestampQuery, [Date.now(), spaceId]);
}

export async function getSpace(slug: string): Promise<SpaceDetail> {
  const db = await getDb();
  const rows = await db.select<SpaceDetailRow[]>(getSpaceDetailBySlugQuery, [
    slug,
  ]);

  if (rows.length === 0) throw new Error("Can't find that space");

  const row = rows[0];
  return mapSpaceDetailRow(row);
}

// ── Invoke-based commands (require Rust crypto / filesystem) ─────────────────

export async function lockSpace(
  spaceId: string,
  password: string,
): Promise<void> {
  return invoke("lock_space", { spaceId, password });
}

// ── Light locked-space add flow ───────────────────────────────────────────────

/**
 * Resolve locked spaces that match the given password.
 * Returns minimal candidate metadata — no decrypted content.
 * Does NOT perform a session unlock.
 */
export async function resolveLockedSpacesByPassword(
  password: string,
): Promise<LockedSpaceCandidate[]> {
  return invoke("resolve_locked_spaces_by_password", { password });
}

/**
 * Add memories to an already-locked space using a light-unlock that verifies
 * the password, encrypts the new memories, and inserts membership rows —
 * without creating a session unlock or exposing the space globally.
 */
export async function addMemoriesToLockedSpace(
  spaceId: string,
  memoryIds: string[],
  password: string,
): Promise<void> {
  return invoke("add_memories_to_locked_space", {
    spaceId,
    memoryIds,
    password,
  });
}
