import { DEFAULT_PARAGRAPHS } from "./prose";
import {
  extractVisibleNote,
  visibleNoteLength,
  type VisibleNote,
} from "./extract";

export const OPEN_PAGE_BATCH_SIZE = 50;
export const OPEN_PAGE_SOURCE_LIMIT = 3;
export const OPEN_PAGE_CHARACTER_LIMIT = 12000;

export interface SourceIdentity {
  id: string;
  updatedAt: number;
  fingerprint: string;
}

export interface SourceNote extends VisibleNote, SourceIdentity {}

export interface OpenPageSelection {
  paragraphs: string[];
  sources: SourceNote[];
  queries: number;
  readMs: number;
}

interface SourceRow {
  id: string;
  note: string | null;
  updated_at: number;
}

export interface OpenPageDatabase {
  select<T>(query: string, params?: unknown[]): Promise<T>;
}

const PRIVACY_FILTER = `
  AND NOT EXISTS (
    SELECT 1
    FROM effective_space_memories sm
    JOIN spaces s ON s.id = sm.space_id
    WHERE sm.memory_id = m.id AND s.hide_from_dashboard = 1
  )
  AND NOT EXISTS (
    SELECT 1
    FROM memory_tags mt
    JOIN space_locked_tags slt ON slt.tag_key = mt.tag_key
    WHERE mt.memory_id = m.id
  )`;

const BATCH_QUERY = `
SELECT m.id, m.body AS note, m.updated_at
FROM memories m
WHERE m.type = 'note'
  AND m.deleted_at IS NULL
  AND m.id > $1
${PRIVACY_FILTER}
ORDER BY m.id ASC
LIMIT $2`;

const BY_ID_QUERY = `
SELECT m.id, m.body AS note, m.updated_at
FROM memories m
WHERE m.type = 'note'
  AND m.deleted_at IS NULL
  AND m.id = $1
${PRIVACY_FILTER}
LIMIT 1`;

function fingerprintOf(paragraphs: readonly string[]): string {
  let hash = 2166136261;
  for (const character of paragraphs.join("\n\n")) {
    hash = Math.imul(hash ^ character.charCodeAt(0), 16777619) >>> 0;
  }
  return hash.toString(16).padStart(8, "0");
}

export function sourceIdentity(source: SourceNote): SourceIdentity {
  return {
    id: source.id,
    updatedAt: source.updatedAt,
    fingerprint: source.fingerprint,
  };
}

function sameSource(current: SourceNote, previous: SourceIdentity): boolean {
  return (
    current.id === previous.id &&
    current.updatedAt === previous.updatedAt &&
    current.fingerprint === previous.fingerprint
  );
}

function sourceFrom(row: SourceRow): SourceNote | null {
  const visible = extractVisibleNote(row.note);
  return visible
    ? {
        id: row.id,
        updatedAt: row.updated_at,
        fingerprint: fingerprintOf(visible.paragraphs),
        ...visible,
      }
    : null;
}

function takeCharacters(text: string, limit: number): string {
  return Array.from(text).slice(0, limit).join("");
}

export function composeOpenPage(sources: readonly SourceNote[]): string[] {
  const paragraphs: string[] = [];
  let remaining = OPEN_PAGE_CHARACTER_LIMIT;
  for (const paragraph of [
    ...sources.flatMap(source => source.paragraphs),
    ...DEFAULT_PARAGRAPHS,
  ]) {
    if (remaining <= 0) break;
    const separator = paragraphs.length > 0 ? 2 : 0;
    if (separator >= remaining) break;
    remaining -= separator;
    const visible = takeCharacters(paragraph, remaining);
    if (!visible) break;
    paragraphs.push(visible);
    remaining -= Array.from(visible).length;
  }
  return paragraphs;
}

function compareSources(left: SourceNote, right: SourceNote): number {
  return right.length - left.length || left.id.localeCompare(right.id);
}

export function defaultOpenPage(): OpenPageSelection {
  return {
    paragraphs: composeOpenPage([]),
    sources: [],
    queries: 0,
    readMs: 0,
  };
}

async function unchangedSources(
  db: OpenPageDatabase,
  previous: readonly SourceIdentity[],
): Promise<{ sources: SourceNote[]; queries: number; unchanged: boolean }> {
  const sources: SourceNote[] = [];
  let queries = 0;
  for (const previousSource of previous) {
    queries += 1;
    const rows = await db.select<SourceRow[]>(BY_ID_QUERY, [previousSource.id]);
    const current = rows.length === 1 ? sourceFrom(rows[0]) : null;
    if (!current || !sameSource(current, previousSource)) {
      return { sources: [], queries, unchanged: false };
    }
    sources.push(current);
  }
  return { sources, queries, unchanged: true };
}

export async function selectOpenPage(
  db: OpenPageDatabase,
  previous: readonly SourceIdentity[] = [],
): Promise<OpenPageSelection> {
  const started = performance.now();
  let queries = 0;
  let sources: SourceNote[] = [];
  if (previous.length > 0) {
    const retained = await unchangedSources(db, previous);
    queries = retained.queries;
    if (retained.unchanged) {
      return {
        paragraphs: composeOpenPage(retained.sources),
        sources: retained.sources,
        queries,
        readMs: performance.now() - started,
      };
    }
  }

  const longest: SourceNote[] = [];
  let cursor = "";
  while (true) {
    queries += 1;
    const rows = await db.select<SourceRow[]>(BATCH_QUERY, [
      cursor,
      OPEN_PAGE_BATCH_SIZE + 1,
    ]);
    const page = rows.slice(0, OPEN_PAGE_BATCH_SIZE);
    for (const row of page) {
      const source = sourceFrom(row);
      if (!source) continue;
      longest.push(source);
      longest.sort(compareSources);
      if (longest.length > OPEN_PAGE_SOURCE_LIMIT) longest.pop();
    }
    if (rows.length <= OPEN_PAGE_BATCH_SIZE) break;
    cursor = page[page.length - 1].id;
  }
  sources = longest;
  return {
    paragraphs: composeOpenPage(sources),
    sources,
    queries,
    readMs: performance.now() - started,
  };
}

export function selectedCharacterCount(sources: readonly SourceNote[]): number {
  return visibleNoteLength(sources.flatMap(source => source.paragraphs));
}
