import type { TagPoolEntry } from "../../commands/tagPool";

export type ValueKind = "tag" | "type" | "has";
export type MenuVariant = "start" | ValueKind;

export type RowAction =
  | { type: "start"; text: string }
  | { type: "choose"; kind: ValueKind; value: string; negated: boolean }
  | { type: "toggleExclude" };

export type DropdownRow = {
  id: string;
  mark: string;
  label: string;
  meta: string;
  badge: string | null;
  switchOn: boolean | null;
  action: RowAction;
};

export type DropdownMenu = {
  variant: MenuVariant;
  negated: boolean;
  rows: DropdownRow[];
  note: string | null;
};

export type DropdownContext = {
  variant: MenuVariant;
  typed: string;
  negated: boolean;
};

export type BlockStatus = { index: number; matches: boolean };

export const NO_MEMORIES_WITH_TAG = "No memories with this tag";
export const DEFAULT_TAG_LIMIT = 8;

const NEGATION_PREFIXES = ["not:", "-"];

const VALUE_PREFIXES: { prefix: string; kind: ValueKind }[] = [
  { prefix: "#", kind: "tag" },
  { prefix: "type:", kind: "type" },
  { prefix: "has:", kind: "has" },
];

const TYPE_CHOICES = [
  { value: "note", label: "Note", meta: "", aliases: [] },
  { value: "link", label: "Link", meta: "", aliases: [] },
  { value: "image", label: "Image", meta: "photos", aliases: ["photo"] },
  { value: "video", label: "Video", meta: "", aliases: [] },
  {
    value: "voice",
    label: "Voice",
    meta: "voice and audio",
    aliases: ["audio"],
  },
  {
    value: "file",
    label: "File",
    meta: "files and documents",
    aliases: ["document"],
  },
  { value: "pdf", label: "PDF", meta: "", aliases: [] },
  { value: "counter", label: "Counter", meta: "", aliases: [] },
];

const HAS_CHOICES = [
  { value: "open-tasks", label: "Open tasks", meta: "" },
  { value: "repeat", label: "Repeat", meta: "recurring" },
];

const START_CHOICES: {
  kind: "tag" | "date" | "type";
  mark: string;
  label: string;
  meta: string;
  text: string;
}[] = [
  { kind: "tag", mark: "#", label: "Tag", meta: "#coast", text: "#" },
  { kind: "date", mark: "@", label: "Date", meta: "@2022-03", text: "@" },
  {
    kind: "type",
    mark: "type:",
    label: "Type",
    meta: "type:image",
    text: "type:",
  },
];

export function optionId(index: number): string {
  return `search-dropdown-option-${index}`;
}

export function activeOptionId(
  menu: DropdownMenu,
  cursor: number,
): string | undefined {
  return cursor >= 0 && cursor < menu.rows.length
    ? optionId(cursor)
    : undefined;
}

export function rowAtCursor(
  menu: DropdownMenu,
  cursor: number,
): DropdownRow | null {
  return menu.rows[cursor] ?? null;
}

export function dropdownContext(chunk: string): DropdownContext | null {
  const trimmed = chunk.trimStart();
  const negation = NEGATION_PREFIXES.find(prefix =>
    trimmed.toLowerCase().startsWith(prefix),
  );
  const negated = negation !== undefined;
  const rest = negation ? trimmed.slice(negation.length) : trimmed;
  if (rest === "") return { variant: "start", typed: "", negated };
  const lowered = rest.toLowerCase();
  const match = VALUE_PREFIXES.find(({ prefix }) => lowered.startsWith(prefix));
  if (!match) return null;
  return {
    variant: match.kind,
    typed: rest.slice(match.prefix.length).trimStart(),
    negated,
  };
}

export function toggleExcludeText(chunk: string): string {
  const trimmed = chunk.trimStart();
  const negation = NEGATION_PREFIXES.find(prefix =>
    trimmed.toLowerCase().startsWith(prefix),
  );
  return negation ? trimmed.slice(negation.length) : `-${trimmed}`;
}

