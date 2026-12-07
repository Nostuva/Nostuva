import { invalidate } from "$app/navigation";
import { getDb } from "$lib/db";
import { createNoteFromDraft } from "$lib/commands";
import { attachTags } from "$lib/db/tags";
import { collectTagNamesFromJson } from "$lib/components/Note/menus/tagNames";
import { warn } from "@tauri-apps/plugin-log";
import type { JSONContent } from "@tiptap/core";

interface TemporalDraftOptions {
  debounceMs?: number;
}

export class TemporalDraftController {
  isDirty = $state(false);
  isSaving = $state(false);

  private debounceMs: number;
  private saveTimer: ReturnType<typeof setTimeout> | undefined;
  private pendingBody: string | null | undefined;
  private revision = 0;
  private lastPersistedBody: string | null = null;
  private pendingSavePromise: Promise<void> | null = null;

  constructor(options: TemporalDraftOptions = {}) {
    this.debounceMs = options.debounceMs ?? 1500;
  }

  async load(): Promise<JSONContent | null> {
    const db = await getDb();

    const rows = await db.select<{ body: string | null }[]>(
      "SELECT body FROM temporal_drafts WHERE id = 'singleton'",
    );

    if (rows.length > 0 && rows[0].body) {
      this.lastPersistedBody = rows[0].body;
      try {
        return JSON.parse(rows[0].body) as JSONContent;
      } catch {
        return null;
      }
    }

    return null;
  }

  scheduleSave(content: JSONContent | null) {
    const body = content ? JSON.stringify(content) : null;

    this.revision += 1;
    if (body === this.lastPersistedBody && !this.pendingSavePromise) {
      this.pendingBody = undefined;
      this.isDirty = false;
      this.clearTimer();
      return;
    }

    this.pendingBody = body;
    this.isDirty = true;

    this.clearTimer();
    this.saveTimer = setTimeout(() => {
      this.saveTimer = undefined;
      void this.flush();
    }, this.debounceMs);
  }

  async flushNow(): Promise<void> {
    this.clearTimer();
    await this.flush();
  }

  async commit(content?: JSONContent): Promise<void> {
    this.clearTimer();
    const body = content
      ? JSON.stringify(content)
      : this.pendingBody === undefined
        ? this.lastPersistedBody
        : this.pendingBody;
    if (!body) return;
    const revision = this.revision;

    if (this.pendingSavePromise) {
      await this.pendingSavePromise;
    }

    let memoryId: string;
    try {
      memoryId = await createNoteFromDraft(body);
    } catch (error) {
      if (revision !== this.revision) {
        const nextBody =
          this.pendingBody === undefined
            ? this.lastPersistedBody
            : this.pendingBody;
        const restored = JSON.parse(body) as JSONContent;
        if (nextBody) {
          const next = JSON.parse(nextBody) as JSONContent;
          restored.content = [
            ...(restored.content ?? []),
            ...(next.content ?? []),
          ];
        }
        this.scheduleSave(restored);
        await this.flushNow();
      }
      throw error;
    }
    await this.applyTagBehaviors(memoryId, body);
    if (revision === this.revision) await this.clearDraft();
    else await this.flushNow();
    try {
      await invalidate("memories:list");
    } catch {
      void warn("Note saved, but the memory list could not refresh");
    }
  }

  private async applyTagBehaviors(memoryId: string, body: string) {
    try {
      const names = collectTagNamesFromJson(JSON.parse(body));
      if (names.length > 0) await attachTags(memoryId, names, "chip");
    } catch {
      void warn(`Couldn't apply tag behaviors for ${memoryId}`);
    }
  }

  async clear(): Promise<void> {
    await this.clearDraft();
  }

  destroy() {
    this.clearTimer();
    if (this.isDirty) {
      void this.flush();
    }
  }

  // --- internals ---

  private clearTimer() {
    if (this.saveTimer !== undefined) {
      clearTimeout(this.saveTimer);
      this.saveTimer = undefined;
    }
  }

  private async flush(): Promise<void> {
    if (this.pendingSavePromise) {
      await this.pendingSavePromise;
      await this.flush();
      return;
    }

    const body = this.pendingBody;
    if (body === undefined) return;

    this.pendingBody = undefined;
    this.pendingSavePromise = this.persistBody(body, this.revision);
    await this.pendingSavePromise;
  }

  private async persistBody(
    body: string | null,
    revision: number,
  ): Promise<void> {
    this.isSaving = true;
    try {
      const db = await getDb();
      const now = Date.now();

      if (body === null) {
        await db.execute("DELETE FROM temporal_drafts WHERE id = 'singleton'");
      } else {
        await db.execute(
          "INSERT OR REPLACE INTO temporal_drafts (id, body, updated_at) VALUES ('singleton', $1, $2)",
          [body, now],
        );
      }

      this.lastPersistedBody = body;
      this.isDirty = this.pendingBody !== undefined;
    } catch (error) {
      const message =
        error instanceof Error ? error.message : "Unknown draft save error";
      void warn(`Temporal draft save failed: ${message}`);
      if (revision === this.revision) {
        this.pendingBody = body;
        this.isDirty = true;
      }
    } finally {
      this.pendingSavePromise = null;
      this.isSaving = false;
    }
  }

  private async clearDraft(): Promise<void> {
    this.revision += 1;
    this.pendingBody = null;
    this.isDirty = true;
    await this.flushNow();
  }
}
