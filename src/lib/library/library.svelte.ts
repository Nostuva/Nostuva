import {
  listMemoryCards,
  listMemoryIndex,
  listRecentMemoryCards,
  type MemoryIndexRow,
} from "$lib/db";
import { warn } from "@tauri-apps/plugin-log";
import type { Memory } from "$types";

const CARD_BATCH = 80;
const FIRST_SCREEN_CARDS = 60;
const CARD_CACHE_LIMIT = 2000;
const FIRST_RETRY_MS = 1000;
const LONGEST_RETRY_MS = 30_000;

function sameIndex(a: MemoryIndexRow[], b: MemoryIndexRow[]): boolean {
  if (a.length !== b.length) return false;
  for (let index = 0; index < a.length; index += 1) {
    const left = a[index];
    const right = b[index];
    if (
      left.id !== right.id ||
      left.updated_at !== right.updated_at ||
      left.is_pinned !== right.is_pinned ||
      left.date_at !== right.date_at ||
      left.type !== right.type ||
      left.attachment_count !== right.attachment_count ||
      left.width !== right.width ||
      left.height !== right.height
    ) {
      return false;
    }
  }
  return true;
}

function sameCard(a: Memory, b: Memory): boolean {
  return (
    a.updated_at === b.updated_at && JSON.stringify(a) === JSON.stringify(b)
  );
}

/**
 * The plain library as the dashboard sees it: a lean index of every live
 * memory, and card rows only for the memories someone is looking at.
 *
 * Nothing here reloads the whole library's content. A change reloads the
 * index (a few fields per memory) and the cards currently on screen.
 */
class Library {
  index = $state.raw<MemoryIndexRow[]>([]);
  loaded = $state(false);
  error = $state<string | null>(null);

  #cards = $state.raw(new Map<string, Memory>());
  #live = new Set<string>();
  #revision = 0;
  #retryMs = FIRST_RETRY_MS;
  #stale = new Set<string>();
  #viewing = new Map<string, readonly string[]>();
  #queued = new Set<string>();
  #flushing = false;
  #writes = new Map<string, number>();
  #indexRun: Promise<void> | null = null;
  #indexAgain = false;
  #firstScreen: Promise<void> | null = null;

  #rows = $derived(new Map(this.index.map(row => [row.id, row])));

  card(id: string): Memory | undefined {
    return this.#cards.get(id);
  }

  /** The index row of a live memory (a search result's layout). */
  row(id: string): MemoryIndexRow | undefined {
    return this.#rows.get(id);
  }

  ids(): string[] {
    return this.index.map(row => row.id);
  }

  /** Loads the index once; later calls return at once. */
  ensure(): Promise<void> {
    if (this.loaded) return Promise.resolve();
    this.#firstScreen ??= this.#prefetchFirstScreen();
    return this.revalidate();
  }

