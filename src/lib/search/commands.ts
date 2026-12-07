import type { GlyphName } from "../components/Shell/glyphs";
import { COUNTER_MAKER_ROUTE } from "../components/CounterMaker/model";
import {
  CATALOG,
  MATCH_TIER,
  matchTier,
  rankLabelled,
  searchNeedle,
  settingHref,
  type Labelled,
  type SettingDescriptor,
} from "../settings/catalog";
import { PLACES, SETTINGS_INDEX, type PlaceId } from "../settings/places";
import { savableUrl } from "../links/savableUrl";
import { lastChunk } from "./blocks";

export const GO_TO_LIMIT = 3;
export const GO_TO_MIN_NEEDLE = 2;
export const COMMAND_MARK = ">";

const KEYWORD_MIN_NEEDLE = 4;
const PALETTE_ROWS = 6;
const PALETTE_SPACES = 4;
const PALETTE_MEMORIES = 5;
const GRID_ONLY_ACTIONS: readonly ActionId[] = ["select-all"];
const REST_TOGGLES = ["analyze-on-import", "only-on-wifi", "cloud-ai-tagging"];

export type ActionId =
  | "select-all"
  | "layout-compact"
  | "layout-normal"
  | "layout-wide"
  | "new-note"
  | "new-counter"
  | "add-file"
  | "save-link"
  | "camera"
  | "voice"
  | "sync-now"
  | "open-trash"
  | "open-devices"
  | "open-analysis"
  | "open-backup"
  | "open-about"
  | "open-settings";

export type EntryKind = "place" | "setting" | "space" | "action" | "memory";

export interface Entry {
  id: string;
  kind: EntryKind;
  label: string;
  meta?: string;
  glyph: GlyphName;
  strong: boolean;
  href?: string;
  settingId?: string;
  toggle?: boolean;
  spaceId?: string;
  mark?: string;
  actionId?: ActionId;
  url?: string;
}

export interface SpaceRef {
  id: string;
  slug: string;
  label: string;
  count: number;
  mark: string;
}

export interface MemoryRef {
  id: string;
  title: string;
  kind: string;
}

export interface PaletteSection {
  id: "places" | "spaces" | "actions" | "memories";
  title: string;
  entries: Entry[];
}

export type PaletteMode = "rest" | "results" | "commands";

interface ActionDef extends Labelled {
  id: ActionId;
  glyph: GlyphName;
  href?: string;
  density?: "compact" | "normal" | "wide";
}

function placeAction(
  id: ActionId,
  label: string,
  glyph: GlyphName,
  href: string,
  keywords: string[],
): ActionDef {
  return { id, label, glyph, href, keywords };
}

function placeHrefOf(id: string): string {
  return PLACES.find(place => place.id === id)!.href;
}

export const ACTIONS: readonly ActionDef[] = [
  {
    id: "select-all",
    label: "Select all",
    glyph: "checklist",
    keywords: ["select", "every", "multiple", "bulk"],
  },
  {
    id: "layout-compact",
    label: "Layout Compact",
    glyph: "grid",
    density: "compact",
    keywords: ["density", "view", "dense", "small"],
  },
  {
    id: "layout-normal",
    label: "Layout Normal",
    glyph: "grid",
    density: "normal",
    keywords: ["density", "view", "default"],
  },
  {
    id: "layout-wide",
    label: "Layout Wide",
    glyph: "grid",
    density: "wide",
    keywords: ["density", "view", "large", "big"],
  },
  {
    id: "new-note",
    label: "New note",
    glyph: "pencil",
    keywords: ["write", "add", "text", "compose"],
  },
  {
    id: "new-counter",
    label: "New counter",
    glyph: "counter",
    href: COUNTER_MAKER_ROUTE,
    keywords: ["add", "countdown", "streak", "days since"],
  },
  {
    id: "add-file",
    label: "Add a file",
    glyph: "file",
    keywords: ["attach", "upload", "import", "pdf"],
  },
  {
    id: "save-link",
    label: "Save link",
    glyph: "link",
    keywords: ["url", "web", "page", "address", "bookmark"],
  },
  {
    id: "camera",
    label: "Camera",
    glyph: "camera",
    keywords: ["photo", "picture", "video", "take", "record"],
  },
  {
    id: "voice",
    label: "Voice",
    glyph: "mic",
    keywords: ["record", "audio", "microphone", "dictate"],
  },
  {
    id: "sync-now",
    label: "Sync now",
    glyph: "sync",
    keywords: ["devices", "relay", "refresh"],
  },
  placeAction("open-trash", "Open Trash", "trash", placeHrefOf("trash"), [
    "deleted",
    "restore",
  ]),
  placeAction("open-devices", "Devices", "devices", placeHrefOf("devices"), [
    "sync",
    "network",
    "trusted",
  ]),
  placeAction("open-analysis", "Analysis", "sparkle", placeHrefOf("analysis"), [
    "models",
    "ai",
    "tagging",
  ]),
  placeAction("open-backup", "Backup", "archive", placeHrefOf("backup"), [
    "export",
    "restore",
  ]),
  placeAction("open-about", "About", "info", placeHrefOf("about"), [
    "version",
    "update",
  ]),
  placeAction("open-settings", "Settings", "settings", SETTINGS_INDEX, [
    "preferences",
    "options",
  ]),
];

