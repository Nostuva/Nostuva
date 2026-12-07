export type OptionsKind =
  "none" | "text" | "pen" | "highlight" | "box" | "stroke";

export interface RowInputs {
  width: number;
  options: OptionsKind;
  typeChips: boolean;
  selectionActions?: boolean;
  hasBack: boolean;
  hasPin: boolean;
  hasInfo: boolean;
  hasVersion: boolean;
}

export interface RowPlan {
  zoom: "full" | "percent";
  page: "field" | "chip";
  version: "segmented" | "icon";
  fold: "none" | "chips" | "style";
  more: "none" | "ending" | "all";
  options: "inline" | "swapped" | "whole";
  anchored: boolean;
  chipsWithSelection: boolean;
}

export const ROW = {
  button: 36,
  gap: 4,
  padding: 24,
  pageField: 116,
  pageChip: 64,
  zoomFull: 132,
  zoomPercent: 60,
  tools: 144,
  history: 76,
  versionSegmented: 164,
  typeChips: 144,
  colour: 36,
  number: 58,
  textButton: 58,
  menuButton: 48,
} as const;

const OPTION_WIDTH: Record<Exclude<OptionsKind, "none">, number> = {
  text: ROW.colour + ROW.number + 4,
  pen: ROW.colour + 2 * ROW.number + 8,
  highlight: ROW.colour,
  box: 2 * ROW.colour + 2 * ROW.number + 12,
  stroke: ROW.colour + 2 * ROW.number + ROW.textButton + 12,
};

const SELECTION_ACTIONS = 2 * ROW.button + 8;

export function optionsWidth(
  options: OptionsKind,
  typeChips: boolean,
  selectionActions = false,
  fold: RowPlan["fold"] = "none",
  more: RowPlan["more"] = "none",
): number {
  if (options === "none") return 0;
  const actions = !selectionActions
    ? 0
    : more === "all"
      ? ROW.button
      : SELECTION_ACTIONS;
  if (fold === "style") return ROW.textButton + (actions ? actions + 4 : 0);
  const chips = !typeChips
    ? 0
    : fold === "chips"
      ? ROW.menuButton + 4
      : ROW.typeChips + 16;
  return OPTION_WIDTH[options] + chips + actions;
}

const TIERS: Partial<RowPlan>[] = [
  {},
  { zoom: "percent" },
  { page: "chip" },
  { version: "icon" },
  { fold: "chips" },
  { fold: "style" },
  { more: "ending" },
  { more: "all" },
  { options: "swapped" },
  { options: "whole" },
];

const FULL: RowPlan = {
  zoom: "full",
  page: "field",
  version: "segmented",
  fold: "none",
  more: "none",
  options: "inline",
  anchored: false,
  chipsWithSelection: false,
};

const UNFOLDED_TIERS = 4;
const CHIPS_TIER = 5;
const STYLE_TIER = 6;
const ENDING_TIER = 7;
const ALL_TIER = 8;

function widestShapeOptions(
  typeChips: boolean,
  selectionActions: boolean,
  fold: RowPlan["fold"] = "none",
  more: RowPlan["more"] = "none",
) {
  return Math.max(
    optionsWidth("box", typeChips, selectionActions, fold, more),
    optionsWidth("stroke", typeChips, selectionActions, fold, more),
  );
}

const WORST_OPTIONS = widestShapeOptions(true, true);
const WORST_WITHOUT_CHIPS_BESIDE_SELECTION = Math.max(
  widestShapeOptions(true, false),
  widestShapeOptions(false, true),
);
const WORST_CHIPS_FOLDED = widestShapeOptions(true, true, "chips");
const WORST_STYLE_FOLDED = widestShapeOptions(true, true, "style");
const WORST_MORE_ALL = widestShapeOptions(true, true, "style", "all");

export function rowWidth(
  plan: RowPlan,
  input: RowInputs,
  reserved?: { options: number; version: boolean },
): number {
  const optionsW =
    reserved?.options ??
    optionsWidth(
      input.options,
      input.typeChips,
      input.selectionActions,
      plan.fold,
      plan.more,
    );
  const hasVersion = reserved ? reserved.version : input.hasVersion;
  const groups: number[] = [];
  if (plan.options === "whole") {
    groups.push(ROW.button, optionsW, ROW.history);
  } else {
    if (input.hasBack) groups.push(ROW.button);
    groups.push(plan.page === "field" ? ROW.pageField : ROW.pageChip);
    groups.push(plan.zoom === "full" ? ROW.zoomFull : ROW.zoomPercent);
    if (plan.options === "swapped" && optionsW > 0)
      groups.push(ROW.button + optionsW);
    else groups.push(ROW.tools);
    if (plan.options === "inline" && optionsW > 0) groups.push(optionsW);
    groups.push(ROW.history);
    if (hasVersion && plan.more !== "all")
      groups.push(
        plan.version === "segmented" ? ROW.versionSegmented : ROW.button,
      );
    groups.push(ROW.button);
    if (plan.more === "none") {
      if (input.hasPin) groups.push(ROW.button);
      if (input.hasInfo) groups.push(ROW.button);
    }
  }
  const inner = groups.reduce((sum, width) => sum + width, 0);
  return inner + ROW.gap * (groups.length - 1) + ROW.padding;
}

function tiersUpTo(count: number): Partial<RowPlan> {
  return Object.assign({}, ...TIERS.slice(0, count));
}

function anchoredPlan(
  input: RowInputs,
  options: number,
  tiers: Partial<RowPlan>[],
  chipsWithSelection: boolean,
): RowPlan | null {
  let plan = FULL;
  for (const tier of tiers) {
    plan = { ...plan, ...tier };
    const needed = rowWidth(plan, input, { options, version: true });
    if (needed > input.width) continue;
    return { ...plan, anchored: true, chipsWithSelection };
  }
  return null;
}

export function planRow(input: RowInputs): RowPlan {
  const unfolded = TIERS.slice(0, UNFOLDED_TIERS);
  const anchored =
    anchoredPlan(input, WORST_OPTIONS, unfolded, true) ??
    anchoredPlan(
      input,
      WORST_WITHOUT_CHIPS_BESIDE_SELECTION,
      unfolded,
      false,
    ) ??
    anchoredPlan(input, WORST_CHIPS_FOLDED, [tiersUpTo(CHIPS_TIER)], true) ??
    anchoredPlan(input, WORST_STYLE_FOLDED, [tiersUpTo(STYLE_TIER)], true) ??
    anchoredPlan(input, WORST_STYLE_FOLDED, [tiersUpTo(ENDING_TIER)], true) ??
    anchoredPlan(input, WORST_MORE_ALL, [tiersUpTo(ALL_TIER)], true);
  if (anchored) return anchored;
  let plan = FULL;
  for (const tier of TIERS) {
    plan = { ...plan, ...tier };
    if (rowWidth(plan, input) <= input.width) return plan;
  }
  return plan;
}
