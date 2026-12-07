import { ingestFile, linkMemoryAttachment } from "$lib/commands/ingest";
import { syncMemoryTasks } from "$lib/commands/schedules";
import {
  createCounter,
  incrementCounter,
  localDateString,
} from "$lib/db/counters";
import { updateMemory } from "$lib/db/memories/methods";
import { attachTags } from "$lib/db/tags";
import { documentBody, paragraph } from "./data";
import { planScale, type ScaleItem } from "./scalePlan";

const DAY = 86_400_000;

export type ScaleHost = {
  ensure(key: string, create: () => Promise<string>): Promise<string>;
  insertNote(
    key: string,
    title: string | undefined,
    body: string,
    type?: string,
    extra?: object,
  ): Promise<string>;
  ingestMedia(file: string, mime: string, title: string): Promise<string>;
  fixture(file: string): Promise<Uint8Array<ArrayBuffer>>;
  voice(): Promise<string>;
  existingKeys(): string[];
  discard(): Promise<void>;
  setCreatedAt(id: string, createdAt: number): Promise<void>;
};

type Of<K extends ScaleItem["kind"]> = Extract<ScaleItem, { kind: K }>;

async function createCounterCard(item: Of<"counter">) {
  const dateDaysAgo = (daysAgo: number) =>
    localDateString(new Date(Date.now() - daysAgo * DAY));
  const id = await createCounter({
    kind: item.counter,
    title: item.title,
    start_date: dateDaysAgo(item.startDaysAgo),
    target_date:
      item.targetDaysAhead === undefined
        ? undefined
        : dateDaysAgo(-item.targetDaysAhead),
  });
  for (const daysAgo of [...(item.activeDaysAgo ?? [])].sort((a, b) => b - a))
    await incrementCounter(id, 1, dateDaysAgo(daysAgo));
  return id;
}

export async function seedScale(
  count: number,
  host: ScaleHost,
): Promise<string[]> {
  const plan = planScale(count);
  const planned = new Set(plan.map(item => item.key));
  if (host.existingKeys().some(key => !planned.has(key))) await host.discard();

  const attachmentIds = new Map<string, string>();
  async function attachmentFor(file: string, mime: string) {
    const known = attachmentIds.get(file);
    if (known) return known;
    const bytes = await host.fixture(file);
    const result = await ingestFile(
      new File([bytes], file, { type: mime }),
      false,
    );
    attachmentIds.set(file, result.attachment_id);
    return result.attachment_id;
  }

  async function fileChipNote(item: Of<"file">) {
    const attachmentId = await attachmentFor(item.file, item.mime);
    const { byteLength } = await host.fixture(item.file);
    const id = await host.insertNote(
      item.key,
      item.title,
      documentBody(paragraph(item.text), {
        type: "fileAttachment",
        attrs: {
          attachmentId,
          fileName: item.file,
          fileSize: byteLength,
          mimeType: item.mime,
        },
      }),
    );
    await linkMemoryAttachment(id, attachmentId);
    return id;
  }

  async function create(item: ScaleItem) {
    switch (item.kind) {
      case "note":
        return host.insertNote(item.key, item.title, item.body);
      case "todo": {
        const id = await host.insertNote(item.key, item.title, item.body);
        await syncMemoryTasks(id);
        return id;
      }
      case "link":
        return host.insertNote(item.key, item.title, "", "link", {
          description: item.description,
          source_url: item.source_url,
        });
      case "image":
      case "video":
      case "pdf":
        return host.ingestMedia(item.file, item.mime, item.title);
      case "voice": {
        const id = await host.voice();
        await updateMemory(id, { title: item.title });
        return id;
      }
      case "file":
        return fileChipNote(item);
      case "counter":
        return createCounterCard(item);
    }
  }

  const newest = Date.now() - DAY;
  const ids: string[] = [];
  let age = 0;
  for (const item of plan) {
    const id = await host.ensure(item.key, () => create(item));
    age += item.gapMs;
    await host.setCreatedAt(id, newest - age);
    if (item.tags.length > 0) await attachTags(id, item.tags);
    ids.push(id);
  }
  return ids;
}