const PLACE_GLYPHS: Record<PlaceId, GlyphName> = {
  writing: "pencil",
  privacy: "lock",
  display: "scene",
  analysis: "sparkle",
  devices: "devices",
  backup: "archive",
  trash: "trash",
  about: "info",
};

const PLACE_KEYWORDS: Record<string, string[]> = {
  analysis: ["models", "ai", "tagging", "analyze"],
  display: ["layout", "scene", "density", "background"],
  devices: ["sync", "network", "trusted", "linked"],
  backup: ["export", "restore", "archive"],
  trash: ["deleted", "bin", "restore", "removed"],
  about: ["version", "update", "software"],
};

const PLACE_HREFS = new Set(PLACES.map(place => place.href));

const PLACE_LABELS: Record<string, string> = Object.fromEntries(
  PLACES.map(place => [place.id, place.label]),
);

const PLACE_ENTRIES: readonly (Labelled & { entry: Entry })[] = PLACES.map(
  place => ({
    label: place.label,
    keywords: PLACE_KEYWORDS[place.id] ?? [],
    entry: {
      id: `place:${place.id}`,
      kind: "place",
      label: place.label,
      glyph: PLACE_GLYPHS[place.id],
      strong: false,
      href: place.href,
    },
  }),
);

const BLOCK_MARKS = /^(?:[#@-]|(?:type|has|not):)/i;

export function searchTerm(text: string): string {
  const chunk = lastChunk(text);
  return BLOCK_MARKS.test(chunk) ? "" : chunk;
}

export function commandTerm(text: string): string {
  return text.startsWith(COMMAND_MARK)
    ? text.slice(COMMAND_MARK.length).trim()
    : "";
}

export function paletteMode(text: string): PaletteMode {
  if (text.startsWith(COMMAND_MARK)) return "commands";
  return text.trim() ? "results" : "rest";
}

function settingMeta(descriptor: SettingDescriptor): string {
  return PLACE_LABELS[descriptor.place];
}

function settingEntry(descriptor: SettingDescriptor, strong: boolean): Entry {
  return {
    id: `setting:${descriptor.id}`,
    kind: "setting",
    label: descriptor.label,
    meta: settingMeta(descriptor),
    glyph: "settings",
    strong,
    href: settingHref(descriptor),
    settingId: descriptor.id,
    toggle: descriptor.kind === "toggle",
  };
}

function actionEntry(action: ActionDef, strong: boolean): Entry {
  return {
    id: `action:${action.id}`,
    kind: "action",
    label: action.label,
    glyph: action.glyph,
    strong,
    href: action.href,
    actionId: action.id,
  };
}

function saveLinkEntry(url: string): Entry {
  return {
    id: "action:save-link:url",
    kind: "action",
    label: "Save link",
    meta: new URL(url).host,
    glyph: "link",
    strong: true,
    actionId: "save-link",
    url,
  };
}

function typedLink(text: string, links: boolean): Entry[] {
  if (!links || text.startsWith(COMMAND_MARK)) return [];
  const url = savableUrl(text);
  return url ? [saveLinkEntry(url)] : [];
}

function spaceEntry(space: SpaceRef, strong: boolean): Entry {
  return {
    id: `space:${space.id}`,
    kind: "space",
    label: space.label,
    meta: `${space.count} ${space.count === 1 ? "memory" : "memories"}`,
    glyph: "spaces",
    strong,
    spaceId: space.id,
    href: `/spaces/${space.slug}`,
    mark: space.mark,
  };
}

function memoryEntry(memory: MemoryRef): Entry {
  return {
    id: `memory:${memory.id}`,
    kind: "memory",
    label: memory.title,
    meta: memory.kind,
    glyph: "search",
    strong: false,
    href: `/${memory.id}`,
  };
}

interface Candidate {
  entry: Entry;
  tier: number;
  order: number;
}

const KIND_ORDER: Record<EntryKind, number> = {
  place: 0,
  setting: 1,
  space: 2,
  action: 3,
  memory: 4,
};

function tierFor(candidate: Labelled, needle: string): number | null {
  const tier = matchTier(candidate, needle);
  if (tier === MATCH_TIER.keyword && needle.length < KEYWORD_MIN_NEEDLE) {
    return null;
  }
  return tier;
}

function isPlaceTwin(descriptor: SettingDescriptor): boolean {
  return PLACES.some(place => place.label === descriptor.label);
}

function candidatesFor(
  needle: string,
  spaces: readonly SpaceRef[],
  withActions: boolean,
): Candidate[] {
  const found: Candidate[] = [];
  let order = 0;
  function add(source: Labelled, make: (strong: boolean) => Entry) {
    const tier = tierFor(source, needle);
    order += 1;
    if (tier === null) return;
    found.push({
      entry: make(tier === MATCH_TIER.labelPrefix),
      tier,
      order,
    });
  }
  for (const place of PLACE_ENTRIES) {
    add(place, strong => ({ ...place.entry, strong }));
  }
  for (const descriptor of CATALOG) {
    if (isPlaceTwin(descriptor)) continue;
    add(descriptor, strong => settingEntry(descriptor, strong));
  }
  for (const space of spaces) {
    add({ label: space.label, keywords: [] }, strong =>
      spaceEntry(space, strong),
    );
  }
  if (withActions) {
    for (const action of ACTIONS) {
      if (action.href && PLACE_HREFS.has(action.href)) continue;
      add(action, strong => actionEntry(action, strong));
    }
  }
  return found.sort(
    (a, b) =>
      a.tier - b.tier ||
      KIND_ORDER[a.entry.kind] - KIND_ORDER[b.entry.kind] ||
      a.order - b.order,
  );
}

export function goToEntries(
  text: string,
  spaces: readonly SpaceRef[],
  links = true,
): Entry[] {
  if (text.startsWith(COMMAND_MARK)) return [];
  const link = typedLink(text, links);
  if (link.length) return link;
  const needle = searchNeedle(searchTerm(text));
  if (needle.length < GO_TO_MIN_NEEDLE) return [];
  return candidatesFor(needle, spaces, true)
    .slice(0, GO_TO_LIMIT)
    .map(candidate => candidate.entry);
}

export function enterTarget(
  entries: readonly Entry[],
  cursor: number,
): Entry | null {
  if (cursor >= 0) return entries[cursor] ?? null;
  const top = entries[0];
  if (!top || !top.strong || top.kind === "action") return null;
  return top;
}

function placesAndSettings(needle: string, spaces: readonly SpaceRef[]) {
  return candidatesFor(needle, spaces, false)
    .filter(
      candidate =>
        candidate.entry.kind === "place" || candidate.entry.kind === "setting",
    )
    .slice(0, PALETTE_ROWS)
    .map(candidate => candidate.entry);
}

function spacesFor(needle: string, spaces: readonly SpaceRef[]): Entry[] {
  if (!needle)
    return spaces
      .slice(0, PALETTE_SPACES * 2)
      .map(space => spaceEntry(space, false));
  return candidatesFor(needle, spaces, false)
    .filter(candidate => candidate.entry.kind === "space")
    .slice(0, PALETTE_SPACES)
    .map(candidate => candidate.entry);
}

function actionsFor(
  needle: string,
  limit: number,
  available: readonly ActionDef[],
): Entry[] {
  if (!needle) return available.map(action => actionEntry(action, false));
  return rankLabelled(needle, available)
    .filter(action => tierFor(action, needle) !== null)
    .slice(0, limit)
    .map(action =>
      actionEntry(action, matchTier(action, needle) === MATCH_TIER.labelPrefix),
    );
}

function availableActions(
  hasGrid: boolean,
  links: boolean,
): readonly ActionDef[] {
  return ACTIONS.filter(
    action =>
      (hasGrid || !GRID_ONLY_ACTIONS.includes(action.id)) &&
      (links || action.id !== "save-link"),
  );
}

function withoutPlaceActions(entries: Entry[]): Entry[] {
  return entries.filter(entry => !entry.href || !PLACE_HREFS.has(entry.href));
}

function restPlaces(): Entry[] {
  const places = PLACE_ENTRIES.map(place => place.entry);
  const settings = REST_TOGGLES.map(id =>
    CATALOG.find(entry => entry.id === id)!,
  ).map(descriptor => settingEntry(descriptor, false));
  return [...places, ...settings];
}

function section(
  id: PaletteSection["id"],
  title: string,
  entries: Entry[],
): PaletteSection[] {
  return entries.length > 0 ? [{ id, title, entries }] : [];
}

export function paletteSections(input: {
  text: string;
  spaces: readonly SpaceRef[];
  memories: readonly MemoryRef[];
  hasGrid: boolean;
  links?: boolean;
}): PaletteSection[] {
  const { text, spaces, memories, hasGrid, links = true } = input;
  const mode = paletteMode(text);
  const actionList = availableActions(hasGrid, links);
  if (mode === "commands") {
    const term = commandTerm(text);
    const needle = searchNeedle(term);
    const settings =
      needle.length >= GO_TO_MIN_NEEDLE
        ? rankLabelled(term, CATALOG)
            .filter(descriptor => !isPlaceTwin(descriptor))
            .slice(0, PALETTE_ROWS)
            .map(descriptor =>
              settingEntry(
                descriptor,
                matchTier(descriptor, needle) === MATCH_TIER.labelPrefix,
              ),
            )
        : [];
    return [
      ...section(
        "actions",
        "Actions",
        actionsFor(needle, actionList.length, actionList),
      ),
      ...section("places", "Places and settings", settings),
    ];
  }
  const memoryRows = hasGrid
    ? memories.slice(0, PALETTE_MEMORIES).map(memoryEntry)
    : [];
  if (mode === "rest") {
    return [
      ...section("places", "Places and settings", restPlaces()),
      ...section("spaces", "Spaces", spacesFor("", spaces)),
      ...section(
        "actions",
        "Actions",
        withoutPlaceActions(actionsFor("", actionList.length, actionList)),
      ),
      ...section("memories", "Memories", memoryRows),
    ];
  }
  const needle = searchNeedle(searchTerm(text));
  if (!needle) {
    return section("memories", "Memories", memoryRows);
  }
  const actions = [
    ...typedLink(text, links),
    ...withoutPlaceActions(actionsFor(needle, PALETTE_ROWS, actionList)),
  ];
  return [
    ...section(
      "places",
      "Places and settings",
      placesAndSettings(needle, spaces),
    ),
    ...section("spaces", "Spaces", spacesFor(needle, spaces)),
    ...section("actions", "Actions", actions),
    ...section("memories", "Memories", memoryRows),
  ];
}

export function flattenSections(sections: readonly PaletteSection[]): Entry[] {
  return sections.flatMap(entry => entry.entries);
}

export function stepCursor(
  cursor: number,
  step: 1 | -1,
  count: number,
): number {
  if (count === 0) return -1;
  if (cursor < 0) return step === 1 ? 0 : count - 1;
  return (cursor + step + count) % count;
}
