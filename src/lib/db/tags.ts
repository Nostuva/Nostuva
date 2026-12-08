import { invoke } from "@tauri-apps/api/core";
import { getDb } from "./index";
import { ensureTodoMeta } from "./todos";
import { syncMemoryTasks } from "$lib/commands/schedules";
import { getMemoryAutoTags, type AutoTag } from "../commands/signals";
import { tagKey } from "../utils/tagName";

export type { AutoTag };

export interface TagMeta {
  tag_name: string;
  color: string | null;
  icon: string | null;
  system_behavior: string | null;
}

export type TagPlacement = "row" | "chip";

export interface TagWithMeta {
  tag_name: string;
  added_by: "user" | "auto";
  color: string | null;
  icon: string | null;
  system_behavior: string | null;
}

export interface TagPoolEntry {
  name: string;
  key: string;
  added_by: "user" | "auto";
  count: number;
}

export function orderedTagNames(
  rows: readonly TagWithMeta[],
  autoTags: readonly AutoTag[],
): string[] {
  const confidenceOrder = new Map(
    autoTags.map((tag, index) => [tagKey(tag.tag_name), index]),
  );
  const rank = (row: TagWithMeta) =>
    confidenceOrder.get(tagKey(row.tag_name)) ?? confidenceOrder.size;
  const user = rows.filter(row => row.added_by === "user");
  const auto = rows
    .filter(row => row.added_by === "auto")
    .sort((a, b) => rank(a) - rank(b));
  return [...user, ...auto].map(row => row.tag_name);
}

export function automaticTagKeys(
  autoTags: readonly AutoTag[],
): ReadonlySet<string> {
  return new Set(autoTags.map(tag => tagKey(tag.tag_name)));
}

export async function getTagMeta(tagName: string): Promise<TagMeta | null> {
  const db = await getDb();
  const res = await db.select<TagMeta[]>(
    `SELECT tag_name, color, icon, system_behavior FROM tag_meta WHERE tag_key = $1`,
    [tagKey(tagName)],
  );
  return res[0] || null;
}

export async function setTagMeta(
  tagName: string,
  meta: Partial<Omit<TagMeta, "tag_name">>,
): Promise<void> {
  const db = await getDb();
  const exists = await getTagMeta(tagName);
  if (exists) {
    const fields: string[] = [];
    const values: any[] = [];
    let idx = 1;

    if (meta.color !== undefined) {
      fields.push(`color = $${idx++}`);
      values.push(meta.color);
    }
    if (meta.icon !== undefined) {
      fields.push(`icon = $${idx++}`);
      values.push(meta.icon);
    }
    if (meta.system_behavior !== undefined) {
      fields.push(`system_behavior = $${idx++}`);
      values.push(meta.system_behavior);
    }

    if (fields.length === 0) return;
    values.push(tagKey(tagName));
    await db.execute(
      `UPDATE tag_meta SET ${fields.join(", ")} WHERE tag_key = $${idx}`,
      values,
    );
  } else {
    await db.execute(
      `INSERT INTO tag_meta (tag_name, tag_key, color, icon, system_behavior)
       VALUES (
         COALESCE((SELECT tag_name FROM memory_tags WHERE tag_key = $2 LIMIT 1), $1),
         $2, $3, $4, $5
       )`,
      [
        tagName,
        tagKey(tagName),
        meta.color || null,
        meta.icon || null,
        meta.system_behavior || null,
      ],
    );
  }
}

export async function listTagPool(
  prefix: string,
  limit: number = 10,
): Promise<TagPoolEntry[]> {
  return invoke("list_tag_pool", { prefix, limit });
}

export async function listTagsByPrefix(
  prefix: string,
  limit: number = 10,
): Promise<string[]> {
  const pool = await listTagPool(prefix, limit);
  return pool.map(entry => entry.name);
}

export async function attachTags(
  memoryId: string,
  tagNames: string[],
  placement: TagPlacement = "row",
): Promise<void> {
  for (const tag of tagNames) {
    await invoke("add_memory_tag", { memoryId, tag, placement });
  }
  await applyTagBehaviours(memoryId, tagNames);
}

/** Runs system-tag side effects for tags a memory already gained. */
export async function applyTagBehaviours(
  memoryId: string,
  tagNames: string[],
): Promise<void> {
  for (const tag of tagNames) {
    const meta = await getTagMeta(tag);
    if (meta?.system_behavior === "todo") {
      await ensureTodoMeta(memoryId);
      await syncMemoryTasks(memoryId);
    }
  }
}

export async function detachTags(
  memoryId: string,
  tagNames: string[],
  placement: TagPlacement = "row",
): Promise<void> {
  for (const tag of tagNames) {
    await invoke("remove_memory_tag", { memoryId, tag, placement });
  }
}

export async function removeTagFromRow(
  memoryId: string,
  tag: string,
): Promise<{ explicit: boolean }> {
  const explicit = await invoke<boolean>("remove_memory_tag", {
    memoryId,
    tag,
    placement: "row",
  });
  return { explicit };
}

export async function getTagsForMemory(memoryId: string): Promise<string[]> {
  const db = await getDb();
  const res = await db.select<{ tag_name: string }[]>(
    `SELECT tag_name FROM memory_tags WHERE memory_id = $1`,
    [memoryId],
  );
  return res.map(r => r.tag_name);
}

export async function getTagsWithMeta(
  memoryId: string,
): Promise<TagWithMeta[]> {
  const db = await getDb();
  return db.select<TagWithMeta[]>(
    `SELECT mt.tag_name, mt.added_by, tm.color, tm.icon, tm.system_behavior
     FROM memory_tags mt
     LEFT JOIN tag_meta tm ON tm.tag_key = mt.tag_key
     WHERE mt.memory_id = $1`,
    [memoryId],
  );
}

export async function getAutoTagsForMemory(
  memoryId: string,
): Promise<AutoTag[]> {
  return getMemoryAutoTags(memoryId);
}
