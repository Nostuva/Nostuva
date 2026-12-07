import { invoke } from "@tauri-apps/api/core";
import { tick } from "svelte";
import { invalidateAll, goto } from "$app/navigation";
import { remeasureMasonry } from "$lib/attachments";
import { memoryLayout } from "$lib/runes/memoryLayout.svelte";
import { parseMemoryLayout, readColumnTracks } from "$lib/utils/memoryLayout";
import { getDb } from "$lib/db";
import { createMemory, updateMemory } from "$lib/db/memories/methods";
import {
  adjustCounterDayCount,
  createCounter,
  getCounterEntryForDate,
  incrementCounter,
  localDateString,
  setCounterDayNote,
} from "$lib/db/counters";
import {
  addMemoriesToSpace,
  createSpace,
  lockSpace,
} from "$lib/db/spaces/methods";
import { attachTags } from "$lib/db/tags";
import { sessionSpaceView } from "$lib/commands/protectedSpaces";
import { syncMemoryTasks } from "$lib/commands/schedules";
import { trashMemories } from "$lib/commands/trash";
import { ingestFile, linkMemoryAttachment } from "$lib/commands/ingest";
import { error as logError } from "@tauri-apps/plugin-log";
import type { Editor } from "@tiptap/core";
import {
  SOURCE_PREFIX,
  SEED_TAG,
  LOCK_PASSWORD,
  notes,
  links,
  media,
  paragraph,
  documentBody,
} from "./data";
import { seedScale } from "./scaleSeed";
import { heavyThumbnails, seedHeavyBatch, type HeavyItem } from "./heavySeed";

declare const __NOSTUVA_AGENT_TOKEN__: string;
declare const __NOSTUVA_AGENT_ORIGIN__: string;
const fixtures = import.meta.glob("./fixtures/*", {
  query: "?url",
  import: "default",
  eager: true,
}) as Record<string, string>;
let running = false;

const IMAGE_TYPES: Record<string, string> = {
  "landscape.webp": "image/webp",
  "portrait.webp": "image/webp",
  "screenshot.jpg": "image/jpeg",
};

type Input = {
  action: string;
  set?: string;
  count?: number;
  remove?: boolean;
  path?: string;
  selector?: string;
  text?: string;
  value?: string;
  key?: string;
  width?: number;
  height?: number;
  y?: number;
  step?: number;
  mode?: string;
  items?: HeavyItem[];
  budgetMs?: number;
};
type SeedRow = {
  id: string;
  type: string;
  source_kind: string;
  title: string | null;
};

export function control(action: string, input: unknown = {}) {
  return invoke("dev_seed_control", { action, input });
}

const fixtureBytes = new Map<string, Uint8Array<ArrayBuffer>>();
const SCALE_SPACES = [
  ["Scale · cards", "field"],
  ["Scale · station", "station"],
] as const;

async function fixture(file: string) {
  const cached = fixtureBytes.get(file);
  if (cached) return cached;
  const response = await fetch(fixtures[`./fixtures/${file}`]);
  if (!response.ok) throw new Error(`Fixture unavailable: ${file}`);
  const bytes = new Uint8Array(await response.arrayBuffer());
  fixtureBytes.set(file, bytes);
  return bytes;
}

function base64(bytes: Uint8Array) {
  let binary = "";
  for (let offset = 0; offset < bytes.length; offset += 65536) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 65536));
  }
  return btoa(binary);
}

async function seedRows() {
  return (await getDb()).select<SeedRow[]>(
    "SELECT id, type, title, source_kind FROM memories WHERE source_kind LIKE $1 ORDER BY source_kind",
    [`${SOURCE_PREFIX}%`],
  );
}

