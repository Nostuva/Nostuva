// Heavy test library: creates one batch of planned memories through the app's own paths
// (path ingest, note drafts, link/counter/todo creation, PDF annotation layers, card posters).
// The plan and its batches come from an external fixture builder through the dev bridge.
import { invoke } from "@tauri-apps/api/core";
import {
  getDocument,
  GlobalWorkerOptions,
} from "pdfjs-dist/legacy/build/pdf.mjs";
import pdfWorkerUrl from "pdfjs-dist/legacy/build/pdf.worker.mjs?url";
import { getDb } from "$lib/db";
import { createMemory, updateMemory } from "$lib/db/memories/methods";
import {
  createCounter,
  incrementCounter,
  localDateString,
} from "$lib/db/counters";
import { addMemoriesToSpace, createSpace } from "$lib/db/spaces/methods";
import { attachTags } from "$lib/db/tags";
import { syncMemoryTasks } from "$lib/commands/schedules";
import { ingestPath, linkMemoryAttachment } from "$lib/commands/ingest";
import {
  capturePdfAnnotationLayer,
  countPdfMarks,
  loadPdfAnnotationLayer,
  savePdfAnnotationLayer,
  verifyPdfOriginalBytes,
} from "$lib/pdf/annotations";
import { attachmentUrl } from "$lib/utils/attachmentUrl";
import { cardThumbnails } from "$lib/utils/cardThumbnails";
import { SOURCE_PREFIX } from "./data";
import { inkStrokes, type InkPlan } from "./heavyInk";

export const HEAVY_PREFIX = `${SOURCE_PREFIX}heavy:`;
const DAY = 86_400_000;

type Block = [string, string];

export type HeavyItem = {
  key: string;
  kind:
    | "image"
    | "video"
    | "pdf"
    | "note"
    | "image-note"
    | "link"
    | "todo"
    | "counter"
    | "voice";
  title?: string;
  path?: string;
  createdAt: number;
  tags?: string[];
  space?: string;
  pinned?: boolean;
  blocks?: Block[];
  images?: string[];
  link?: {
    url: string;
    description?: string;
    readableText?: string;
    previewPath?: string;
  };
  todo?: [string, boolean][];
  counter?: {
    kind: "decrease" | "increase_manual" | "increase_auto";
    startDaysAgo: number;
    targetDaysAhead?: number;
    activeDaysAgo?: number[];
  };
  voice?: { path: string; durationMs: number; waveform: number[] };
  ink?: InkPlan;
};

type Control = (action: string, input?: unknown) => Promise<unknown>;

function text(value: string) {
  return value ? [{ type: "text", text: value }] : undefined;
}

function blockNode([kind, value]: Block, images: string[]) {
  switch (kind) {
    case "h1":
    case "h2":
    case "h3":
      return {
        type: "heading",
        attrs: { level: Number(kind[1]) },
        content: text(value),
      };
    case "quote":
      return {
        type: "blockquote",
        content: [{ type: "paragraph", content: text(value) }],
      };
    case "li":
      return {
        type: "bulletList",
        content: value.split("\n").map(item => ({
          type: "listItem",
          content: [{ type: "paragraph", content: text(item) }],
        })),
      };
    case "img":
      return {
        type: "image",
        attrs: {
          src: attachmentUrl(images[Number(value)]),
          alt: null,
          title: null,
          width: null,
          height: null,
        },
      };
    default:
      return { type: "paragraph", content: text(value) };
  }
}

function documentFrom(blocks: Block[], images: string[] = []) {
  return JSON.stringify({
    type: "doc",
    content: blocks.map(block => blockNode(block, images)),
  });
}

async function idFor(marker: string) {
  const rows = await (
    await getDb()
  ).select<{ id: string }[]>("SELECT id FROM memories WHERE source_kind = $1", [
    marker,
  ]);
  if (rows.length !== 1) throw new Error(`Unexpected identity: ${marker}`);
  return rows[0].id;
}

async function ingestMemory(path: string) {
  const result = await ingestPath(path, true, "keep");
  if (!result.memory_id) throw new Error(`Ingest made no memory: ${path}`);
  return result;
}

let workerReady = false;

