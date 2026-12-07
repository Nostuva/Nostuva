import { library } from "$lib/library/library.svelte";
import { goto } from "$app/navigation";
import { type as getOsType } from "@tauri-apps/plugin-os";
import { settingAvailable } from "$lib/settings/catalog";
import { page } from "$app/state";
import { tick } from "svelte";
import { error as logError } from "@tauri-apps/plugin-log";
import { getSyncStatus } from "$commands";
import { resolveSearchText, searchMemories } from "$lib/commands/search";
import { semanticSearch } from "$lib/runes/semanticSearch.svelte";
import { listSpaces, type Space } from "$lib/db";
import type { MemoryGrid } from "$lib/runes/memoryGrid.svelte";
import { memoryLayout } from "$lib/runes/memoryLayout.svelte";
import { blocksKey } from "$lib/search/blocks";
import { toggleById } from "$lib/settings/registry";
import { placeHref, SETTINGS_INDEX } from "$lib/settings/places";
import {
  ACTIONS,
  COMMAND_MARK,
  enterTarget,
  flattenSections,
  goToEntries,
  paletteSections,
  stepCursor,
  type ActionId,
  type Entry,
  type MemoryRef,
  type PaletteSection,
  type SpaceRef,
} from "$lib/search/commands";
import type { Memory } from "$lib/types";
import { memoryTypeLabel } from "$lib/utils/memoryTypeLabel";
import { plainTextOfBody } from "$lib/utils/protectedText";
import { getSpaceLabel, spaceGlyph } from "$lib/utils/spaces";
import { syncStore } from "$runes";
import { openPlace } from "../Places/openPlace";
import { captureHost } from "../Shell/captureState.svelte";
import { startNote } from "../Shell/compose";
import { saveLink } from "$lib/links/saveLink";
import { captureIdFor, runsInPlace } from "./capturePlan";
import { composerReady } from "./composerReady";
import { setDensity } from "../Shell/density.svelte";
import { PUSH_DELAY_MS, search } from "../Shell/search.svelte";
import { closePanel } from "../Shell/panelState.svelte";
import type { CaptureId } from "../Shell/types";

export interface PaletteHost {
  spaces: Space[];
  scope: Space | null;
  grid: MemoryGrid;
  startCapture: (id: CaptureId) => void;
  livePush: boolean;
  members: Memory[] | null;
}

const TITLE_LENGTH = 80;
const MEMBER_ROWS = 5;
const LIBRARY_ACTIONS: readonly ActionId[] = [
  "select-all",
  "new-note",
  "add-file",
  "camera",
  "voice",
];

function plainFirstLine(body: string | undefined): string {
  const line = plainTextOfBody(body)
    .replace(/<[^>]*>/g, " ")
    .split("\n")
    .map(part => part.trim())
    .find(Boolean);
  return line ? line.slice(0, TITLE_LENGTH) : "";
}

function memoryRef(memory: {
  id: string;
  type: string;
  title?: string;
  body?: string;
}): MemoryRef {
  return {
    id: memory.id,
    title:
      memory.title?.trim() ||
      plainFirstLine(memory.body) ||
      memoryTypeLabel(memory.type),
    kind: memoryTypeLabel(memory.type),
  };
}

function actionById(entry: Entry) {
  return ACTIONS.find(action => action.id === entry.actionId);
}

class PaletteModel {
  host = $state.raw<PaletteHost | null>(null);
  overlaySpaces = $state.raw<Space[]>([]);
  pendingLibraryAction = $state.raw<ActionId | null>(null);
  returnFocus: HTMLElement | null = null;
  spaceRefs = $derived<SpaceRef[]>(
    (this.host?.spaces ?? this.overlaySpaces).map(space => ({
      id: space.id,
      slug: space.slug,
      label: getSpaceLabel(space),
      count: space.memory_count,
      mark: spaceGlyph(space),
    })),
  );
  memberRefs = $state.raw<MemoryRef[]>([]);
  #memberQuery: { text: string; spaceId: string } | null = null;
  memoryRefs = $derived<MemoryRef[]>(
    !this.host
      ? []
      : this.host.members
        ? this.memberRefs
        : (page.data.memories ?? library.recent(8)).slice(0, 8).map(memoryRef),
  );
  linksAllowed = $derived(!page.url.pathname.startsWith("/vault/"));
  goTo = $derived<Entry[]>(
    search.focused && !search.panel && !search.menuShown && !search.passwordMode
      ? goToEntries(search.text, this.spaceRefs, this.linksAllowed).filter(
          entry => settingAvailable(entry.settingId, getOsType()),
        )
      : [],
  );
  sections = $derived<PaletteSection[]>(
    search.panel && !search.passwordMode
      ? paletteSections({
          text: search.text,
          spaces: this.spaceRefs,
          memories: this.memoryRefs,
          hasGrid: this.host !== null,
          links: this.linksAllowed,
        })
          .map(section => ({
            ...section,
            entries: section.entries.filter(entry =>
              settingAvailable(entry.settingId, getOsType()),
            ),
          }))
          .filter(section => section.entries.length > 0)
      : [],
  );
  nav = $derived<Entry[]>(
    search.panel ? flattenSections(this.sections) : this.goTo,
  );

