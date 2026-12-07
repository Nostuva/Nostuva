import { SvelteMap } from "svelte/reactivity";
import { getMemoryAutoTags, getMemorySignals } from "$lib/commands/signals";
import { getDb } from "$lib/db";

export interface StoredReads {
  words: string[];
  tags: string[];
}

const MAX_WORDS = 4;
const MAX_TAGS = 3;
const MODEL_TAG_SOURCE = "embedding_";
const FETCH_PARALLEL = 4;
const EDGE_PUNCTUATION = /^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu;

const cache = new SvelteMap<string, StoredReads>();
const requested = new Set<string>();

export function storedReads(id: string): StoredReads | undefined {
  return cache.get(id);
}

export function wordsOf(text: string): string[] {
  const words: string[] = [];
  for (const raw of text.split(/\s+/)) {
    const word = raw.replace(EDGE_PUNCTUATION, "");
    if (word.length >= 2 && !words.includes(word)) words.push(word);
    if (words.length === MAX_WORDS) break;
  }
  return words;
}

function textOf(data: unknown): string {
  if (!data || typeof data !== "object") return "";
  const text = (data as { text?: unknown }).text;
  return typeof text === "string" ? text.trim() : "";
}

async function readOne(id: string): Promise<StoredReads> {
  const [signals, tags] = await Promise.all([
    getMemorySignals(id).catch(() => []),
    getMemoryAutoTags(id).catch(() => []),
  ]);
  const ocr = signals.find(s => s.signal_type === "ocr");
  const modelTags = tags.filter(tag =>
    tag.source?.startsWith(MODEL_TAG_SOURCE),
  );
  return {
    words: wordsOf(textOf(ocr?.data)),
    tags: modelTags.slice(0, MAX_TAGS).map(tag => tag.tag_name),
  };
}

export async function loadStoredReads(ids: readonly string[]) {
  const fresh = ids.filter(id => !requested.has(id));
  fresh.forEach(id => requested.add(id));
  for (let at = 0; at < fresh.length; at += FETCH_PARALLEL) {
    await Promise.all(
      fresh.slice(at, at + FETCH_PARALLEL).map(async id => {
        cache.set(id, await readOne(id));
      }),
    );
  }
}

export function forgetStoredReads() {
  cache.clear();
  requested.clear();
}

export async function memoriesWithStoredText(limit: number): Promise<string[]> {
  try {
    const db = await getDb();
    const rows = await db.select<{ memory_id: string }[]>(
      `SELECT s.memory_id AS memory_id
       FROM memory_signals s
       JOIN memories m ON m.id = s.memory_id
       WHERE m.deleted_at IS NULL
         AND s.signal_type = 'ocr'
         AND length(trim(COALESCE(json_extract(s.data_json, '$.text'), ''))) > 0
       GROUP BY s.memory_id
       ORDER BY max(s.created_at) DESC
       LIMIT $1`,
      [limit],
    );
    return rows.map(row => row.memory_id);
  } catch {
    return [];
  }
}