async function seed(input: Input) {
  await control("check");
  const backup = await control("backup");
  if (input.remove) {
    const removed = await control("remove", { set: input.set });
    await goto("/");
    await invalidateAll();
    return { backup, removed, rows: await seedRows() };
  }
  const set = input.set ?? "parity";
  if (!["parity", "scale"].includes(set))
    throw new Error("--set must be parity or scale");
  const count = input.count ?? 500;
  if (!Number.isInteger(count) || count < 1 || count > 10000)
    throw new Error("--count must be 1–10000");
  const db = await getDb();
  const existing = new Map(
    (await seedRows()).map(row => [row.source_kind, row.id]),
  );
  const ids: Record<string, string> = {};
  async function ensure(key: string, create: () => Promise<string>) {
    const marker = `${SOURCE_PREFIX}${set}:${key}`;
    const current = existing.get(marker);
    if (current) {
      ids[key] = current;
      return current;
    }
    const id = await create();
    await updateMemory(id, { source_kind: marker });
    await attachTags(id, [SEED_TAG]);
    ids[key] = id;
    return id;
  }
  async function insertNote(
    key: string,
    title: string | undefined,
    body: string,
    type = "note",
    extra = {},
  ) {
    const marker = `${SOURCE_PREFIX}${set}:${key}`;
    await createMemory({ type, title, body, source_kind: marker, ...extra });
    const rows = await db.select<{ id: string }[]>(
      "SELECT id FROM memories WHERE source_kind = $1",
      [marker],
    );
    if (rows.length !== 1)
      throw new Error(`Unexpected fixture identity: ${marker}`);
    return rows[0].id;
  }
  function note(
    key: string,
    title: string | undefined,
    body: string,
    type = "note",
    extra = {},
  ) {
    return ensure(key, () => insertNote(key, title, body, type, extra));
  }
  async function ingestMedia(file: string, mime: string, title: string) {
    const result = await ingestFile(
      new File([await fixture(file)], file, { type: mime }),
      true,
    );
    if (!result.memory_id)
      throw new Error(`Ingest did not create a memory: ${file}`);
    await updateMemory(result.memory_id, { title });
    return result.memory_id;
  }
  async function seedScaleSpaces(memoryIds: string[]) {
    const tracked = (await control("spaces")) as string[];
    const spaces = await db.select<{ id: string; name: string }[]>(
      "SELECT id, name FROM spaces",
    );
    for (const [name, backdrop] of SCALE_SPACES) {
      const known = spaces.find(
        space => tracked.includes(space.id) && space.name === name,
      );
      if (known) {
        await addMemoriesToSpace(known.id, memoryIds);
        continue;
      }
      const space = await createSpace({
        name,
        memory_ids: memoryIds,
        backdrop,
      });
      await control("track-space", { id: space.id });
    }
  }
  if (set === "scale") {
    const scalePrefix = `${SOURCE_PREFIX}scale:`;
    const scaleIds = await seedScale(count, {
      ensure,
      insertNote,
      ingestMedia,
      fixture,
      voice: async () =>
        String(
          await control("voice", { bytes: base64(await fixture("voice.ogg")) }),
        ),
      existingKeys: () =>
        [...existing.keys()]
          .filter(marker => marker.startsWith(scalePrefix))
          .map(marker => marker.slice(scalePrefix.length)),
      discard: async () => {
        await control("remove", { set: "scale" });
        for (const marker of [...existing.keys()])
          if (marker.startsWith(scalePrefix)) existing.delete(marker);
      },
      setCreatedAt: async (id, createdAt) => {
        await db.execute(
          "UPDATE memories SET created_at = $1, date_at = $1 WHERE id = $2",
          [createdAt, id],
        );
      },
    });
    await seedScaleSpaces(scaleIds);
  } else {
    const sealed = new Set(
      (
        await db.select<{ space_id: string }[]>(
          "SELECT space_id FROM vault_spaces",
        )
      ).map(row => row.space_id),
    );
    const sealedSpaceExists = ((await control("spaces")) as string[]).some(id =>
      sealed.has(id),
    );
    for (const item of notes)
      if (!(sealedSpaceExists && item.key === "locked-note"))
        await note(item.key, item.title, item.body);
    await syncMemoryTasks(ids.todo);
    for (const item of links) {
      const { key, ...metadata } = item;
      await note(key, item.title, "", "link", metadata);
    }
    for (const item of media)
      await ensure(item.key, () =>
        ingestMedia(item.file, item.mime, item.title),
      );
    await ensure("voice", async () =>
      String(
        await control("voice", { bytes: base64(await fixture("voice.ogg")) }),
      ),
    );
    for (const item of [
      {
        key: "countdown",
        kind: "decrease" as const,
        title: "Moving to Lisbon",
        start_date: "2026-01-12",
        target_date: "2027-03-01",
      },
      {
        key: "streak",
        kind: "increase_manual" as const,
        title: "Doing exercise",
        start_date: "2022-01-01",
      },
      {
        key: "days-since",
        kind: "increase_auto" as const,
        title: "Japan trip",
        start_date: "2026-03-31",
      },
    ]) {
      await ensure(item.key, async () => {
        const id = await createCounter(item);
        if (item.key === "streak") {
          for (let i = 4; i >= 0; i--)
            await incrementCounter(
              id,
              1,
              new Date(Date.now() - i * 86400000).toISOString().slice(0, 10),
            );
        }
        return id;
      });
    }
    await ensure("note-file", async () => {
      const attachment = await ingestFile(
        new File([await fixture("packing.csv")], "packing.csv", {
          type: "text/csv",
        }),
        false,
      );
      const marker = `${SOURCE_PREFIX}parity:note-file`;
      await createMemory({
        type: "note",
        title: "Before we leave",
        source_kind: marker,
        body: documentBody(
          paragraph("A little packing list for the long way home."),
          {
            type: "fileAttachment",
            attrs: {
              attachmentId: attachment.attachment_id,
              fileName: "packing.csv",
              fileSize: 49,
              mimeType: "text/csv",
            },
          },
        ),
      });
      const rows = await db.select<{ id: string }[]>(
        "SELECT id FROM memories WHERE source_kind = $1",
        [marker],
      );
      await linkMemoryAttachment(rows[0].id, attachment.attachment_id);
      return rows[0].id;
    });
    await attachTags(ids["short-note"], [
      "coast",
      "travel",
      "lighthouse",
      "ideas",
      "2026",
      "weekend",
      "Japan",
      "photography",
      "writing",
      "inspiration",
      "saved",
      "personal",
    ]);
    for (const id of [ids["short-note"], ids.landscape, ids.countdown])
      await invoke("set_memory_pinned", { id, pinned: true });
    const tracked = (await control("spaces")) as string[];
    const spaces = await db.select<{ id: string; name: string }[]>(
      "SELECT id, name FROM spaces",
    );
    if (
      !spaces.some(
        space => tracked.includes(space.id) && space.name === "Coast · parity",
      )
    ) {
      const space = await createSpace({
        name: "Coast · parity",
        memory_ids: [ids["short-note"], ids.landscape, ids["days-since"]],
      });
      await control("track-space", { id: space.id });
    }
    if (!sealedSpaceExists) {
      const space = await createSpace({
        name: "Private · parity",
        memory_ids: [ids["locked-note"]],
      });
      await control("track-space", { id: space.id });
      await lockSpace(space.id, LOCK_PASSWORD);
    }
  }
  await goto("/");
  await invalidateAll();
  const rows = await seedRows();
  const counts: Record<string, number> = {};
  for (const row of rows) counts[row.type] = (counts[row.type] ?? 0) + 1;
  return {
    backup,
    set,
    counts,
    total: rows.length,
    rows,
    spaces: await db.select(
      "SELECT id, name, slug FROM spaces WHERE id IN (SELECT space_id FROM space_memories sm JOIN memories m ON m.id=sm.memory_id WHERE m.source_kind LIKE $1)",
      [`${SOURCE_PREFIX}%`],
    ),
  };
}

