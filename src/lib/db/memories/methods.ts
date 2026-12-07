import { getDb } from "../index";
import {
  createMemoryQuery,
  getMemoryQuery,
  getMemoryWithAttachmentsQuery,
  listMemoriesWithAttachmentsQuery,
  listMemoryCardsQuery,
  listMemoryIndexQuery,
  listRecentMemoryCardsQuery,
  updateMemoryQuery,
} from "./sql";
import type { CreateMemoryInput, Memory, UpdateMemoryInput } from "$types";

export async function createMemory(input: CreateMemoryInput) {
  const db = await getDb();

  const result = await db.execute(createMemoryQuery, [
    input.type,
    input.title,
    input.body,
    input.description,
    input.source_url,
    input.source_kind,
    input.payload_json,
  ]);

  return result;
}

export async function updateMemory(id: string, changes: UpdateMemoryInput) {
  const db = await getDb();
  const now = Date.now();

  // Build dynamic query
  const fields: string[] = [];
  const values: (string | number | null)[] = [];
  let paramIndex = 1;

  if (changes.title !== undefined) {
    fields.push(`title = $${paramIndex++}`);
    values.push(changes.title || null);
  }
  if (changes.body !== undefined) {
    fields.push(`body = $${paramIndex++}`);
    values.push(changes.body);
  }
  if (changes.description !== undefined) {
    fields.push(`description = $${paramIndex++}`);
    values.push(changes.description);
  }
  if (changes.source_url !== undefined) {
    fields.push(`source_url = $${paramIndex++}`);
    values.push(changes.source_url);
  }
  if (changes.source_kind !== undefined) {
    fields.push(`source_kind = $${paramIndex++}`);
    values.push(changes.source_kind);
  }
  if (changes.payload_json !== undefined) {
    fields.push(`payload_json = $${paramIndex++}`);
    values.push(changes.payload_json);
  }

  fields.push(`updated_at = $${paramIndex++}`);
  values.push(now);

  if (fields.length === 1) return;

  // Add id as the final parameter
  values.push(id);

  await db.execute(updateMemoryQuery(fields), values);
}

export async function getMemoryWithAttachments(
  id: string,
): Promise<Memory | null> {
  const db = await getDb();
  const result = await db.select<
    (Memory & { attachments_json: string; colors_json: string })[]
  >(getMemoryWithAttachmentsQuery, [id]);

  if (result.length === 0) return null;

  const { attachments_json, colors_json, ...memory } = result[0];
  const attachments = JSON.parse(attachments_json || "[]");
  const colors = JSON.parse(colors_json || "[]");

  return {
    ...memory,
    attachments,
    colors,
  };
}

export async function listMemoriesWithAttachments(): Promise<Memory[]> {
  const db = await getDb();
  const rows = await db.select<(Memory & { attachments_json: string })[]>(
    listMemoriesWithAttachmentsQuery,
  );

  return rows.map(row => {
    const { attachments_json, ...memory } = row;
    const attachments = JSON.parse(attachments_json || "[]");
    return {
      ...memory,
      attachments,
    };
  });
}

export interface MemoryIndexRow {
  id: string;
  type: string;
  date_at: number;
  created_at: number;
  updated_at: number;
  is_pinned: number;
  width: number | null;
  height: number | null;
  attachment_count: number;
}

export async function listMemoryIndex(): Promise<MemoryIndexRow[]> {
  const db = await getDb();
  return db.select<MemoryIndexRow[]>(listMemoryIndexQuery);
}

type CardRow = Memory & {
  attachments_json: string;
  voice_card_json?: string | null;
};

function cardRows(rows: CardRow[]): Memory[] {
  return rows.map(row => {
    const { attachments_json, voice_card_json, ...memory } = row;
    return {
      ...memory,
      attachments: JSON.parse(attachments_json || "[]"),
      voice_card: voice_card_json ? JSON.parse(voice_card_json) : null,
    };
  });
}

export async function listRecentMemoryCards(count: number): Promise<Memory[]> {
  const db = await getDb();
  return cardRows(
    await db.select<CardRow[]>(listRecentMemoryCardsQuery, [count]),
  );
}

/** Card rows: note bodies cut to what a card shows, link page text left out. */
export async function listMemoryCards(
  ids: readonly string[],
): Promise<Memory[]> {
  if (ids.length === 0) return [];
  const db = await getDb();
  return cardRows(
    await db.select<CardRow[]>(listMemoryCardsQuery, [JSON.stringify(ids)]),
  );
}
