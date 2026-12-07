import { SOURCE_PREFIX } from "./data";
import { scaleContent, type ScaleContent } from "./scaleContent";
import { createRandom, hashString, type Random } from "./scaleRandom";

export type ScaleKind = ScaleContent["kind"];
export type ScaleItem = ScaleContent & {
  key: string;
  gapMs: number;
  tags: string[];
};

export const SCALE_TAGS = [
  "garden",
  "recipes",
  "travel",
  "reading",
  "ideas",
  "home",
] as const;
const TAGGED_SHARE = 1 / 3;
const MOST_TAGS_PER_CARD = 3;

export const FOLD_CARDS = 12;

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const WEIGHTS: Record<ScaleKind, number> = {
  note: 55,
  image: 10,
  video: 6,
  pdf: 6,
  link: 8,
  counter: 6,
  todo: 3,
  voice: 3,
  file: 3,
};
const KINDS = Object.keys(WEIGHTS) as ScaleKind[];
const PIN_PRIORITY: ScaleKind[] = [
  "video",
  "pdf",
  "counter",
  "link",
  "image",
  "todo",
  "voice",
  "file",
  "note",
];
const FEATURED = new Set<ScaleKind>([
  "video",
  "pdf",
  "counter",
  "link",
  "image",
]);
const ZONES_REQUIRED_FROM = 20;
const SEED = hashString(`${SOURCE_PREFIX}scale`);

function minimumQuota(kind: ScaleKind, count: number) {
  if (FEATURED.has(kind)) return count >= 30 ? 3 : 2;
  return count >= 90 ? 3 : 1;
}

export function scaleQuotas(count: number) {
  const quotas = Object.fromEntries(
    KINDS.map(kind => [kind, Math.floor((count * WEIGHTS[kind]) / 100)]),
  ) as Record<ScaleKind, number>;
  const byRemainder = [...KINDS].sort(
    (a, b) =>
      ((count * WEIGHTS[b]) % 100) - ((count * WEIGHTS[a]) % 100) ||
      KINDS.indexOf(a) - KINDS.indexOf(b),
  );
  let missing = count - KINDS.reduce((sum, kind) => sum + quotas[kind], 0);
  for (const kind of byRemainder) {
    if (missing-- <= 0) break;
    quotas[kind]++;
  }
  if (count >= ZONES_REQUIRED_FROM) {
    for (const kind of KINDS) {
      if (kind !== "note")
        quotas[kind] = Math.max(quotas[kind], minimumQuota(kind, count));
    }
    quotas.note =
      count -
      KINDS.filter(kind => kind !== "note").reduce(
        (sum, kind) => sum + quotas[kind],
        0,
      );
  }
  return quotas;
}

export function scaleZones(count: number) {
  const edge = Math.ceil(count * 0.1);
  const range = (from: number, to: number) =>
    Array.from({ length: Math.max(0, to - from) }, (_, i) => from + i);
  return {
    middle: range(Math.ceil(count * 0.4), Math.floor(count * 0.6)),
    last: range(count - edge, count),
    first: range(0, edge),
  };
}

function clashesAt(slots: ScaleKind[], index: number) {
  const kind = slots[index];
  return (
    kind !== "note" && (slots[index - 1] === kind || slots[index + 1] === kind)
  );
}

function separateNeighbours(
  slots: ScaleKind[],
  pinned: Set<number>,
  rng: Random,
) {
  for (let pass = 0; pass < 25; pass++) {
    let swapped = false;
    for (let index = 1; index < slots.length; index++) {
      if (slots[index] === "note" || slots[index] !== slots[index - 1])
        continue;
      const mover = !pinned.has(index)
        ? index
        : !pinned.has(index - 1)
          ? index - 1
          : -1;
      if (mover < 0) continue;
      const start = rng.int(0, slots.length - 1);
      for (let step = 0; step < slots.length; step++) {
        const other = (start + step) % slots.length;
        if (other === mover || pinned.has(other)) continue;
        [slots[mover], slots[other]] = [slots[other], slots[mover]];
        if (!clashesAt(slots, mover) && !clashesAt(slots, other)) {
          swapped = true;
          break;
        }
        [slots[mover], slots[other]] = [slots[other], slots[mover]];
      }
    }
    if (!swapped) return;
  }
}

export function scaleLayout(count: number): ScaleKind[] {
  const rng = createRandom(SEED);
  const remaining = scaleQuotas(count);
  const slots: (ScaleKind | null)[] = Array(count).fill(null);
  const pinned = new Set<number>();
  if (count >= ZONES_REQUIRED_FROM) {
    const zones = scaleZones(count);
    const free = {
      middle: rng.shuffle(zones.middle),
      last: rng.shuffle(zones.last),
      first: rng.shuffle(zones.first),
    };
    for (const kind of PIN_PRIORITY) {
      const order = [free.middle, free.last, free.first];
      for (const zone of order.slice(0, Math.min(3, remaining[kind]))) {
        const position = zone.pop();
        if (position === undefined) continue;
        slots[position] = kind;
        pinned.add(position);
        remaining[kind]--;
      }
    }
  }
  const pool = rng.shuffle(
    KINDS.flatMap(kind => Array<ScaleKind>(remaining[kind]).fill(kind)),
  );
  const layout = slots.map(slot => slot ?? pool.pop()!);
  if (count >= ZONES_REQUIRED_FROM) separateNeighbours(layout, pinned, rng);
  return layout;
}

function tagsForCard(position: number) {
  const rng = createRandom(
    hashString(`${SOURCE_PREFIX}scale:tags:${position}`),
  );
  if (!rng.chance(TAGGED_SHARE)) return [];
  return rng.sample(SCALE_TAGS, rng.int(1, MOST_TAGS_PER_CARD));
}

function gapBetweenCards(rng: Random) {
  const roll = rng.next();
  if (roll < 0.4) return rng.int(3, 55) * MINUTE;
  if (roll < 0.8) return rng.int(1, 20) * HOUR + rng.int(0, 59) * MINUTE;
  return rng.int(1, 3) * DAY + rng.int(0, 23) * HOUR;
}

export function planScale(count: number): ScaleItem[] {
  const ordinals = new Map<ScaleKind, number>();
  const gaps = createRandom(SEED ^ 0x85ebca6b);
  return scaleLayout(count).map((kind, position) => {
    const ordinal = ordinals.get(kind) ?? 0;
    ordinals.set(kind, ordinal + 1);
    const rng = createRandom(
      hashString(`${SOURCE_PREFIX}scale:${kind}:${ordinal}`),
    );
    return {
      ...scaleContent(kind, ordinal, rng),
      key: `scale-${String(position).padStart(5, "0")}-${kind}`,
      gapMs: position === 0 ? 0 : gapBetweenCards(gaps),
      tags: tagsForCard(position),
    };
  });
}