const nextFrame = () => new Promise<number>(r => requestAnimationFrame(r));

function percentile(sorted: number[], fraction: number) {
  return sorted[
    Math.min(sorted.length - 1, Math.floor(sorted.length * fraction))
  ];
}

async function measureDashboard(step = 36) {
  const cards = () => [
    ...document.querySelectorAll<HTMLElement>("[data-memory-id]"),
  ];
  await goto("/settings");
  await new Promise(resolve => setTimeout(resolve, 600));
  const start = performance.now();
  await goto("/");
  let domMs = 0;
  let spansMs = 0;
  let stableSince = 0;
  let previousCount = -1;
  for (;;) {
    await nextFrame();
    const now = performance.now() - start;
    const list = cards();
    if (list.length > 0 && !domMs) domMs = now;
    const settled =
      list.length > 0 && list.every(card => card.style.visibility !== "hidden");
    if (settled && list.length === previousCount) {
      stableSince ||= now;
      if (now - stableSince > 330) {
        spansMs = stableSince;
        break;
      }
    } else stableSince = 0;
    previousCount = list.length;
    if (now > 120000) throw new Error("Dashboard never settled");
  }
  const total = document.documentElement.scrollHeight - innerHeight;
  window.scrollTo(0, 0);
  await new Promise(resolve => setTimeout(resolve, 300));
  const deltas: number[] = [];
  let last = await nextFrame();
  for (let y = 0; y < total; y += step) {
    window.scrollTo(0, y);
    const now = await nextFrame();
    deltas.push(now - last);
    last = now;
  }
  window.scrollTo(0, 0);
  const sorted = [...deltas].sort((a, b) => a - b);
  return {
    cards: cards().length,
    domMs: Math.round(domMs),
    spansMs: Math.round(spansMs),
    pageHeight: document.documentElement.scrollHeight,
    frames: deltas.length,
    p50: percentile(sorted, 0.5),
    p95: percentile(sorted, 0.95),
    p99: percentile(sorted, 0.99),
    worst: sorted[sorted.length - 1],
    over34: sorted.filter(delta => delta > 34).length,
  };
}

