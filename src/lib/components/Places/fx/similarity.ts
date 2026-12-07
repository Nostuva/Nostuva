import { findSimilar } from "$lib/commands/signals";
import type { FieldItem } from "$lib/components/Field/types";

const GROUPS = 4;
const REACH = 120;

export interface Grouping {
  group: Map<string, number>;
  index: Map<string, number>;
}

export async function groupBySimilarity(
  items: readonly FieldItem[],
): Promise<Grouping | null> {
  const seeds: FieldItem[] = [];
  for (let group = 0; group < GROUPS; group++) {
    const seed = items.find(
      item => item.group === group && item.memory.type === "image",
    );
    if (seed) seeds.push(seed);
  }
  if (seeds.length < 2) return null;
  const lists = await Promise.all(
    seeds.map(seed =>
      findSimilar(seed.id, REACH)
        .then(found => new Map(found.map(hit => [hit.memory_id, hit.score])))
        .catch(() => new Map<string, number>()),
    ),
  );
  if (lists.every(list => list.size === 0)) return null;

  const group = new Map<string, number>();
  const taken = new Array<number>(GROUPS).fill(0);
  const index = new Map<string, number>();
  for (const item of items) {
    const seedAt = seeds.findIndex(seed => seed.id === item.id);
    let best = seedAt >= 0 ? seedAt : -1;
    if (best < 0) {
      let top = 0;
      lists.forEach((list, at) => {
        const score = list.get(item.id) ?? 0;
        if (score > top) {
          top = score;
          best = at;
        }
      });
    }
    const chosen = best >= 0 ? best : Math.min(item.group, seeds.length - 1);
    group.set(item.id, chosen);
    index.set(item.id, taken[chosen]++);
  }
  return { group, index };
}
