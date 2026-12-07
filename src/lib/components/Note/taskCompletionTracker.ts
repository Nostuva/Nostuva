import type { Editor } from "@tiptap/core";
import type { TaskItemState } from "./tiptapExtensions";

const COUNT_DELAY_MS = 30_000;
const UNDO_WINDOW_MS = 30 * 60_000;

export interface TaskCompletionTracker {
  onStateChange(
    taskId: string,
    previous: TaskItemState,
    next: TaskItemState,
  ): void;
  /** Apply pending increments immediately (editor teardown). */
  flush(): void;
  destroy(): void;
}

/**
 * Counts task completions: a completion only counts after the task has stayed
 * `completed` for 30s (so cycling pending → completed → canceled doesn't
 * count), and un-checking within 30min of a counted completion undoes it.
 * The 30min undo window is in-memory only; it doesn't survive closing the note.
 */
export function createTaskCompletionTracker(
  getEditor: () => Editor | null,
): TaskCompletionTracker {
  const pendingTimers = new Map<string, ReturnType<typeof setTimeout>>();
  const countedAt = new Map<string, number>();

  function applyDelta(taskId: string, delta: number): boolean {
    const editor = getEditor();
    if (!editor || editor.isDestroyed) return false;

    let applied = false;
    editor.state.doc.descendants((node, pos) => {
      if (applied || node.type.name !== "taskItem") return;
      if (node.attrs.id !== taskId) return;
      // Only count tasks that are still completed at the time the delay fires.
      if (delta > 0 && node.attrs.state !== "completed") {
        applied = true;
        return;
      }
      const next = Math.max(0, (node.attrs.completedCount ?? 0) + delta);
      editor.view.dispatch(
        editor.state.tr.setNodeMarkup(pos, undefined, {
          ...node.attrs,
          completedCount: next,
        }),
      );
      if (delta > 0) countedAt.set(taskId, Date.now());
      applied = true;
    });
    return applied;
  }

  function clearPending(taskId: string): boolean {
    const timer = pendingTimers.get(taskId);
    if (timer === undefined) return false;
    clearTimeout(timer);
    pendingTimers.delete(taskId);
    return true;
  }

  function onStateChange(
    taskId: string,
    previous: TaskItemState,
    next: TaskItemState,
  ) {
    if (next === "completed") {
      clearPending(taskId);
      pendingTimers.set(
        taskId,
        setTimeout(() => {
          pendingTimers.delete(taskId);
          applyDelta(taskId, 1);
        }, COUNT_DELAY_MS),
      );
      return;
    }

    if (previous === "completed") {
      if (clearPending(taskId)) return;
      const counted = countedAt.get(taskId);
      if (counted !== undefined && Date.now() - counted < UNDO_WINDOW_MS) {
        countedAt.delete(taskId);
        applyDelta(taskId, -1);
      }
    }
  }

  function flush() {
    for (const [taskId, timer] of pendingTimers) {
      clearTimeout(timer);
      applyDelta(taskId, 1);
    }
    pendingTimers.clear();
  }

  function destroy() {
    for (const timer of pendingTimers.values()) clearTimeout(timer);
    pendingTimers.clear();
    countedAt.clear();
  }

  return { onStateChange, flush, destroy };
}
