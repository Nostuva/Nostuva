import { memoryOfProtectedCard } from "$lib/utils/protectedMemory";
import { bodyForEditor } from "./sealedBody";
import type { ProtectedMemoryDetail } from "$types";
import type { DetailData } from "./detailData";

export function detailDataOfProtected(
  detail: ProtectedMemoryDetail,
): DetailData {
  const { card, aggregate } = detail;
  const base = memoryOfProtectedCard(card);
  const memory = {
    ...base,
    body: bodyForEditor(card.body, card.attachments),
    date_at: aggregate.memory.date_at,
    date_source: aggregate.memory.date_source,
  };
  const tags = aggregate.tags.map(
    tag => detail.tag_names[tag.tag_key] ?? tag.tag_name ?? tag.tag_key,
  );
  const todo = aggregate.todo;
  return {
    memory,
    tags,
    tagMetas: Object.fromEntries(tags.map(tag => [tag, null])),
    autoTags: [],
    todoMeta: todo ? { memory_id: card.id, ...todo } : null,
    schedules: [],
    counterMeta: card.counter ? { memory_id: card.id, ...card.counter } : null,
    counterEntries: card.counter_entries.map(entry => ({
      memory_id: card.id,
      ...entry,
    })),
  };
}
