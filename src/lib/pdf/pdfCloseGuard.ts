import type { CloseGuard } from "./closeDispatcher";

export interface CloseContext {
  readOnly: boolean;
  leaveOnNext: boolean;
  holding: boolean;
  closing: boolean;
  changes: number;
  saved: number;
  running: unknown;
  failure: string | null;
}

interface CloseHost<Context extends CloseContext> {
  context(): Context | null;
  showingOriginal(): boolean;
  editorOpen(context: Context): boolean;
  save(context: Context): Promise<boolean>;
}

export function createPdfCloseGuard<Context extends CloseContext>(
  host: CloseHost<Context>,
): CloseGuard {
  return {
    needsWork() {
      const context = host.context();
      return (
        !!context &&
        !context.readOnly &&
        !host.showingOriginal() &&
        !context.leaveOnNext &&
        (context.changes !== context.saved ||
          host.editorOpen(context) ||
          !!context.running)
      );
    },
    async settle() {
      const context = host.context();
      if (!context) return true;
      context.holding = true;
      context.closing = true;
      const saved = await host.save(context);
      context.holding = false;
      context.closing = false;
      if (saved) return true;
      context.leaveOnNext = true;
      return false;
    },
  };
}
