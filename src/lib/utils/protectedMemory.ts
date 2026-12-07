import type { JSONContent } from "@tiptap/core";
import type {
  CounterEntry,
  CounterMeta,
  Memory,
  ProtectedMemoryCard,
  ProtectedTaskItem,
} from "$lib/types";
import type { VoiceMeta } from "$lib/types/voice";

function taskListBody(items: ProtectedTaskItem[]): string {
  const taskList: JSONContent = {
    type: "taskList",
    content: items.map(item => ({
      type: "taskItem",
      attrs: { state: item.state, comment: item.comment },
      content: [
        {
          type: "paragraph",
          content: item.text ? [{ type: "text", text: item.text }] : [],
        },
      ],
    })),
  };
  return JSON.stringify({ type: "doc", content: [taskList] });
}

function counterOf(card: ProtectedMemoryCard): Memory["counter"] {
  if (!card.counter) return undefined;
  const meta: CounterMeta = { memory_id: card.id, ...card.counter };
  const entries: CounterEntry[] = card.counter_entries.map(entry => ({
    memory_id: card.id,
    ...entry,
  }));
  return { meta, entries };
}

function voiceOf(card: ProtectedMemoryCard): VoiceMeta | undefined {
  if (!card.voice) return undefined;
  return {
    memory_id: card.id,
    attachment_id: card.attachments[0]?.id ?? null,
    ...card.voice,
  };
}

export function memoryOfProtectedCard(card: ProtectedMemoryCard): Memory {
  const isTodo = card.type === "todo";
  return {
    id: card.id,
    type: isTodo ? "note" : card.type,
    title: card.title ?? undefined,
    body: isTodo ? taskListBody(card.task_items) : (card.body ?? undefined),
    description: card.description ?? undefined,
    source_url: card.source_url ?? undefined,
    source_kind: card.source_kind ?? undefined,
    payload_json: card.payload_json ?? undefined,
    created_at: card.created_at,
    updated_at: card.updated_at,
    is_pinned: card.is_pinned,
    attachments: card.attachments,
    colors: card.colors,
    counter: counterOf(card),
    voice: voiceOf(card),
  };
}
