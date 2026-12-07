export const PLAIN_WRITES = new Set([
  "plugin:sql|execute",
  "add_memory_tag",
  "remove_memory_tag",
  "set_memory_pinned",
  "set_memory_date",
  "sync_memory_tasks",
  "trash_memories",
  "restore_memories",
  "create_note_from_draft",
  "ingest_file",
  "ingest_path",
  "ingest_document",
  "link_memory_attachment",
  "replace_attachment_bytes",
  "attachments_open",
  "save_attachment_thumbnail",
  "save_pdf_annotation_layer",
  "enrich_memory_manual",
  "create_link_memory",
  "update_link_memory",
  "request_link_capture",
  "upsert_memory_schedule",
  "delete_memory_schedule",
  "set_schedule_enabled",
  "trigger_todo_reset",
  "set_counter_kind",
  "set_counter_continue_as_since",
  "convert_due_counters_now",
  "add_space_memories_by_hand",
  "remove_space_memories_by_hand",
  "start_voice_recording",
  "stop_voice_recording",
]);

export const REFUSED_MESSAGE =
  "That change can't be saved outside the protected space";

interface GuardState {
  openPages: number;
}

// The SQL plugin is pre-bundled with its own copy of this module, so the count lives on globalThis.
function state(): GuardState {
  const shared = globalThis as { __nostuvaPlainWriteGuard?: GuardState };
  shared.__nostuvaPlainWriteGuard ??= { openPages: 0 };
  return shared.__nostuvaPlainWriteGuard;
}

export function refusedPlainWrite(command: string): Promise<never> | null {
  if (state().openPages === 0 || !PLAIN_WRITES.has(command)) return null;
  console.warn(`Refused ${command} while a protected memory is open`);
  return Promise.reject(new Error(REFUSED_MESSAGE));
}

export function refusePlainWrites(): () => void {
  const guard = state();
  guard.openPages += 1;
  let released = false;
  return function release() {
    if (released) return;
    released = true;
    guard.openPages -= 1;
  };
}

export function plainWritesRefused(): boolean {
  return state().openPages > 0;
}