function firstVisibleCard() {
  const cards = [
    ...document.querySelectorAll<HTMLElement>(".memory-card[data-memory-id]"),
  ];
  const visible = cards
    .map(card => {
      const { top, left, bottom } = card.getBoundingClientRect();
      return { id: card.dataset.memoryId!, top, left, bottom };
    })
    .filter(rect => rect.top >= 0)
    .sort((a, b) => a.top - b.top || a.left - b.left)[0];
  return visible && { id: visible.id, top: Math.round(visible.top) };
}

function measureLayout() {
  const grid =
    document.querySelector<HTMLElement>(".memory-card")?.parentElement;
  const tracks = grid
    ? readColumnTracks(getComputedStyle(grid).gridTemplateColumns)
    : { columns: 0, width: 0 };
  const variants: Record<string, number> = {};
  for (const shell of document.querySelectorAll<HTMLElement>(
    ".memory-card article[data-variant]",
  )) {
    const variant = shell.dataset.variant ?? "none";
    variants[variant] = (variants[variant] ?? 0) + 1;
  }
  return {
    layout: memoryLayout.current,
    viewport: innerWidth,
    columns: tracks.columns,
    columnWidth: tracks.width,
    variants,
    composer: document.querySelector<HTMLElement>(".anchor")?.style.gridColumn,
    firstVisible: firstVisibleCard(),
    scrollY: Math.round(scrollY),
  };
}

async function setLayout(mode: string | undefined) {
  const before = firstVisibleCard();
  const started = performance.now();
  void memoryLayout.set(parseMemoryLayout(mode));
  await tick();
  await remeasureMasonry();
  const switchMs = Math.round(performance.now() - started);
  await nextFrame();
  return { switchMs, before, ...measureLayout() };
}