  /**
   * Re-reads the index and re-fetches the cards on screen. Calls while a
   * reload runs share one follow-up reload, so bursts of events cost two
   * index reads at most.
   */
  revalidate(): Promise<void> {
    this.#markViewedStale();
    if (this.#indexRun) {
      this.#indexAgain = true;
      return this.#indexRun;
    }
    this.#indexRun = this.#readIndex().finally(() => {
      this.#indexRun = null;
      if (this.#indexAgain) {
        this.#indexAgain = false;
        void this.revalidate();
      }
    });
    return this.#indexRun;
  }

  /** Declares which ids a view shows now; missing or stale ones are fetched. */
  want(viewer: string, ids: readonly string[]) {
    this.#viewing.set(viewer, ids);
    for (const id of ids) {
      if (!this.#cards.has(id) || this.#stale.has(id)) this.#queued.add(id);
    }
    this.#flushSoon();
  }

  /** Ids of the newest `perKind` memories of each kind, plus `extra`. */
  newestPerKind(perKind: number, extra: readonly string[] = []): string[] {
    const counts = new Map<string, number>();
    const ids = new Set(extra);
    for (const row of this.index) {
      const seen = counts.get(row.type) ?? 0;
      if (seen >= perKind) continue;
      counts.set(row.type, seen + 1);
      ids.add(row.id);
    }
    return [...ids];
  }

  /** Cards of the newest memories; missing ones are fetched in the background. */
  recent(count: number): Memory[] {
    const cards: Memory[] = [];
    for (const row of this.index.slice(0, count)) {
      const card = this.#cards.get(row.id);
      if (card) cards.push(card);
      if (!card || this.#stale.has(row.id)) this.#queued.add(row.id);
    }
    if (this.#queued.size > 0) queueMicrotask(() => this.#flushSoon());
    return cards;
  }

  release(viewer: string) {
    this.#viewing.delete(viewer);
  }

  /** A fresh full row from an edit: it wins over any fetch already running. */
  publish(memory: Memory) {
    this.#writes.set(memory.id, (this.#writes.get(memory.id) ?? 0) + 1);
    this.#stale.delete(memory.id);
    this.#setCards([memory]);
    const at = this.index.findIndex(row => row.id === memory.id);
    if (at < 0) {
      if (this.loaded) void this.revalidate();
      return;
    }
    const row = this.index[at];
    const attachment = memory.attachments?.[0];
    const patched: MemoryIndexRow = {
      ...row,
      type: memory.type,
      updated_at: memory.updated_at,
      is_pinned: memory.is_pinned ?? 0,
      attachment_count: memory.attachments?.length ?? row.attachment_count,
      width: memory.attachments ? (attachment?.width ?? null) : row.width,
      height: memory.attachments ? (attachment?.height ?? null) : row.height,
    };
    if ((memory.date_at ?? row.date_at) !== row.date_at || memory.deleted_at) {
      void this.revalidate();
      return;
    }
    if (sameIndex([row], [patched])) return;
    const next = [...this.index];
    next[at] = patched;
    this.index = next;
  }

  async #readIndex() {
    try {
      const rows = await listMemoryIndex();
      this.error = null;
      if (!sameIndex(this.index, rows)) {
        const cards = this.#cards;
        for (const row of rows) {
          const card = cards.get(row.id);
          if (card && card.updated_at !== row.updated_at)
            this.#stale.add(row.id);
        }
        this.index = rows;
        this.#live = new Set(rows.map(row => row.id));
        this.#dropMissing();
      }
      this.loaded = true;
      this.#refetchViewed();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      this.error = message;
      void warn(`Library index could not load: ${message}`);
    }
  }

  async #prefetchFirstScreen() {
    try {
      const rows = await listRecentMemoryCards(FIRST_SCREEN_CARDS);
      this.#setCards(
        rows.filter(row => !this.#cards.has(row.id) && this.#isLive(row.id)),
      );
    } catch (error) {
      void warn(`First cards could not load: ${String(error)}`);
    }
  }

  /** Before the index loads, any row counts; afterwards only indexed ones. */
  #isLive(id: string): boolean {
    return !this.loaded || this.#live.has(id);
  }

  #markViewedStale() {
    this.#revision += 1;
    for (const ids of this.#viewing.values()) {
      for (const id of ids) this.#stale.add(id);
    }
    for (const id of this.#cards.keys()) this.#stale.add(id);
  }

  #refetchViewed() {
    for (const ids of this.#viewing.values()) {
      for (const id of ids) {
        if (!this.#cards.has(id) || this.#stale.has(id)) this.#queued.add(id);
      }
    }
    this.#flushSoon();
  }

  #flushSoon() {
    if (this.#flushing || this.#queued.size === 0) return;
    this.#flushing = true;
    queueMicrotask(() => void this.#flush());
  }

  async #flush() {
    try {
      while (this.#queued.size > 0) {
        const batch = [...this.#queued].slice(0, CARD_BATCH);
        for (const id of batch) this.#queued.delete(id);
        const writes = new Map(
          batch.map(id => [id, this.#writes.get(id) ?? 0]),
        );
        const revision = this.#revision;
        let rows: Memory[];
        try {
          rows = await listMemoryCards(batch);
        } catch (error) {
          void warn(`Cards could not load: ${String(error)}`);
          this.#retryLater(batch);
          return;
        }
        const fresh = rows.filter(
          row =>
            (this.#writes.get(row.id) ?? 0) === writes.get(row.id) &&
            this.#isLive(row.id),
        );
        // A revalidation that began during the fetch may have seen newer data.
        this.#retryMs = FIRST_RETRY_MS;
        if (revision === this.#revision) {
          for (const id of batch) this.#stale.delete(id);
        }
        this.#setCards(fresh);
      }
    } finally {
      this.#flushing = false;
      if (this.#queued.size > 0) this.#flushSoon();
    }
  }

  /** Retries ids still on screen, waiting twice as long after each failure. */
  #retryLater(ids: readonly string[]) {
    const wait = this.#retryMs;
    this.#retryMs = Math.min(wait * 2, LONGEST_RETRY_MS);
    setTimeout(() => {
      const viewed = new Set([...this.#viewing.values()].flat());
      for (const id of ids) {
        if (viewed.has(id) && this.#isLive(id)) this.#queued.add(id);
      }
      this.#flushSoon();
    }, wait);
  }

  #setCards(rows: Memory[]) {
    if (rows.length === 0) return;
    let next: Map<string, Memory> | null = null;
    for (const row of rows) {
      const known = (next ?? this.#cards).get(row.id);
      if (known && sameCard(known, row)) continue;
      next ??= new Map(this.#cards);
      next.set(row.id, row);
    }
    if (!next) return;
    if (next.size > CARD_CACHE_LIMIT) this.#trim(next);
    this.#cards = next;
  }

  #trim(cards: Map<string, Memory>) {
    const keep = new Set<string>();
    for (const ids of this.#viewing.values())
      for (const id of ids) keep.add(id);
    for (const id of cards.keys()) {
      if (cards.size <= CARD_CACHE_LIMIT * 0.75) break;
      if (!keep.has(id)) cards.delete(id);
    }
  }

  #dropMissing() {
    let next: Map<string, Memory> | null = null;
    for (const id of this.#cards.keys()) {
      if (this.#live.has(id)) continue;
      next ??= new Map(this.#cards);
      next.delete(id);
      this.#stale.delete(id);
    }
    if (next) this.#cards = next;
  }
}

export const library = new Library();
