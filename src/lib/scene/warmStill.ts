import {
  computeCounterValue,
  getCounterMeta,
  localDateString,
} from "$lib/db/counters";
import { motion as motionPrefs } from "$lib/motion/prefs.svelte";
import type { CounterMeta } from "$lib/types/counters";
import { hasStoredThumbnail } from "$lib/components/MemoryCard/mediaProps";
import { attachmentThumbnailUrl } from "$lib/utils/attachmentUrl";
import {
  gardenStillUrl,
  loadMarkPixels,
  smallGardenStillOf,
} from "$lib/scene/garden/pack";
import {
  gardenState,
  openingStill,
  shownState,
} from "$lib/scene/garden/schedule";
import { smallStillOf, stillUrl } from "$lib/scene/room/pack";
import { arrivalSeen, browserSeenStore } from "$lib/scene/room/seen";
import { readsPdfInline } from "$lib/pdf/isPdfReader";
import { sceneSettings } from "$lib/scene/sceneSettings.svelte";
import {
  loadDocumentDetail,
  loadGardenStage,
  loadRoomStage,
} from "./stageModules";
import {
  keepSmallStill,
  keepStill,
  keepThumbnail,
  warmThumbnail,
} from "./stillCache";

interface ScenePage {
  memory: {
    id: string;
    type: string;
    payload_json?: string | null;
    attachments?: {
      id: string;
      held_by?: string[];
      mime_type?: string | null;
    }[];
  };
  counterMeta?: CounterMeta | null;
}

const FIRST_PICTURE_WAIT_MS = 1000;

function sceneStillOf(
  page: ScenePage,
): { still: string; garden: boolean } | null {
  const meta = page.counterMeta;
  if (page.memory.type !== "counter" || !meta) return null;
  if (meta.kind === "increase_manual") return null;
  const today = localDateString(new Date(), meta.timezone);
  const count = computeCounterValue(meta, today);
  if (meta.kind === "decrease" || meta.origin_kind === "decrease") {
    const seen = arrivalSeen(
      browserSeenStore(),
      page.memory.id,
      meta.target_date,
    );
    const kind =
      meta.kind === "increase_auto"
        ? "after"
        : !meta.target_date || count > 0 || !seen
          ? "waiting"
          : "resting";
    return { still: stillUrl(kind), garden: false };
  }
  const start = meta.start_date ?? today;
  const moving =
    sceneSettings.enabled &&
    sceneSettings.motion !== "still" &&
    !motionPrefs.reduced;
  const kind = openingStill(
    shownState(browserSeenStore(), page.memory.id, start),
    gardenState(count, start, today),
    moving,
  );
  return { still: gardenStillUrl(kind), garden: true };
}

export function warmSceneStill(page: ScenePage) {
  const scene = sceneStillOf(page);
  if (!scene) return;
  if (scene.garden) void loadMarkPixels().catch(() => {});
  void keepStill(scene.still);
}

const speculativeLoads = new Set<string>();

export function preloadSpeculatively<T>(id: string, load: () => Promise<T>) {
  speculativeLoads.add(id);
  return load().finally(() => speculativeLoads.delete(id));
}

export function loadsSpeculatively(id: string) {
  return speculativeLoads.has(id);
}

export function firstPicture(
  page: ScenePage,
  speculative = false,
): Promise<unknown> {
  const { type } = page.memory;
  const thumbnail = storedThumbnailOf(page);
  const picture = readsPdfInline(page.memory)
    ? firstPdfPicture(thumbnail, speculative)
    : thumbnail && (type === "image" || type === "video")
      ? keepThumbnail(thumbnail, speculative)
      : firstScenePicture(page);
  return Promise.race([
    picture,
    new Promise(resolve => setTimeout(resolve, FIRST_PICTURE_WAIT_MS)),
  ]);
}

export function peekThumbnailOf(memory: ScenePage["memory"]): string | null {
  return memory.type === "image" ||
    memory.type === "video" ||
    readsPdfInline(memory)
    ? storedThumbnailOf({ memory })
    : null;
}

export function warmNeighbourPicture(
  memory: ScenePage["memory"] | undefined,
): () => void {
  const thumbnail = memory ? peekThumbnailOf(memory) : null;
  return thumbnail ? warmThumbnail(thumbnail) : () => {};
}

function storedThumbnailOf(page: ScenePage): string | null {
  const attachment = page.memory.attachments?.[0];
  return hasStoredThumbnail(attachment, false)
    ? attachmentThumbnailUrl(attachment!.id)
    : null;
}

function firstPdfPicture(
  thumbnail: string | null,
  speculative: boolean,
): Promise<unknown> {
  return Promise.all([
    thumbnail ? keepThumbnail(thumbnail, speculative) : null,
    loadDocumentDetail().catch(() => {}),
  ]);
}

function firstScenePicture(page: ScenePage): Promise<unknown> {
  const scene = sceneStillOf(page);
  if (!scene) return Promise.resolve();
  const small = smallStillOf(scene.still) ?? smallGardenStillOf(scene.still);
  return Promise.all([
    small ? keepSmallStill(small) : keepStill(scene.still),
    scene.garden ? loadMarkPixels().catch(() => {}) : null,
    scene.garden ? loadGardenStage() : loadRoomStage(),
  ]);
}

export async function warmGardenMarksFor(
  memories: { id: string; type: string }[],
) {
  for (const memory of memories) {
    if (memory.type !== "counter") continue;
    const meta = await getCounterMeta(memory.id).catch(() => null);
    if (meta?.kind !== "increase_auto" || meta.origin_kind === "decrease")
      continue;
    await loadMarkPixels().catch(() => {});
    return;
  }
}
