import { warn } from "@tauri-apps/plugin-log";
import type { MemoryWriter } from "$lib/memoryStore/types";
import type { UpdateMemoryInput } from "$types";

interface MemoryPersistenceOptions {
  debounceMs?: number;
  maxDirtyMs?: number;
  writer: MemoryWriter;
}

type Snapshot = Record<string, string | undefined>;

export class MemoryPersistenceController {
  isDirty = $state(false);
  isSaving = $state(false);
  lastError = $state<string | null>(null);

  private memoryId: string;
  private debounceMs: number;
  private maxDirtyMs: number;
  private writer: MemoryWriter;
  private saveTimer: ReturnType<typeof setTimeout> | undefined;
  private maxDirtyTimer: ReturnType<typeof setTimeout> | undefined;
  private flushSources = new Set<() => void>();
  private pendingChanges: UpdateMemoryInput = {};
  private pendingSavePromise: Promise<void> | null = null;
  private lastSavedSnapshot: Snapshot;

  constructor(
    memoryId: string,
    initialValues: UpdateMemoryInput,
    options: MemoryPersistenceOptions,
  ) {
    this.memoryId = memoryId;
    this.debounceMs = options.debounceMs ?? 1000;
    this.maxDirtyMs = options.maxDirtyMs ?? 5000;
    this.writer = options.writer;
    this.lastSavedSnapshot = snapshotFromInput(initialValues);
  }

  schedulePatch(changes: UpdateMemoryInput) {
    const dominated = this.enqueueChanges(changes);
    if (dominated) return;

    this.clearSaveTimer();
    this.saveTimer = setTimeout(() => {
      this.saveTimer = undefined;
      void this.flush();
    }, this.debounceMs);

    this.ensureMaxDirtyTimer();
  }

  addFlushSource(source: () => void) {
    this.flushSources.add(source);
    return () => {
      this.flushSources.delete(source);
    };
  }

  async flushNow(): Promise<void> {
    for (const source of this.flushSources) source();
    this.clearSaveTimer();
    this.clearMaxDirtyTimer();
    await this.flush();
  }

  destroy() {
    this.clearSaveTimer();
    this.clearMaxDirtyTimer();
    if (this.hasPendingChanges()) {
      void this.flush();
    }
  }

  currentValues(): UpdateMemoryInput {
    return { ...this.lastSavedSnapshot, ...this.pendingChanges };
  }

  discardPendingChanges() {
    this.clearSaveTimer();
    this.clearMaxDirtyTimer();
    this.pendingChanges = {};
    this.isDirty = false;
    this.lastError = null;
  }

  // --- internals ---

  private enqueueChanges(changes: UpdateMemoryInput): boolean {
    const normalized = normalizeChanges(changes);
    if (Object.keys(normalized).length === 0) return true;

    const novel: UpdateMemoryInput = {};
    for (const [key, value] of Object.entries(normalized)) {
      const k = key as keyof UpdateMemoryInput;
      const pending = this.pendingChanges[k];
      if (pending !== undefined) {
        novel[k] = value;
        continue;
      }
      if (this.lastSavedSnapshot[k] !== value) {
        novel[k] = value;
      }
    }

    if (Object.keys(novel).length === 0) return true;

    this.pendingChanges = { ...this.pendingChanges, ...novel };
    this.isDirty = true;
    return false;
  }

  private hasPendingChanges(): boolean {
    return Object.keys(this.pendingChanges).length > 0;
  }

  private clearSaveTimer() {
    if (this.saveTimer !== undefined) {
      clearTimeout(this.saveTimer);
      this.saveTimer = undefined;
    }
  }

  private clearMaxDirtyTimer() {
    if (this.maxDirtyTimer !== undefined) {
      clearTimeout(this.maxDirtyTimer);
      this.maxDirtyTimer = undefined;
    }
  }

  private ensureMaxDirtyTimer() {
    if (this.maxDirtyTimer !== undefined) return;
    this.maxDirtyTimer = setTimeout(() => {
      this.maxDirtyTimer = undefined;
      if (this.hasPendingChanges()) {
        this.clearSaveTimer();
        void this.flush();
      }
    }, this.maxDirtyMs);
  }

  private async flush(): Promise<void> {
    if (this.pendingSavePromise) {
      await this.pendingSavePromise;
      if (this.hasPendingChanges() && this.lastError === null) {
        await this.flush();
      }
      return;
    }

    if (!this.hasPendingChanges()) {
      this.isDirty = false;
      return;
    }

    const changes = this.pendingChanges;
    this.pendingChanges = {};

    this.pendingSavePromise = this.saveChanges(changes);
    await this.pendingSavePromise;

    if (this.hasPendingChanges() && this.lastError === null) {
      await this.flush();
    }
  }

  private async saveChanges(changes: UpdateMemoryInput): Promise<void> {
    this.isSaving = true;
    this.lastError = null;

    try {
      const previousBody = this.lastSavedSnapshot.body;
      await this.writer.write(this.memoryId, changes, previousBody);
      for (const [key, value] of Object.entries(changes)) {
        this.lastSavedSnapshot[key] = value;
      }
    } catch (error) {
      const message =
        error instanceof Error ? error.message : "Unknown save error";
      this.lastError = message;
      void warn(`Memory save failed [${this.memoryId}]: ${message}`);

      this.pendingChanges = { ...changes, ...this.pendingChanges };
    } finally {
      this.pendingSavePromise = null;
      this.isSaving = false;
      this.isDirty = this.hasPendingChanges();
    }
  }
}

function normalizeChanges(changes: UpdateMemoryInput): UpdateMemoryInput {
  const normalized: UpdateMemoryInput = {};
  if (changes.title !== undefined) normalized.title = changes.title;
  if (changes.body !== undefined) normalized.body = changes.body;
  if (changes.description !== undefined)
    normalized.description = changes.description;
  if (changes.source_url !== undefined)
    normalized.source_url = changes.source_url;
  if (changes.source_kind !== undefined)
    normalized.source_kind = changes.source_kind;
  if (changes.payload_json !== undefined)
    normalized.payload_json = changes.payload_json;
  return normalized;
}

function snapshotFromInput(input: UpdateMemoryInput): Snapshot {
  const snap: Snapshot = {};
  if (input.title !== undefined) snap.title = input.title ?? "";
  if (input.body !== undefined) snap.body = input.body;
  if (input.description !== undefined) snap.description = input.description;
  if (input.source_url !== undefined) snap.source_url = input.source_url;
  if (input.source_kind !== undefined) snap.source_kind = input.source_kind;
  if (input.payload_json !== undefined) snap.payload_json = input.payload_json;
  return snap;
}