async function annotatePdf(
  memoryId: string,
  attachmentId: string,
  hash: string,
  plan: InkPlan,
) {
  if (!workerReady) {
    GlobalWorkerOptions.workerSrc = pdfWorkerUrl;
    workerReady = true;
  }
  const target = { memoryId, originalContentHash: hash };
  const state = await loadPdfAnnotationLayer(target);
  if (state.layer) return { strokes: 0, existing: true };
  const response = await fetch(attachmentUrl(attachmentId));
  if (!response.ok) throw new Error(`PDF read failed: ${response.status}`);
  const original = await verifyPdfOriginalBytes(
    new Uint8Array(await response.arrayBuffer()),
    hash,
  );
  const task = getDocument({
    data: original.slice(),
    useWorkerFetch: false,
    isOffscreenCanvasSupported: false,
  });
  const doc = await task.promise;
  try {
    const pages: { index: number; view: number[]; rotate: number }[] = [];
    for (const index of plan.pages.filter(page => page <= doc.numPages)) {
      const page = await doc.getPage(index);
      pages.push({ index, view: page.view, rotate: page.rotate });
    }
    let editor = 0;
    let strokes = 0;
    for (const annotation of inkStrokes(plan, pages)) {
      doc.annotationStorage.setValue(`pdfjs_internal_editor_${editor++}`, {
        annotationType: 15,
        pageIndex: annotation.page - 1,
        rect: annotation.rect,
        rotation: annotation.rotate,
        color: annotation.color,
        opacity: annotation.opacity,
        thickness: annotation.thickness,
        paths: { lines: annotation.lines, points: annotation.points },
        structTreeParentId: null,
        popupRef: "",
      });
      strokes += annotation.points.length;
    }
    // Opened whole with no earlier layer, so the increment starts from nothing.
    const layer = await capturePdfAnnotationLayer(
      { delta: new Uint8Array() },
      doc,
      [],
    );
    await savePdfAnnotationLayer(target, state.revision, layer);
    const marks = plan.verify
      ? await countPdfMarks(layer, ref => doc.getPageIndex(ref))
      : null;
    return { strokes, annotations: editor, marks };
  } finally {
    await task.destroy();
  }
}

export async function seedHeavyBatch(items: HeavyItem[], control: Control) {
  const db = await getDb();
  const started = performance.now();
  const existing = new Map(
    (
      await db.select<{ id: string; source_kind: string }[]>(
        "SELECT id, source_kind FROM memories WHERE source_kind LIKE $1",
        [`${HEAVY_PREFIX}%`],
      )
    ).map(row => [row.source_kind, row.id]),
  );
  const results: Record<string, unknown>[] = [];
  const spaces = new Map<string, string[]>();

  async function create(
    item: HeavyItem,
    marker: string,
    extra: Record<string, unknown>,
  ) {
    switch (item.kind) {
      case "image":
      case "video":
      case "pdf": {
        const result = await ingestMemory(item.path!);
        const id = result.memory_id!;
        await updateMemory(id, { title: item.title, source_kind: marker });
        extra.bytes = result.byte_size;
        if (item.ink) {
          extra.ink = await annotatePdf(
            id,
            result.attachment_id,
            result.hash,
            item.ink,
          );
        }
        return id;
      }
      case "note":
      case "todo": {
        const body =
          item.kind === "todo"
            ? JSON.stringify({
                type: "doc",
                content: [
                  {
                    type: "taskList",
                    content: item.todo!.map(([value, checked]) => ({
                      type: "taskItem",
                      attrs: { checked },
                      content: [{ type: "paragraph", content: text(value) }],
                    })),
                  },
                ],
              })
            : documentFrom(item.blocks ?? []);
        await createMemory({
          type: "note",
          title: item.title,
          body,
          source_kind: marker,
        });
        const id = await idFor(marker);
        if (item.kind === "todo") await syncMemoryTasks(id);
        return id;
      }
      case "image-note": {
        const attachments: string[] = [];
        for (const path of item.images ?? []) {
          attachments.push(
            (await ingestPath(path, false, "keep")).attachment_id,
          );
        }
        const id = await invoke<string>("create_note_from_draft", {
          body: documentFrom(item.blocks ?? [], attachments),
        });
        await updateMemory(id, { title: item.title, source_kind: marker });
        extra.images = attachments.length;
        return id;
      }
      case "link": {
        const link = item.link!;
        let preview: { attachment_id: string; hash: string } | null = null;
        if (link.previewPath)
          preview = await ingestPath(link.previewPath, false, "keep");
        const payload = {
          schemaVersion: 1,
          resolvedUrl: link.url,
          title: item.title ?? null,
          description: link.description ?? null,
          readableText: link.readableText ?? "",
          mainImage: preview
            ? { contentHash: preview.hash, sourceUrl: null }
            : null,
          icon: null,
          screenshots: [],
          fetchedAt: item.createdAt,
          capturedAt: null,
          site: null,
        };
        await createMemory({
          type: "link",
          title: item.title,
          body: "",
          description: link.description,
          source_url: link.url,
          source_kind: marker,
          payload_json: JSON.stringify(payload),
        });
        const id = await idFor(marker);
        if (preview) await linkMemoryAttachment(id, preview.attachment_id);
        return id;
      }
      case "counter": {
        const counter = item.counter!;
        const dateDaysAgo = (days: number) =>
          localDateString(new Date(Date.now() - days * DAY));
        const id = await createCounter({
          kind: counter.kind,
          title: item.title,
          start_date: dateDaysAgo(counter.startDaysAgo),
          target_date:
            counter.targetDaysAhead === undefined
              ? undefined
              : dateDaysAgo(-counter.targetDaysAhead),
          timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
        });
        for (const days of [...(counter.activeDaysAgo ?? [])].sort(
          (a, b) => b - a,
        ))
          await incrementCounter(id, 1, dateDaysAgo(days));
        await updateMemory(id, { source_kind: marker });
        return id;
      }
      case "voice": {
        const id = String(
          await control("voice", {
            path: item.voice!.path,
            durationMs: item.voice!.durationMs,
            waveform: item.voice!.waveform,
            title: item.title,
          }),
        );
        await updateMemory(id, { source_kind: marker });
        return id;
      }
    }
  }

  for (const item of items) {
    const marker = `${HEAVY_PREFIX}${item.key}`;
    const itemStarted = performance.now();
    try {
      let id = existing.get(marker);
      const created = !id;
      const result: Record<string, unknown> = { key: item.key };
      if (!id) {
        id = await create(item, marker, result);
        await db.execute(
          "UPDATE memories SET created_at = $1, date_at = CASE WHEN date_source = 'saved' THEN $1 ELSE date_at END WHERE id = $2",
          [item.createdAt, id],
        );
        if (item.tags?.length) await attachTags(id, item.tags);
        if (item.pinned)
          await invoke("set_memory_pinned", { id, pinned: true });
      }
      if (item.space) {
        const list = spaces.get(item.space) ?? [];
        list.push(id);
        spaces.set(item.space, list);
      }
      results.push({
        ...result,
        id,
        created,
        ms: Math.round(performance.now() - itemStarted),
      });
    } catch (error) {
      results.push({
        key: item.key,
        error: String(error),
        ms: Math.round(performance.now() - itemStarted),
      });
    }
  }

  if (spaces.size) {
    const tracked = (await control("spaces")) as string[];
    const known = await db.select<{ id: string; name: string }[]>(
      "SELECT id, name FROM spaces",
    );
    for (const [name, ids] of spaces) {
      const space = known.find(
        row => row.name === name && tracked.includes(row.id),
      );
      if (space) {
        const present = new Set(
          (
            await db.select<{ memory_id: string }[]>(
              "SELECT memory_id FROM space_memories WHERE space_id = $1",
              [space.id],
            )
          ).map(row => row.memory_id),
        );
        await addMemoriesToSpace(
          space.id,
          ids.filter(id => !present.has(id)),
        );
      } else {
        const createdSpace = await createSpace({ name, memory_ids: ids });
        await control("track-space", { id: createdSpace.id });
      }
    }
  }
  return {
    ms: Math.round(performance.now() - started),
    created: results.filter(row => row.created).length,
    errors: results.filter(row => row.error),
    results,
  };
}

