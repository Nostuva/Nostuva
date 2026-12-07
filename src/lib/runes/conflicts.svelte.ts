import { listen } from "@tauri-apps/api/event";
import {
  listSyncConflicts,
  previewSyncConflict,
  resolveSyncConflict,
  sessionRelockSpace,
  sessionUnlockedSpaces,
  unlockSpace,
  type ConflictChoice,
  type ConflictEntry,
  type ConflictPreview,
} from "$commands";
import {
  RELOCKED_NOTICE,
  resolvedNotice,
  RESOLVED_ELSEWHERE_NOTICE,
  splitConflicts,
  STALE_NOTICE,
  type OpenEntry,
} from "$lib/sync/conflictView";
import type { ProtectedSessionSummary } from "$lib/types";
import { errorDetails } from "$lib/utils/errorDetails";
import { sessionSpaces } from "./spaces.svelte";

export type PreviewState =
  | { status: "loading" }
  | { status: "ready"; preview: ConflictPreview }
  | { status: "failed"; message: string };

export type ConflictNotice = { tone: "info" | "good"; text: string };

export type LoadPhase = "loading" | "ready" | "failed";

export interface CopyLink {
  href: string;
}

export interface UnlockState {
  busy: boolean;
  error: string | null;
}

const NO_UNLOCK: UnlockState = { busy: false, error: null };

function entryKey(entry: OpenEntry): string {
  return `${entry.conflictId}:${entry.mine.versionId}:${entry.theirs.versionId}`;
}

function copyHref(
  spaceId: string | null,
  copyMemoryId: string | null,
): string | null {
  if (!copyMemoryId) return null;
  return spaceId ? `/vault/${spaceId}/${copyMemoryId}` : `/${copyMemoryId}`;
}