const STREAK_HISTORY_DAYS = 70;
const STREAK_HISTORY_NOTES = new Map([
  [1, "Easy pace, legs felt light."],
  [3, "Rain from the start. Ran anyway."],
  [8, "Felt sluggish at the start but pushed through."],
  [12, "New route along the river."],
  [17, "Short one, early meeting."],
  [24, "Cold air helped."],
  [31, "Best morning in weeks."],
  [45, "Back after the cold."],
]);

async function seedStreakHistory() {
  const now = new Date();
  const isoDaysAgo = (days: number) => {
    const date = new Date(now);
    date.setDate(now.getDate() - days);
    return localDateString(date);
  };
  const id = await createCounter({
    kind: "increase_manual",
    title: "Morning Runs",
    start_date: isoDaysAgo(STREAK_HISTORY_DAYS),
  });
  for (let ago = STREAK_HISTORY_DAYS - 1; ago >= 1; ago--) {
    const isGap = ago % 7 === 3 || ago === 16 || ago === 40 || ago === 41;
    const taps = isGap ? 0 : ((ago * 5) % 11) + 1;
    if (taps > 0) await adjustCounterDayCount(id, isoDaysAgo(ago), taps);
    const note = STREAK_HISTORY_NOTES.get(ago);
    if (note) await setCounterDayNote(id, isoDaysAgo(ago), note);
  }
  await invalidateAll();
  return { id, start: isoDaysAgo(STREAK_HISTORY_DAYS) };
}

async function setStreakToday(id: string, count: number) {
  const today = localDateString(new Date());
  const stored =
    (await getCounterEntryForDate(id, today))?.increment_count ?? 0;
  await adjustCounterDayCount(id, today, count - stored);
  await invalidateAll();
  return { id, today, was: stored, now: count };
}

function measureScroller(selector: string) {
  const scroller = document.querySelector<HTMLElement>(selector);
  if (!scroller) throw new Error(`Missing element: ${selector}`);
  const bounds = scroller.getBoundingClientRect();
  const overflowing = [...scroller.querySelectorAll<HTMLElement>("*")]
    .map(element => ({
      element,
      rect: element.getBoundingClientRect(),
    }))
    .filter(({ rect }) => rect.height > 0 && rect.bottom > bounds.bottom + 0.5)
    .map(({ element, rect }) => ({
      tag: element.tagName.toLowerCase(),
      className: element.getAttribute("class")?.slice(0, 60) ?? "",
      top: Math.round(rect.top),
      bottom: Math.round(rect.bottom),
    }));
  return {
    scrollHeight: scroller.scrollHeight,
    clientHeight: scroller.clientHeight,
    scrollTop: scroller.scrollTop,
    top: Math.round(bounds.top),
    bottom: Math.round(bounds.bottom),
    windowScrollY: window.scrollY,
    documentScrollHeight: document.documentElement.scrollHeight,
    innerHeight: window.innerHeight,
    overflowing: overflowing.slice(0, 12),
  };
}

function readPondFrameStats() {
  return (
    (window as unknown as { __pondFrameMs?: unknown }).__pondFrameMs ?? null
  );
}

