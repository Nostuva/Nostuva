import {
  captureProtectedLink,
  protectedLinkCapabilities,
} from "$lib/commands/links";
import {
  sessionMemoryDetail,
  sessionSaveCopy,
  sessionSaveExport,
  type ProtectedPatch,
} from "$lib/commands/protectedSpaces";
import { sessionMediaDetails } from "$lib/commands/mediaDetails";
import { PROTECTED_DECISIONS } from "./decisions";
import { loadVoicePlayback } from "$lib/utils/attachmentUrl";
import {
  protectedWipeCount,
  releaseProtectedObjectUrl,
  trackProtectedObjectUrl,
} from "$lib/utils/protectedMedia";
import { sessionSpaces } from "$lib/runes/spaces.svelte";
import { loadProtectedVideoSource } from "$lib/utils/protectedVideoSource";
import type { ProtectedMemoryDetail } from "$types";
import type { LinkDetails, LinkMemory } from "$lib/types/links";
import type { FileExports, LinkStore, MediaSources } from "./types";

export interface ProtectedPageContext {
  spaceId: string;
  epoch: number;
  detail: () => ProtectedMemoryDetail;
  serial<T>(work: () => Promise<T>): Promise<T>;
  patch(memoryId: string, changes: ProtectedPatch): Promise<unknown>;
  refresh(memoryId: string): Promise<void>;
}

const NO_DETAILS: LinkDetails = {
  schemaVersion: 1,
  resolvedUrl: null,
  title: null,
  description: null,
  readableText: "",
  mainImage: null,
  icon: null,
  screenshots: [],
  fetchedAt: null,
  capturedAt: null,
  site: null,
};

const FETCH_MESSAGES: Record<string, string> = {
  busy: "Page fetching is busy. Wait a moment and try again.",
  restart_required: "Restart Nostuva before fetching another page.",
  locked: "Unlock this space, reopen the link and try again.",
  changed:
    "The link changed. Reopen it to see the latest version, then try again.",
  offline:
    "Keep Nostuva open and connect to an allowed network, then try again.",
};

function storedDetails(payload: string | null): LinkDetails {
  if (!payload) return NO_DETAILS;
  try {
    return { ...NO_DETAILS, ...JSON.parse(payload) };
  } catch {
    return NO_DETAILS;
  }
}

function linkOf(detail: ProtectedMemoryDetail): LinkMemory {
  const { card } = detail;
  return {
    memoryId: card.id,
    sourceUrl: card.source_url ?? "",
    title: card.title,
    description: card.description,
    details: storedDetails(card.payload_json),
    job: null,
    mode: "manual",
  };
}

function sameUnlock(spaceId: string) {
  const started = protectedWipeCount();
  return () => protectedWipeCount() === started && sessionSpaces.has(spaceId);
}

function lockedAgain(): Error {
  return new Error("The space locked again");
}

export function protectedMedia({
  spaceId,
  epoch,
}: ProtectedPageContext): MediaSources {
  return {
    bindVideo(video, attachment, onError) {
      let active = true;
      const current = sameUnlock(spaceId);
      loadProtectedVideoSource({ spaceId, epoch, mediaId: attachment.id }).then(
        ({ src }) => {
          if (active && current()) video.src = src;
        },
        error => {
          if (active && current()) onError(error);
        },
      );
      return () => {
        active = false;
        video.removeAttribute("src");
        video.load();
      };
    },
    async audio(attachmentId) {
      const current = sameUnlock(spaceId);
      const loaded = await loadVoicePlayback(attachmentId);
      if (!current()) {
        loaded.release();
        throw lockedAgain();
      }
      trackProtectedObjectUrl(loaded.src);
      return {
        src: loaded.src,
        release: () => releaseProtectedObjectUrl(loaded.src),
      };
    },
  };
}

export function protectedLinks(context: ProtectedPageContext): LinkStore {
  const { spaceId, epoch, detail, serial, patch, refresh } = context;

  function current(memoryId: string): LinkMemory {
    if (!sessionSpaces.has(spaceId)) throw lockedAgain();
    const shown = detail();
    if (shown.card.id !== memoryId) throw new Error("This link isn't open");
    return linkOf(shown);
  }

  return {
    async read(memoryId) {
      return current(memoryId);
    },
    update(input) {
      return serial(async () => {
        const open = sameUnlock(spaceId);
        const before = current(input.memoryId);
        if (
          before.sourceUrl !== input.expectedSourceUrl ||
          before.title !== input.expectedTitle ||
          before.description !== input.expectedDescription
        )
          throw new Error("Link changed; reload before saving");
        await patch(input.memoryId, {
          ...(input.url.trim() !== before.sourceUrl
            ? { sourceUrl: input.url }
            : {}),
          title: input.title,
          description: input.description,
        });
        if (!open()) throw lockedAgain();
        const sealed = await sessionMemoryDetail(
          spaceId,
          input.memoryId,
          epoch,
        );
        if (!open()) throw lockedAgain();
        await refresh(input.memoryId);
        if (!open()) throw lockedAgain();
        return linkOf(sealed);
      });
    },
    async capture() {
      throw new Error("Screenshots aren't taken inside a protected space");
    },
    async canFetchDetails() {
      const capabilities = await protectedLinkCapabilities();
      return capabilities.pageDetails;
    },
    async fetchDetails(memoryId) {
      const open = sameUnlock(spaceId);
      try {
        const result = await captureProtectedLink(spaceId, memoryId, epoch);
        if (!open()) return null;
        if (result.stored) {
          await refresh(memoryId);
          return null;
        }
        if (result.disabledReason === "privacy")
          return "Turn on “Fetch link details and screenshots” in Privacy to fetch this page.";
        if (result.disabledReason === "non_html")
          return "This address stays a plain link.";
        return "Page details are unavailable for this address.";
      } catch (reason) {
        if (!open()) return null;
        const kind =
          reason && typeof reason === "object" && "kind" in reason
            ? String(reason.kind)
            : "unavailable";
        return (
          FETCH_MESSAGES[kind] ??
          "Page details are unavailable for this address."
        );
      }
    },
  };
}

export function protectedFiles({
  spaceId,
  epoch,
}: ProtectedPageContext): FileExports {
  return {
    saveCopy: attachmentId => sessionSaveCopy(spaceId, attachmentId, epoch),
    mediaDetails: attachmentId =>
      sessionMediaDetails(spaceId, attachmentId, epoch),
    removeMetadata: async () => {
      throw new Error(PROTECTED_DECISIONS.removeMetadata.reason);
    },
    share: async () => {
      throw new Error(PROTECTED_DECISIONS.shareFile.reason);
    },
    reveal: async () => {
      throw new Error(PROTECTED_DECISIONS.revealFile.reason);
    },
    saveExport: bytes => sessionSaveExport(spaceId, epoch, bytes),
    async openOutside() {
      throw new Error("Protected files open only inside Nostuva");
    },
  };
}