function createConflictStore() {
  let entries = $state<ConflictEntry[]>([]);
  let sessions = $state<Record<string, ProtectedSessionSummary>>({});
  let previews = $state<Record<string, PreviewState>>({});
  let phase = $state<LoadPhase>("loading");
  let loadError = $state<string | null>(null);
  let notice = $state<ConflictNotice | null>(null);
  let copyLink = $state<CopyLink | null>(null);
  let busyConflict = $state<string | null>(null);
  let cardErrors = $state<Record<string, string>>({});
  let unlocks = $state<Record<string, UnlockState>>({});
  const unlockedHere = new Set<string>();
  let loadToken = 0;
  let generation = 0;

  const lists = $derived(splitConflicts(entries));

  function previewTarget(entry: OpenEntry) {
    const spaceId = entry.spaceId;
    return {
      conflictId: entry.conflictId,
      spaceId,
      epoch: spaceId ? (sessions[spaceId]?.epoch ?? null) : null,
    };
  }

  function authorized(spaceId: string | null, epoch?: number | null) {
    if (spaceId === null) return true;
    if (!sessionSpaces.has(spaceId)) return false;
    return epoch === undefined || sessions[spaceId]?.epoch === epoch;
  }

  function withheld(entry: ConflictEntry): ConflictEntry {
    if (!entry.protected || authorized(entry.spaceId)) return entry;
    return {
      ...entry,
      locked: true,
      memoryId: null,
      resourceKind: null,
      kind: null,
      mine: null,
      theirs: null,
      detectedAt: null,
    };
  }

  async function loadPreview(entry: OpenEntry, token: number) {
    const key = entryKey(entry);
    const target = previewTarget(entry);
    const current = () =>
      token === loadToken && authorized(target.spaceId, target.epoch);
    try {
      const preview = await previewSyncConflict(target);
      if (current()) previews[key] = { status: "ready", preview };
    } catch (error) {
      if (current()) {
        previews[key] = { status: "failed", message: errorDetails(error) };
      }
    }
  }

  function pruneState(open: OpenEntry[]) {
    const keys = new Set(open.map(entryKey));
    const ids = new Set(open.map(entry => entry.conflictId));
    previews = Object.fromEntries(
      Object.entries(previews).filter(([key]) => keys.has(key)),
    );
    cardErrors = Object.fromEntries(
      Object.entries(cardErrors).filter(([id]) => ids.has(id)),
    );
  }

  function noticeForChanges(before: OpenEntry[], found: ConflictEntry[]) {
    const open = new Map(
      splitConflicts(found).open.map(entry => [
        entry.conflictId,
        entryKey(entry),
      ]),
    );
    const stillListed = new Set(found.map(entry => entry.conflictId));
    const moved = before.some(
      entry =>
        open.has(entry.conflictId) &&
        open.get(entry.conflictId) !== entryKey(entry),
    );
    const settled = before.some(entry => !stillListed.has(entry.conflictId));
    const lockedAgain = found.some(
      entry =>
        entry.locked &&
        before.some(previous => previous.conflictId === entry.conflictId),
    );
    if (lockedAgain) notice = { tone: "info", text: RELOCKED_NOTICE };
    else if (moved) notice = { tone: "info", text: STALE_NOTICE };
    else if (settled)
      notice = { tone: "info", text: RESOLVED_ELSEWHERE_NOTICE };
  }

  async function load(ownChange = false) {
    const token = ++loadToken;
    try {
      const [found, unlocked] = await Promise.all([
        listSyncConflicts(),
        sessionUnlockedSpaces(),
      ]);
      if (token !== loadToken) return;
      const wasReady = phase === "ready";
      const previousOpen = lists.open;
      sessions = Object.fromEntries(
        unlocked
          .filter(session => sessionSpaces.has(session.space_id))
          .map(session => [session.space_id, session]),
      );
      const shown = found.map(withheld);
      entries = shown;
      phase = "ready";
      loadError = null;
      const open = splitConflicts(shown).open;
      if (wasReady && !ownChange) noticeForChanges(previousOpen, shown);
      pruneState(open);
      await Promise.all(
        open
          .filter(entry => previews[entryKey(entry)]?.status !== "ready")
          .map(entry => {
            previews[entryKey(entry)] = { status: "loading" };
            return loadPreview(entry, token);
          }),
      );
    } catch (error) {
      if (token !== loadToken) return;
      loadError = errorDetails(error);
      phase = "failed";
    }
  }

  async function resolve(entry: OpenEntry, choice: ConflictChoice) {
    const started = generation;
    busyConflict = entry.conflictId;
    delete cardErrors[entry.conflictId];
    notice = null;
    copyLink = null;
    try {
      const outcome = await resolveSyncConflict(
        previewTarget(entry),
        {
          localVersionId: entry.mine.versionId,
          remoteVersionId: entry.theirs.versionId,
        },
        choice,
      );
      if (started !== generation) return;
      if (outcome.outcome === "resolved") {
        const { resolution } = outcome;
        const href = copyHref(entry.spaceId, resolution.copyMemoryId);
        copyLink = href ? { href } : null;
        notice = {
          tone: "good",
          text: resolvedNotice(
            choice,
            resolution.deletedMemory,
            resolution.copyMemoryId !== null,
          ),
        };
      } else {
        notice = {
          tone: "info",
          text:
            outcome.refresh.current.length > 0
              ? STALE_NOTICE
              : RESOLVED_ELSEWHERE_NOTICE,
        };
      }
      await load(true);
    } catch (error) {
      if (started === generation)
        cardErrors[entry.conflictId] = errorDetails(error);
    } finally {
      if (started === generation) busyConflict = null;
    }
  }

  async function unlock(spaceId: string, password: string): Promise<boolean> {
    unlocks[spaceId] = { busy: true, error: null };
    try {
      const wasUnlocked = spaceId in sessions;
      const summary = await unlockSpace(spaceId, password);
      sessionSpaces.set(summary.space_id, summary.slug);
      if (!wasUnlocked) unlockedHere.add(spaceId);
      unlocks[spaceId] = NO_UNLOCK;
      await load(true);
      return true;
    } catch (error) {
      unlocks[spaceId] = { busy: false, error: errorDetails(error) };
      return false;
    }
  }

  async function relock(spaceId: string) {
    sessionSpaces.delete(spaceId);
    unlockedHere.delete(spaceId);
    try {
      await sessionRelockSpace(spaceId);
    } finally {
      await load(true);
    }
  }

  async function attach(): Promise<() => void> {
    const started = generation;
    const stops = await Promise.all([
      listen("sync:conflicts", () => void load()),
      listen("sync:applied", () => void load()),
    ]);
    const stop = () => stops.forEach(unlisten => unlisten());
    if (started !== generation) {
      stop();
      return () => {};
    }
    await load();
    return stop;
  }

  async function dispose() {
    const ids = [...unlockedHere];
    unlockedHere.clear();
    for (const id of ids) sessionSpaces.delete(id);
    await Promise.allSettled(ids.map(id => sessionRelockSpace(id)));
  }

  function reloadIfRelocked(openSpaceIds: string[]) {
    const stillUnlocked = new Set(openSpaceIds);
    const lost = Object.keys(sessions).some(id => !stillUnlocked.has(id));
    if (lost) void load();
  }

  function forget() {
    generation++;
    loadToken++;
    busyConflict = null;
    entries = [];
    sessions = {};
    previews = {};
    cardErrors = {};
    notice = null;
    copyLink = null;
    phase = "loading";
  }

  function dismissNotice() {
    notice = null;
    copyLink = null;
  }

  return {
    get entries() {
      return entries;
    },
    get lists() {
      return lists;
    },
    get sessions() {
      return sessions;
    },
    get previews() {
      return previews;
    },
    get phase() {
      return phase;
    },
    get loadError() {
      return loadError;
    },
    get notice() {
      return notice;
    },
    get copyLink() {
      return copyLink;
    },
    get busyConflict() {
      return busyConflict;
    },
    get cardErrors() {
      return cardErrors;
    },
    get unlocks() {
      return unlocks;
    },
    previewKey: entryKey,
    load,
    resolve,
    unlock,
    relock,
    attach,
    dispose,
    reloadIfRelocked,
    dismissNotice,
    forget,
  };
}

export const conflictStore = createConflictStore();