async function dispatch(input: Input): Promise<unknown> {
  await control("check");
  switch (input.action) {
    case "eval":
      return (0, eval)(String((input as { text?: string }).text));
    case "invalidate":
      await invalidateAll();
      break;
    case "seed":
      return seed(input);
    case "seed-heavy":
      await control("backup");
      return seedHeavyBatch(input.items ?? [], control);
    case "heavy-thumbnails":
      return heavyThumbnails(input.budgetMs);
    case "resize":
      return control("resize", input);
    case "navigate":
      if (location.pathname !== "/") await goto("/");
      await goto(input.path ?? "/");
      break;
    case "restore-editor-fixture": {
      if (location.pathname !== "/") await goto("/");
      const row = (await seedRows()).find(
        row => row.source_kind === `${SOURCE_PREFIX}parity:short-note`,
      );
      if (!row) throw new Error("Seeded editor fixture missing");
      await new Promise(resolve => setTimeout(resolve, 1500));
      await updateMemory(row.id, {
        title: notes[0].title,
        body: notes[0].body,
      });
      return { restored: row.id };
    }
    case "scroll":
      window.scrollTo(0, input.y ?? 0);
      break;
    case "click": {
      const element = document.querySelector<HTMLElement>(input.selector ?? "");
      if (!element) throw new Error(`Missing element: ${input.selector}`);
      element.click();
      break;
    }
    case "context-menu": {
      const element = document.querySelector<HTMLElement>(input.selector ?? "");
      if (!element) throw new Error(`Missing element: ${input.selector}`);
      const box = element.getBoundingClientRect();
      element.dispatchEvent(
        new MouseEvent("contextmenu", {
          bubbles: true,
          cancelable: true,
          clientX: box.left + box.width / 2,
          clientY: box.top + box.height / 2,
        }),
      );
      break;
    }
    case "click-text": {
      const element = [
        ...document.querySelectorAll<HTMLElement>(
          'button, a, [role="menuitem"]',
        ),
      ].find(node => node.textContent?.trim() === input.text);
      if (!element) throw new Error(`No control reads: ${input.text}`);
      element.click();
      break;
    }
    case "type": {
      const element = document.querySelector<HTMLInputElement>(
        input.selector ?? "",
      );
      if (!element) throw new Error(`Missing element: ${input.selector}`);
      element.value = input.value ?? "";
      element.dispatchEvent(new Event("input", { bubbles: true }));
      break;
    }
    case "no-view-transitions":
      Object.defineProperty(document, "startViewTransition", {
        value: undefined,
      });
      break;
    case "attach-fixture": {
      const element = document.querySelector<HTMLInputElement>(
        input.selector ?? "",
      );
      if (!element) throw new Error(`Missing element: ${input.selector}`);
      const name = input.path ?? "";
      const transfer = new DataTransfer();
      transfer.items.add(
        new File([await fixture(name)], name, { type: IMAGE_TYPES[name] }),
      );
      element.files = transfer.files;
      element.dispatchEvent(new Event("change", { bubbles: true }));
      break;
    }
    case "trash-seeded": {
      const db = await getDb();
      const seeded = `${SOURCE_PREFIX}%`;
      const rows = await db.select<{ id: string }[]>(
        "SELECT id FROM memories WHERE source_kind LIKE $1 AND deleted_at IS NULL",
        [seeded],
      );
      await trashMemories(rows.map(row => row.id));
      await db.execute(
        `UPDATE memories
         SET deleted_at = deleted_at - (abs(random()) % 29) * 86400000 - (abs(random()) % 86400) * 1000
         WHERE source_kind LIKE $1 AND deleted_at IS NOT NULL`,
        [seeded],
      );
      await invalidateAll();
      break;
    }
    case "age-trash": {
      const db = await getDb();
      const needle = `%${input.text ?? ""}%`;
      await db.execute(
        `UPDATE memories
         SET deleted_at = deleted_at - $1 * 86400000
         WHERE deleted_at IS NOT NULL AND (title LIKE $2 OR body LIKE $2)`,
        [input.step ?? 31, needle],
      );
      await invalidateAll();
      break;
    }
    case "age-vault-trash": {
      const spaceId = location.pathname.split("/")[2];
      const view = await sessionSpaceView(spaceId);
      const aged = await control("age-vault-trash", {
        spaceId,
        epoch: view.epoch,
        days: input.step ?? 31,
      });
      await invalidateAll();
      return aged;
    }
    case "submit": {
      const element = document.querySelector<HTMLElement>(input.selector ?? "");
      if (!element) throw new Error(`Missing element: ${input.selector}`);
      const form = element.closest("form");
      if (!form) throw new Error(`No form around: ${input.selector}`);
      form.requestSubmit();
      break;
    }
    case "press": {
      const element = document.querySelector<HTMLElement>(input.selector ?? "");
      if (!element) throw new Error(`Missing element: ${input.selector}`);
      for (const type of ["keydown", "keyup"]) {
        element.dispatchEvent(
          new KeyboardEvent(type, {
            key: input.key,
            bubbles: true,
            cancelable: true,
          }),
        );
      }
      break;
    }
    case "settings-section": {
      const heading = [...document.querySelectorAll("h2,h3")].find(
        node => node.textContent?.replace(/\s+/g, " ").trim() === input.text,
      );
      if (!heading) throw new Error(`Settings section missing: ${input.text}`);
      heading.scrollIntoView({ block: "start" });
      break;
    }
    case "editor": {
      const element = document.querySelector<HTMLElement>(".tiptap");
      const editor = (element as (HTMLElement & { editor?: Editor }) | null)
        ?.editor;
      if (!editor) throw new Error("Real Tiptap editor missing");
      if (input.mode === "slash") editor.commands.focus("end");
      if (input.mode === "slash") {
        editor.commands.insertContent({ type: "paragraph" });
        editor.commands.insertContent("/");
      } else editor.commands.selectAll();
      break;
    }
    case "streak-history":
      return seedStreakHistory();
    case "streak-today":
      return setStreakToday(input.key ?? "", input.count ?? 0);
    case "pond-frame-ms":
      return readPondFrameStats();
    case "measure-scroller":
      return measureScroller(input.selector ?? ".counter-view");
    case "measure-dashboard":
      return measureDashboard(input.step);
    case "measure-layout":
      return measureLayout();
    case "set-layout":
      return setLayout(input.mode);
    case "inspect":
      break;
    default:
      throw new Error(`Unknown agent action: ${input.action}`);
  }
  await new Promise(resolve =>
    setTimeout(resolve, input.action === "navigate" ? 1600 : 650),
  );
  return {
    path: location.pathname + location.search,
    width: innerWidth,
    height: innerHeight,
    text: document.body.innerText,
    headings: [...document.querySelectorAll("h2,h3")].map(node =>
      node.textContent?.trim(),
    ),
    buttons: [...document.querySelectorAll("button")].map(node => ({
      text: node.textContent?.trim(),
      label: node.getAttribute("aria-label"),
    })),
    rows: await seedRows(),
    cards: [...document.querySelectorAll<HTMLElement>("[data-memory-id]")].map(
      element => {
        const { x, y, width, height } = element.getBoundingClientRect();
        return { id: element.dataset.memoryId, x, y, width, height };
      },
    ),
  };
}