const posterGiveUp = new Set<string>();

// Card posters and PDF first-page thumbnails are made by the WebView when a card is shown.
// Request them here, through the same loader the cards use, so the snapshot ships with them.
export async function heavyThumbnails(budgetMs = 120_000) {
  const db = await getDb();
  const started = performance.now();
  const rows = await db.select<{ id: string; mime_type: string }[]>(
    `SELECT DISTINCT a.id, a.mime_type FROM attachments a
     JOIN memory_attachments ma ON ma.attachment_id = a.id
     JOIN memories m ON m.id = ma.memory_id
     LEFT JOIN attachment_thumbs t ON t.attachment_id = a.id
     WHERE t.attachment_id IS NULL AND m.deleted_at IS NULL AND m.source_kind LIKE $1
       AND (a.mime_type LIKE 'video/%' OR a.mime_type = 'application/pdf')`,
    [`${HEAVY_PREFIX}%`],
  );
  const todo = rows.filter(row => !posterGiveUp.has(row.id));
  const done: Record<string, unknown>[] = [];
  for (const row of todo) {
    if (performance.now() - started > budgetMs) break;
    const kind = row.mime_type === "application/pdf" ? "pdf" : "video";
    const itemStarted = performance.now();
    const url = await cardThumbnails.request(row.id, kind, () => 640).url;
    if (!url) posterGiveUp.add(row.id);
    done.push({
      id: row.id,
      kind,
      ok: Boolean(url),
      ms: Math.round(performance.now() - itemStarted),
    });
  }
  return {
    missing: rows.length,
    gaveUp: [...posterGiveUp],
    remaining: todo.length - done.length,
    done,
  };
}
