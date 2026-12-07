export type SectionId = "needs" | "activity" | "spaces";

export const LOTUS_METRICS = {
  header: 36,
  need: 64,
  activityRow: 48,
  groupLabel: 26,
  detail: 84,
  quiet: 44,
  allMemories: 50,
  tileRow: 62,
  controls: 56,
  viewRow: 60,
  settingsRow: 56,
  padTop: 4,
  padBottom: 8,
} as const;

export const FIXED_HEIGHT =
  LOTUS_METRICS.padTop +
  LOTUS_METRICS.viewRow +
  LOTUS_METRICS.settingsRow +
  LOTUS_METRICS.padBottom;

export interface SectionPlan {
  id: SectionId;
  header: number;
  items: readonly number[];
  floor: number;
  minimum: number;
  lowest: number;
  holdsFloor?: boolean;
}

export interface Allocation {
  counts: Record<SectionId, number>;
  heights: Record<SectionId, number>;
  truncated: Record<SectionId, boolean>;
  total: number;
}

const EMPTY: Record<SectionId, number> = { needs: 0, activity: 0, spaces: 0 };

function sum(items: readonly number[], count: number): number {
  let total = 0;
  for (let index = 0; index < count; index += 1) total += items[index];
  return total;
}

function heightAt(section: SectionPlan, count: number): number {
  return section.header + sum(section.items, count);
}

function clamp(section: SectionPlan, count: number): number {
  return Math.min(section.items.length, count);
}

function usedHeight(
  sections: readonly SectionPlan[],
  counts: Record<SectionId, number>,
): number {
  return sections.reduce(
    (total, section) => total + heightAt(section, counts[section.id]),
    0,
  );
}

function cutDown(
  sections: readonly SectionPlan[],
  order: readonly SectionPlan[],
  counts: Record<SectionId, number>,
  budget: number,
  target: (section: SectionPlan) => number,
) {
  for (const section of order) {
    const stop = clamp(section, target(section));
    while (counts[section.id] > stop && usedHeight(sections, counts) > budget)
      counts[section.id] -= 1;
  }
}

function pickNext(
  sections: readonly SectionPlan[],
  counts: Record<SectionId, number>,
  room: number,
): SectionPlan | null {
  let best: SectionPlan | null = null;
  for (const section of sections) {
    const count = counts[section.id];
    if (count >= section.items.length) continue;
    if (section.items[count] > room) continue;
    if (!best || heightAt(section, count) < heightAt(best, counts[best.id]))
      best = section;
  }
  return best;
}

function result(
  sections: readonly SectionPlan[],
  counts: Record<SectionId, number>,
): Allocation {
  const heights = { ...EMPTY };
  const truncated = { needs: false, activity: false, spaces: false };
  let total = 0;
  for (const section of sections) {
    heights[section.id] = heightAt(section, counts[section.id]);
    truncated[section.id] = counts[section.id] < section.items.length;
    total += heights[section.id];
  }
  return { counts, heights, truncated, total };
}

export function allocateSections(
  budget: number,
  sections: readonly SectionPlan[],
): Allocation {
  const everything = { ...EMPTY };
  for (const section of sections) everything[section.id] = section.items.length;
  if (usedHeight(sections, everything) <= budget)
    return result(sections, everything);

  const counts = { ...EMPTY };
  for (const section of sections)
    counts[section.id] = clamp(section, section.floor);

  const yielding = sections.filter(section => !section.holdsFloor).reverse();
  const holders = sections.filter(section => section.holdsFloor);
  cutDown(sections, yielding, counts, budget, section => section.minimum);
  cutDown(sections, holders, counts, budget, section => section.minimum);
  cutDown(sections, yielding, counts, budget, section => section.lowest);

  let used = usedHeight(sections, counts);
  for (;;) {
    const next = pickNext(sections, counts, budget - used);
    if (!next) break;
    used += next.items[counts[next.id]];
    counts[next.id] += 1;
  }
  return result(sections, counts);
}

export function extendedBody(
  budget: number,
  sections: readonly SectionPlan[],
): number {
  const headers = sections.reduce(
    (total, section) => total + section.header,
    0,
  );
  return Math.max(0, budget - headers);
}

export function panelBudget(limit: number): number {
  return Math.max(0, limit - FIXED_HEIGHT);
}

export function sectionBodies(
  budget: number,
  sections: readonly SectionPlan[],
  extended: SectionId | null,
): Record<SectionId, number> {
  const bodies = { ...EMPTY };
  if (extended && sections.some(section => section.id === extended)) {
    for (const section of sections)
      bodies[section.id] =
        section.id === extended ? extendedBody(budget, sections) : 0;
    return bodies;
  }
  const allocation = allocateSections(budget, sections);
  for (const section of sections)
    bodies[section.id] = allocation.heights[section.id] - section.header;
  return bodies;
}

export function metricVars(): string {
  const m = LOTUS_METRICS;
  return [
    `--lotus-header:${m.header}px`,
    `--lotus-need:${m.need}px`,
    `--lotus-activity:${m.activityRow}px`,
    `--lotus-group:${m.groupLabel}px`,
    `--lotus-detail:${m.detail}px`,
    `--lotus-quiet:${m.quiet}px`,
    `--lotus-all:${m.allMemories}px`,
    `--lotus-controls:${m.controls}px`,
    `--lotus-view:${m.viewRow}px`,
    `--lotus-settings:${m.settingsRow}px`,
    `--lotus-pad-top:${m.padTop}px`,
    `--lotus-pad-bottom:${m.padBottom}px`,
  ].join(";");
}
