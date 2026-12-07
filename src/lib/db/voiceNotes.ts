import { getDb } from "./index";
import type { TranscriptStatus, VoiceMeta } from "$lib/types/voice";

export async function getVoiceMeta(
  memoryId: string,
): Promise<VoiceMeta | null> {
  const db = await getDb();
  const rows = await db.select<VoiceMeta[]>(
    `SELECT * FROM voice_meta WHERE memory_id = $1`,
    [memoryId],
  );
  return rows[0] ?? null;
}

export async function updateVoiceMeta(
  memoryId: string,
  data: Partial<Omit<VoiceMeta, "memory_id" | "created_at" | "updated_at">>,
): Promise<void> {
  const db = await getDb();
  const fields: string[] = [];
  const values: (string | number | null)[] = [];
  let idx = 1;

  if (data.attachment_id !== undefined) {
    fields.push(`attachment_id = $${idx++}`);
    values.push(data.attachment_id);
  }
  if (data.duration_ms !== undefined) {
    fields.push(`duration_ms = $${idx++}`);
    values.push(data.duration_ms);
  }
  if (data.sample_rate !== undefined) {
    fields.push(`sample_rate = $${idx++}`);
    values.push(data.sample_rate);
  }
  if (data.channels !== undefined) {
    fields.push(`channels = $${idx++}`);
    values.push(data.channels);
  }
  if (data.codec !== undefined) {
    fields.push(`codec = $${idx++}`);
    values.push(data.codec);
  }
  if (data.source !== undefined) {
    fields.push(`source = $${idx++}`);
    values.push(data.source);
  }
  if (data.transcript !== undefined) {
    fields.push(`transcript = $${idx++}`);
    values.push(data.transcript);
  }
  if (data.transcript_status !== undefined) {
    fields.push(`transcript_status = $${idx++}`);
    values.push(data.transcript_status);
  }

  if (fields.length === 0) return;

  fields.push(`updated_at = $${idx++}`);
  values.push(Date.now());
  values.push(memoryId);

  await db.execute(
    `UPDATE voice_meta SET ${fields.join(", ")} WHERE memory_id = $${idx}`,
    values,
  );
}

export async function setVoiceTranscript(
  memoryId: string,
  transcript: string | null,
  status: TranscriptStatus = "ready",
): Promise<void> {
  await updateVoiceMeta(memoryId, {
    transcript,
    transcript_status: status,
  });
}