  followMembers(): (() => void) | undefined {
    this.#memberQuery = null;
    semanticSearch.revision;
    const members = this.host?.members;
    const spaceId = this.host?.scope?.id;
    if (!members || !spaceId || !search.panel) return;
    const text = search.text;
    if (text.startsWith(COMMAND_MARK) || search.passwordMode) return;
    if (!text.trim() || members.length === 0) {
      this.memberRefs = members.slice(0, MEMBER_ROWS).map(memoryRef);
      return;
    }
    let current = true;
    const timer = setTimeout(() => {
      resolveSearchText(text)
        .then(({ blocks, draft }) =>
          blocks.length === 0
            ? { rows: members, searched: false }
            : searchMemories(blocks, undefined, spaceId).then(found => ({
                rows: found.memories,
                searched: !draft.trim(),
              })),
        )
        .then(({ rows, searched }) => {
          if (!current) return;
          this.memberRefs = rows.slice(0, MEMBER_ROWS).map(memoryRef);
          this.#memberQuery = searched ? { text, spaceId } : null;
        })
        .catch(() => logError("Palette memories failed to load"));
    }, PUSH_DELAY_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }

  isOn(entry: Entry): boolean {
    return entry.settingId ? toggleById(entry.settingId).get() : false;
  }

  isCurrent(entry: Entry): boolean {
    const density = actionById(entry)?.density;
    return density !== undefined && density === memoryLayout.current;
  }

  move(step: 1 | -1) {
    search.cursor = stepCursor(search.cursor, step, this.nav.length);
  }

  reset() {
    search.cursor = search.panel ? 0 : -1;
  }

  get holdsPage(): boolean {
    return !this.host?.livePush;
  }

  openPalette() {
    closePanel();
    if (this.holdsPage) {
      this.rememberFocus();
      search.cancelPush();
    }
    if (!this.host) this.loadOverlaySpaces();
    search.openPower();
  }

  togglePalette() {
    if (search.panel) this.closePalette();
    else this.openPalette();
  }

  closePalette() {
    search.closePower();
    if (this.host) return;
    search.text = "";
    this.giveFocusBack();
  }

  stepBack() {
    if (search.passwordMode) {
      search.clearPassword();
      return;
    }
    if (search.editableText) {
      search.text = "";
      this.reset();
      return;
    }
    this.closePalette();
  }

  discardOverlay() {
    if (!search.panel) return;
    search.closePower();
    search.text = "";
    this.returnFocus = null;
  }

  resumeLibraryAction() {
    const id = this.pendingLibraryAction;
    const host = this.host;
    if (!id || !host) return;
    this.pendingLibraryAction = null;
    const ready = id === "new-note" ? composerReady() : tick().then(() => true);
    void ready.then(proceed => {
      if (proceed) this.runLibraryAction(id, host);
    });
  }

  takeFromField(): boolean {
    if (search.passwordMode) return false;
    const chosen = search.cursor >= 0;
    const target = search.panel
      ? (this.nav[search.cursor] ?? null)
      : enterTarget(this.goTo, search.cursor);
    if (!target) return false;
    this.run(target, chosen);
    return true;
  }

  run(entry: Entry, toggles = true) {
    if (search.passwordMode) return;
    if (toggles && entry.toggle && entry.settingId) {
      const setting = toggleById(entry.settingId);
      void setting.set(!setting.get());
      return;
    }
    if (entry.kind === "action") return this.perform(entry);
    this.leaveTo(entry.href!, this.resultQuery(entry));
  }

  private resultQuery(entry: Entry): string {
    if (entry.kind === "space") return search.text;
    if (entry.kind !== "memory") return "";
    if (this.host?.members) {
      return this.#memberQuery?.spaceId === this.host.scope?.id &&
        this.#memberQuery?.text === search.text
        ? search.text
        : "";
    }
    const blocks = page.data.searchBlocks ?? [];
    return blocks.length > 0 && search.fieldKey === blocksKey(blocks)
      ? search.text
      : "";
  }

  openSetting(entry: Entry) {
    this.leaveTo(entry.href!);
  }

  private rememberFocus() {
    const active = document.activeElement;
    this.returnFocus = active instanceof HTMLElement ? active : null;
  }

  private loadOverlaySpaces() {
    listSpaces()
      .then(spaces => {
        this.overlaySpaces = spaces;
      })
      .catch(error => logError(`Palette spaces failed to load: ${error}`));
  }

  private giveFocusBack() {
    const target = this.returnFocus;
    this.returnFocus = null;
    if (!target?.isConnected) return;
    if (target === document.body) search.blur();
    else target.focus({ preventScroll: true });
  }

  private settle() {
    search.cancelPush();
    search.text = "";
    search.closePower();
    search.blur();
  }

  private restoreGrid() {
    if (this.host?.livePush)
      void search.commit("", this.host.scope?.slug ?? null);
  }

  private leaveTo(href: string, query = "") {
    this.returnFocus = null;
    this.settle();
    if (opensSettings(href)) {
      void openPlace(href);
      return;
    }
    const completion = goto(href);
    if (query) void search.rememberAfterOpening(query, href, completion);
  }

  private stayAndDo(work: () => void) {
    this.settle();
    this.restoreGrid();
    this.giveFocusBack();
    work();
  }

  private perform(entry: Entry) {
    const host = this.host;
    const action = actionById(entry);
    if (!action) return;
    if (action.href) return this.leaveTo(action.href);
    if (action.density) {
      const density = action.density;
      return this.stayAndDo(() => setDensity(density));
    }
    if (action.id === "sync-now") return void this.syncNow();
    if (action.id === "save-link") return this.saveLink(entry);
    if (!LIBRARY_ACTIONS.includes(action.id)) return;
    if (host)
      return this.stayAndDo(() => this.runLibraryAction(action.id, host));
    if (runsInPlace(action.id, false))
      return this.stayAndDo(() => this.captureOffLibrary(action.id));
    this.carryToLibrary(action.id);
  }

  private saveLink(entry: Entry) {
    if (page.url.pathname.startsWith("/vault/")) return;
    const url = entry.url;
    const spaceId =
      this.host?.scope?.id ?? page.data.memoryScopeId ?? undefined;
    this.stayAndDo(() => {
      if (url) void saveLink({ url, spaceId });
      else captureHost.start("link");
    });
  }

  private captureOffLibrary(id: ActionId) {
    const capture = captureIdFor(id);
    if (capture) captureHost.start(capture, true);
  }

  private carryToLibrary(id: ActionId) {
    this.returnFocus = null;
    this.settle();
    this.pendingLibraryAction = id;
    void goto("/");
  }

  private runLibraryAction(id: ActionId, host: PaletteHost) {
    switch (id) {
      case "select-all":
        return host.grid.selection.selectAll(host.grid.visualOrder());
      case "new-note":
        return startNote();
      case "add-file":
        return host.startCapture("file");
      case "camera":
        return host.startCapture("photo");
      case "voice":
        return host.startCapture("voice");
    }
  }

  private async syncNow() {
    const status = await getSyncStatus().catch(() => null);
    if (!status || status.state === "stopped") {
      this.leaveTo(placeHref("devices"));
      return;
    }
    this.settle();
    this.restoreGrid();
    this.giveFocusBack();
    await syncStore.syncNow();
  }
}

function opensSettings(href: string): boolean {
  const { pathname } = new URL(href, location.origin);
  return (
    pathname === SETTINGS_INDEX || pathname.startsWith(`${SETTINGS_INDEX}/`)
  );
}

export const palette = new PaletteModel();