export async function startAgent() {
  if (running || !import.meta.env.DEV) return;
  // Defined only when a dev bridge plugin is loaded (NOSTUVA_DEV_PLUGIN in vite.config.js).
  if (typeof __NOSTUVA_AGENT_TOKEN__ === "undefined") return;
  let ready = false;
  for (let attempt = 0; attempt < 40 && !ready; attempt++) {
    try {
      await control("check");
      ready = true;
    } catch {
      await new Promise(resolve => setTimeout(resolve, 500));
    }
  }
  if (!ready) return;
  running = true;
  const headers = {
    Authorization: `Bearer ${__NOSTUVA_AGENT_TOKEN__}`,
    "Content-Type": "application/json",
  };
  while (running) {
    try {
      const response = await fetch(
        `${__NOSTUVA_AGENT_ORIGIN__}/__nostuva_agent/poll`,
        { headers },
      );
      const job = await response.json();
      if (job) {
        let result;
        try {
          result = { ok: true, data: await dispatch(job.input) };
        } catch (error) {
          result = { ok: false, error: String(error) };
        }
        await fetch(`${__NOSTUVA_AGENT_ORIGIN__}/__nostuva_agent/reply`, {
          method: "POST",
          headers,
          body: JSON.stringify({ id: job.id, result }),
        });
      }
    } catch (error) {
      logError(`Dev seed agent: ${String(error)}`);
    }
    await new Promise(resolve => setTimeout(resolve, 300));
  }
}
