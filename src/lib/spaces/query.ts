import type {
  AutomaticSpaceQuery,
  PinnedSpaceDate,
} from "../commands/automaticSpaces";
import type { Block } from "../types";
import { blockText } from "../search/blocks";

export function savedSpaceQuery(text: string): AutomaticSpaceQuery | null {
  try {
    const saved = JSON.parse(text);
    return saved.automatic === true && Array.isArray(saved.query?.blocks)
      ? saved.query
      : null;
  } catch {
    return null;
  }
}

export function remapPinnedDates(
  saved: AutomaticSpaceQuery,
  blocks: Block[],
): PinnedSpaceDate[] {
  const used = new Set<number>();
  const dates: PinnedSpaceDate[] = [];
  for (const date of saved.pinned_dates ?? []) {
    const original = saved.blocks[date.block_index];
    const index = blocks.findIndex(
      (block, index) =>
        !used.has(index) &&
        original &&
        blockText(block) === blockText(original),
    );
    if (index >= 0) {
      dates.push({ ...date, block_index: index });
      used.add(index);
    }
  }
  return dates;
}

export function pinnedDateLabel(date: PinnedSpaceDate): string {
  const format = new Intl.DateTimeFormat(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
  return `${format.format(date.from_ms)} – ${format.format(date.to_ms - 1)}`;
}