export function mergeTagPool(
  pool: TagPoolEntry[],
  typed: string,
  limit: number = DEFAULT_TAG_LIMIT,
): TagPoolEntry[] {
  const needle = typed.replace(/^#/, "").trim().toLowerCase();
  const byKey = new Map<string, TagPoolEntry>();
  for (const entry of pool) {
    const known = byKey.get(entry.key);
    if (!known || (known.added_by === "auto" && entry.added_by === "user")) {
      byKey.set(entry.key, entry);
    }
  }
  const matching = [...byKey.values()].filter(
    entry =>
      entry.name.toLowerCase().startsWith(needle) ||
      entry.key.toLowerCase().startsWith(needle),
  );
  const user = matching.filter(entry => entry.added_by === "user");
  const auto = matching.filter(entry => entry.added_by !== "user");
  return [...user, ...auto].slice(0, limit);
}

export function blockNote(
  variant: MenuVariant,
  status: BlockStatus | null | undefined,
): string | null {
  return variant === "tag" && status?.matches === false
    ? NO_MEMORIES_WITH_TAG
    : null;
}

function excludeRow(negated: boolean): DropdownRow {
  return {
    id: "exclude",
    mark: "−",
    label: "Exclude",
    meta: "leave matching memories out",
    badge: null,
    switchOn: negated,
    action: { type: "toggleExclude" },
  };
}

function startRows(negated: boolean): DropdownRow[] {
  const sign = negated ? "-" : "";
  const kinds: DropdownRow[] = START_CHOICES.map(choice => ({
    id: `start:${choice.kind}`,
    mark: choice.mark,
    label: choice.label,
    meta: choice.meta,
    badge: null,
    switchOn: null,
    action: { type: "start", text: `${sign}${choice.text}` },
  }));
  return [...kinds, excludeRow(negated)];
}

function tagRows(
  pool: TagPoolEntry[],
  typed: string,
  negated: boolean,
  limit: number,
): DropdownRow[] {
  return mergeTagPool(pool, typed, limit).map(entry => ({
    id: `tag:${entry.key}`,
    mark: "#",
    label: entry.name,
    meta: entry.count > 0 ? String(entry.count) : "",
    badge: entry.added_by === "auto" ? "auto" : null,
    switchOn: null,
    action: { type: "choose", kind: "tag", value: entry.name, negated },
  }));
}

function matchesPrefix(needle: string, candidates: string[]): boolean {
  return candidates.some(candidate =>
    candidate.toLowerCase().startsWith(needle),
  );
}

function typeRows(typed: string, negated: boolean): DropdownRow[] {
  const needle = typed.trim().toLowerCase();
  return TYPE_CHOICES.filter(choice =>
    matchesPrefix(needle, [choice.value, choice.label, ...choice.aliases]),
  ).map(choice => ({
    id: `type:${choice.value}`,
    mark: "type:",
    label: choice.label,
    meta: choice.meta,
    badge: null,
    switchOn: null,
    action: { type: "choose", kind: "type", value: choice.value, negated },
  }));
}

function hasRows(typed: string, negated: boolean): DropdownRow[] {
  const needle = typed.trim().toLowerCase();
  return HAS_CHOICES.filter(choice =>
    matchesPrefix(needle, [choice.value, choice.label]),
  ).map(choice => ({
    id: `has:${choice.value}`,
    mark: "has:",
    label: choice.label,
    meta: choice.meta,
    badge: null,
    switchOn: null,
    action: { type: "choose", kind: "has", value: choice.value, negated },
  }));
}

function emptyNote(variant: ValueKind, typed: string): string {
  const shown = typed.trim();
  const noun =
    variant === "tag" ? "tags" : variant === "type" ? "types" : "filters";
  return shown ? `No ${noun} start with “${shown}”` : `No ${noun} yet`;
}

export function buildDropdown(input: {
  chunk: string;
  pool: TagPoolEntry[];
  status?: BlockStatus | null;
  tagLimit?: number;
}): DropdownMenu | null {
  const context = dropdownContext(input.chunk);
  if (!context) return null;
  const { variant, typed, negated } = context;
  if (variant === "start") {
    return { variant, negated, rows: startRows(negated), note: null };
  }
  const choices =
    variant === "tag"
      ? tagRows(input.pool, typed, negated, input.tagLimit ?? DEFAULT_TAG_LIMIT)
      : variant === "type"
        ? typeRows(typed, negated)
        : hasRows(typed, negated);
  const note =
    blockNote(variant, input.status) ??
    (choices.length === 0 ? emptyNote(variant, typed) : null);
  return {
    variant,
    negated,
    rows: [...choices, excludeRow(negated)],
    note,
  };
}
