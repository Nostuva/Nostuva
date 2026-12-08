import type { CounterKind, UpdateMemoryInput } from "$types";
import type { CounterMetaPatch } from "$lib/counters/edits";
import type { ImportReview } from "$lib/privacy/reviewImport";
import type { SeenStore } from "$lib/scene/room/seen";
import type { ProtectedAction } from "./decisions";
import type { Attachment } from "$lib/types";
import type { LinkMemory, UpdateLinkInput } from "$lib/types/links";
import type { MediaMetadata } from "$lib/commands/mediaDetails";
import type { SavedCopy } from "$lib/commands/saveCopy";

export type EmbedSource = File | { path: string };

export interface EmbeddedFile {
  attachmentId: string;
  mimeType: string;
  byteSize: number;
}

export interface MemoryWriter {
  write(
    memoryId: string,
    changes: UpdateMemoryInput,
    previousBody: string | undefined,
  ): Promise<void>;
}

export type TagPlacement = "row" | "chip";

export interface TagWrites {
  attach(
    memoryId: string,
    tagNames: string[],
    placement?: TagPlacement,
  ): Promise<void>;
  detach(
    memoryId: string,
    tagNames: string[],
    placement?: TagPlacement,
  ): Promise<void>;
  removeFromRow(memoryId: string, tag: string): Promise<{ explicit: boolean }>;
  suggest(prefix: string, limit: number): Promise<string[]>;
  color(tagName: string): Promise<string | null>;
}

export interface CounterWrites {
  increment(memoryId: string): Promise<void>;
  adjustDay(memoryId: string, date: string, delta: number): Promise<void>;
  setDayNote(
    memoryId: string,
    date: string,
    note: string | null,
  ): Promise<void>;
  updateMeta(memoryId: string, patch: CounterMetaPatch): Promise<void>;
  setKind(
    memoryId: string,
    kind: Exclude<CounterKind, "increase_manual">,
  ): Promise<void>;
  setContinueAsSince(memoryId: string, enabled: boolean): Promise<void>;
  convertDue(memoryId: string): Promise<void>;
}

export interface PlaybackSource {
  src: string;
  release(): void;
}

export interface MediaSources {
  bindVideo(
    video: HTMLVideoElement,
    attachment: Pick<Attachment, "id" | "held_by">,
    onError: (error: unknown) => void,
  ): () => void;
  audio(attachmentId: string): Promise<PlaybackSource>;
}

export interface LinkStore {
  read(memoryId: string): Promise<LinkMemory>;
  update(input: UpdateLinkInput): Promise<LinkMemory>;
  capture(memoryId: string): Promise<LinkMemory>;
  canFetchDetails(): Promise<boolean>;
  fetchDetails(memoryId: string): Promise<string | null>;
}

export interface FileExports {
  saveCopy(attachmentId: string): Promise<SavedCopy | null>;
  saveExport(bytes: Uint8Array, name: string): Promise<SavedCopy | null>;
  openOutside(attachmentId: string): Promise<void>;
  reveal(attachmentId: string): Promise<void>;
  share(attachmentId: string): Promise<void>;
  mediaDetails(attachmentId: string): Promise<MediaMetadata>;
  removeMetadata(
    memoryId: string,
    attachmentId: string,
    alsoFromSafetyCopies?: boolean,
  ): Promise<boolean>;
}

export interface MemoryStore {
  readonly sealed: boolean;
  readonly home: string;
  readonly writer: MemoryWriter;
  readonly saveTiming: { debounceMs: number; maxDirtyMs: number };
  readonly tags: TagWrites;
  readonly counters: CounterWrites;
  readonly media: MediaSources;
  readonly links: LinkStore;
  readonly files: FileExports;
  allows(action: ProtectedAction): boolean;
  refresh(memoryId: string): Promise<void>;
  setPinned(memoryId: string, pinned: boolean): Promise<void>;
  setDate(memoryId: string, ms: number | null): Promise<void>;
  embedFile(
    memoryId: string | undefined,
    source: EmbedSource,
    review: ImportReview,
  ): Promise<EmbeddedFile>;
  trash(memoryId: string): Promise<void>;
  seenStore(): SeenStore | null;
  markPicker(input: HTMLInputElement, memoryId: string | undefined): void;
}
