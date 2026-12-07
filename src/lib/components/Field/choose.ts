import type { Memory } from "$types";
import { isFieldThumbnailBroken } from "./broken";
import { FIELD_LIMIT, type FieldItem } from "./types";

const MIX_ORDER = [
  "note",
  "link",
  "document",
  "video",
  "counter",
  "voice",
  "file",
] as const;

const GROUPS = 4;
const LONGEST_TITLE = 100;

export interface ChooseOptions {
  limit?: number;
  prefer?: readonly string[];
  skip?: ReadonlySet<string>;
}

export function isFieldEligible(memory: Memory): boolean {
  if (memory.deleted_at) return false;
  if (memory.attachments?.some(file => file.held_by?.length)) return false;
  if (memory.type === "image") {
    const file = memory.attachments?.[0];
    return !!file && !isFieldThumbnailBroken(file.id);
  }
  if (memory.type === "note") {
    if ((memory.title?.length ?? 0) > LONGEST_TITLE) return false;
    return !!(memory.title?.trim() || memory.body);
  }
  return true;
}

function memoryDate(memory: Memory) {
  return memory.date_at ?? memory.created_at;
}

function newestFirst(a: Memory, b: Memory) {
  return memoryDate(b) - memoryDate(a) || (a.id < b.id ? 1 : -1);
}

function byType(memories: Memory[]) {
  const lanes = new Map<string, Memory[]>();
  for (const memory of memories) {
    const lane = lanes.get(memory.type) ?? [];
    lane.push(memory);
    lanes.set(memory.type, lane);
  }
  for (const lane of lanes.values()) lane.sort(newestFirst);
  return lanes;
}

export function chooseFieldMemories(
  memories: readonly Memory[],
  { limit = FIELD_LIMIT, prefer = [], skip }: ChooseOptions = {},
): Memory[] {
  const cap = Math.min(limit, FIELD_LIMIT);
  const eligible = memories.filter(
    memory => isFieldEligible(memory) && !skip?.has(memory.id),
  );
  const known = new Map(eligible.map(memory => [memory.id, memory]));
  const chosen = new Map<string, Memory>();

  for (const id of prefer) {
    const memory = known.get(id);
    if (memory && chosen.size < cap) chosen.set(id, memory);
  }

  const lanes = byType(eligible.filter(memory => !chosen.has(memory.id)));
  const photos = lanes.get("image") ?? [];
  const photoTarget = Math.ceil(cap / 2);
  const chosenPhotos = [...chosen.values()].filter(
    memory => memory.type === "image",
  ).length;
  for (const photo of photos.splice(
    0,
    Math.max(0, photoTarget - chosenPhotos),
  )) {
    if (chosen.size < cap) chosen.set(photo.id, photo);
  }

  const mix = MIX_ORDER.map(type => lanes.get(type) ?? []);
  const others = [...lanes.entries()]
    .filter(([type]) => type !== "image" && !MIX_ORDER.some(t => t === type))
    .map(([, lane]) => lane);
  const turns = [...mix, ...others];
  while (chosen.size < cap && turns.some(lane => lane.length)) {
    for (const lane of turns) {
      const memory = lane.shift();
      if (memory && chosen.size < cap) chosen.set(memory.id, memory);
    }
  }

  for (const photo of photos) {
    if (chosen.size < cap) chosen.set(photo.id, photo);
  }

  return [...chosen.values()].sort(
    (a, b) => Number(b.type === "image") - Number(a.type === "image"),
  );
}

function unit(id: string, salt: number) {
  let h = 2166136261 ^ salt;
  for (let i = 0; i < id.length; i++) {
    h = Math.imul(h ^ id.charCodeAt(i), 16777619);
  }
  return ((h >>> 0) % 100000) / 100000;
}

export function buildItems(memories: readonly Memory[]): FieldItem[] {
  const n = memories.length;
  const recency = [...memories].sort(newestFirst);
  const place = new Map(recency.map((memory, index) => [memory.id, index]));
  const seen = new Array<number>(GROUPS).fill(0);
  const slots = new Map<string, { group: number; groupIndex: number }>();
  recency.forEach((memory, index) => {
    const group = Math.min(GROUPS - 1, Math.floor((index * GROUPS) / n));
    slots.set(memory.id, { group, groupIndex: seen[group]++ });
  });

  return memories.map((memory, order) => {
    const index = place.get(memory.id) ?? 0;
    const slot = slots.get(memory.id)!;
    return {
      id: memory.id,
      memory,
      order,
      rank: unit(memory.id, 3),
      phase: unit(memory.id, 7) * Math.PI * 2,
      age: n > 1 ? index / (n - 1) : 0,
      group: slot.group,
      groupIndex: slot.groupIndex,
    };
  });
}

export function repeatItems(items: FieldItem[], count: number): FieldItem[] {
  if (items.length === 0 || items.length >= count) return items;
  const out = [...items];
  for (let k = items.length; k < count; k++) {
    const source = items[k % items.length];
    const copy = Math.floor(k / items.length);
    out.push({
      ...source,
      id: `${source.id}~${copy}`,
      order: k,
      rank: unit(source.id, 3 + copy),
      phase: unit(source.id, 7 + copy) * Math.PI * 2,
    });
  }
  return out;
}
