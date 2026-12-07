import { error } from "@sveltejs/kit";
import { warn } from "@tauri-apps/plugin-log";
import { getMemoryWithAttachments } from "$lib/db";
import { getCounterEntries, getCounterMeta } from "$lib/db/counters";
import {
  getTagsWithMeta,
  getAutoTagsForMemory,
  orderedTagNames,
  type AutoTag,
  type TagMeta,
} from "$lib/db/tags";
import { getTodoMeta } from "$lib/db/todos";
import { keepCounterSnapshot } from "$lib/utils/counterSnapshots";
import { publishMemoryRow } from "$lib/utils/memoryRows.svelte";
import { tagKey } from "$lib/utils/tagName";
import { listMemorySchedules } from "$lib/commands/schedules";
import { firstPicture, loadsSpeculatively } from "$lib/scene/warmStill";
import type { MemorySchedule } from "$types";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ params, depends }) => {
  depends(`memory:${params.id}`);

  const fetchedAt = Date.now();
  const [memory, tagsWithMeta, autoTagDetails] = await Promise.all([
    getMemoryWithAttachments(params.id),
    getTagsWithMeta(params.id),
    getAutoTagsForMemory(params.id).catch((reason): AutoTag[] => {
      warn(`Automatic tag details unavailable for [${params.id}]: ${reason}`);
      return [];
    }),
  ]);

  if (!memory) {
    error(404, "Memory not found");
  }
  publishMemoryRow(memory, fetchedAt);

  const tags = orderedTagNames(tagsWithMeta, autoTagDetails);
  const automaticKeys = new Set(
    tagsWithMeta
      .filter(t => t.added_by === "auto")
      .map(t => tagKey(t.tag_name)),
  );
  const autoTags = autoTagDetails.filter(t =>
    automaticKeys.has(tagKey(t.tag_name)),
  );
  const tagMetas: Record<string, TagMeta | null> = {};
  for (const { tag_name, color, icon, system_behavior } of tagsWithMeta) {
    tagMetas[tag_name] =
      color || icon || system_behavior
        ? { tag_name, color, icon, system_behavior }
        : null;
  }

  const todoMeta = tags.some(tag => tagKey(tag) === "todo")
    ? await getTodoMeta(params.id)
    : null;

  let schedules: MemorySchedule[] = [];
  if (memory.type === "note") {
    try {
      schedules = await listMemorySchedules(params.id);
    } catch {
      schedules = [];
    }
  }

  const isCounter = memory.type === "counter";
  const [counterMeta, counterEntries] = isCounter
    ? await Promise.all([
        getCounterMeta(params.id),
        getCounterEntries(params.id),
      ])
    : [null, []];

  if (isCounter && !counterMeta) {
    error(404, "Counter metadata not found");
  }
  if (counterMeta) keepCounterSnapshot(params.id, counterMeta, counterEntries);
  await firstPicture({ memory, counterMeta }, loadsSpeculatively(params.id));

  return {
    memory,
    tags,
    tagMetas,
    autoTags,
    todoMeta,
    schedules,
    counterMeta,
    counterEntries,
  };
};
