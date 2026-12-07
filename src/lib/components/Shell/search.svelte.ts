import { goto } from "$app/navigation";
import { page } from "$app/state";
import {
  parseSearchText,
  prepareSearchText,
  resolveSearchText,
  type ResolvedSearchText,
} from "$lib/commands/search";
import {
  adoptText,
  blockText,
  blocksKey,
  blocksText,
  composeText,
  dropBlock,
  omitPendingPasswordPrefix,
  passwordDraftFrom,
  settleParsed,
  splitTyped,
} from "$lib/search/blocks";
import { COMMAND_MARK } from "$lib/search/commands";
import { listTagPool, type TagPoolEntry } from "$lib/commands/tagPool";
import { buildSearchUrl } from "$lib/utils/searchUrl";
import { passwordMask } from "$lib/utils/passwordInput";
import { warn } from "@tauri-apps/plugin-log";
import type { Block, BlockReading, ParsedSearchText } from "$lib/types";
import { readRecents, rememberRecentSearch } from "./recentStore";

export const PUSH_DELAY_MS = 180;
// Long enough that fast typing prepares nothing mid-word, short enough that
// the embedding is ready before the push.
const PREPARE_DELAY_MS = 80;
const UNREAD_KEY_MARK = "\u0000unread:";
const POOL_LIMIT = 24;

function firstError(parsed: ParsedSearchText): string | null {
  return parsed.blocks.find(item => item.error)?.error ?? null;
}

function locationOf(url: { pathname: string; search: string }): string {
  return url.pathname + url.search;
}

export class SearchModel {
  constructor(
    public readonly local = false,
    private readonly privatePool?: (prefix: string) => TagPoolEntry[],
    public readonly acceptsPasswords = !local,
  ) {}

  get sealed() {
    return this.privatePool !== undefined;
  }
  committed = $state.raw<Block[]>([]);
  chunk = $state("");
  #passwordDraft = $state("");
  querySelected = $state(false);
  selected = $state<number | null>(null);
  opened = $state<number | null>(null);
  invalid = $state<string | null>(null);
  blocks = $state.raw<Block[]>([]);
  draft = $state("");
  focused = $state(false);
  power = $state(false);
  cursor = $state(-1);
  recents = $state<string[]>([]);
  menuCursor = $state(-1);
  menuShown = $state(false);
  dismissed = $state<string | null>(null);
  openedTyped = $state<string | null>(null);
  pool = $state.raw<TagPoolEntry[]>([]);
  readings = $state.raw<Record<string, BlockReading>>({});
  input: HTMLInputElement | null = null;
  #poolTicket = 0;
  #readingTicket = 0;
  #recentsTicket = 0;
  #pushTimer: ReturnType<typeof setTimeout> | undefined;
  #prepareTimer: ReturnType<typeof setTimeout> | undefined;
  #pushedKeys: string[] = [];
  #resolving = 0;
  #blocksSource = "";
  #handoff: string | null = null;
  #carry: { start: number; end: number } | null = null;
  get commands() {
    return !this.local && this.text.startsWith(COMMAND_MARK);
  }
  get passwordMode() {
    return this.#passwordDraft !== "";
  }
  get passwordDraft() {
    return this.#passwordDraft;
  }
  panel = $derived(
    this.power ||
      (this.commands &&
        this.focused &&
        this.dismissed !== `commands:${this.text}`),
  );
  expanded = $derived(
    this.passwordMode || this.editableText.length > 0 || this.power,
  );

  get editableText(): string {
    return composeText(this.committed, this.chunk);
  }

  get text(): string {
    return composeText(
      this.committed,
      this.acceptsPasswords
        ? omitPendingPasswordPrefix(this.chunk)
        : this.chunk,
    );
  }

  get inputText(): string {
    return this.passwordMode
      ? passwordMask(this.passwordDraft)
      : this.querySelected
        ? this.editableText
        : this.chunk;
  }

  writeInput(value: string) {
    if (this.querySelected) this.committed = [];
    if (!this.#writePassword(value)) this.chunk = value;
    this.invalid = null;
    this.dismissed = null;
    this.deselect();
  }

  set text(value: string) {
    if (!value || !this.#writePassword(value)) {
      this.clearPassword();
      const next = adoptText(this.committed, value);
      this.committed = next.committed;
      this.chunk = next.chunk;
    }
    this.invalid = null;
    this.deselect();
  }

  #writePassword(value: string): boolean {
    if (!this.acceptsPasswords) return false;
    const draft = passwordDraftFrom(value);
    if (!draft && !this.passwordMode) return false;
    this.cancelPush();
    this.#resolving++;
    this.#passwordDraft = draft;
    this.chunk = "";
    return true;
  }

  clearPassword(draft = this.passwordDraft): boolean {
    if (!draft || draft !== this.passwordDraft) return false;
    this.#passwordDraft = "";
    return true;
  }

  dismissPassword(draft?: string) {
    if (this.clearPassword(draft) && page.url.pathname === "/")
      void this.commit(this.text, page.url.searchParams.get("space"));
  }

  async loadRecents() {
    if (this.local || this.sealed || page.url.pathname.startsWith("/vault/"))
      return;
    const ticket = ++this.#recentsTicket;
    const recents = await readRecents();
    if (ticket === this.#recentsTicket) this.recents = recents;
  }

  async #read(text: string): Promise<ResolvedSearchText | null> {
    if (this.acceptsPasswords && passwordDraftFrom(text)) return null;
    if (!this.local && text.startsWith(COMMAND_MARK))
      return { blocks: [], draft: "" };
    try {
      return await resolveSearchText(text);
    } catch {
      if (!this.sealed) void warn("Failed to read the search text");
      return null;
    }
  }

  async resolve(text: string): Promise<Block[] | null> {
    const ticket = ++this.#resolving;
    const resolved = await this.#read(text);
    if (!resolved || ticket !== this.#resolving) return null;
    this.blocks = resolved.blocks;
    this.draft = resolved.draft;
    this.#blocksSource = text;
    return resolved.blocks;
  }

  get fieldKey(): string | null {
    return this.#blocksSource === this.text ? blocksKey(this.blocks) : null;
  }

  get typedKey(): string {
    if (this.passwordMode || this.commands) return blocksKey(this.blocks);
    if (this.text.trim() === "") return "";
    return this.fieldKey ?? `${UNREAD_KEY_MARK}${this.text}`;
  }

  showBlocks(blocks: Block[]) {
    this.#resolving++;
    this.clearPassword();
    this.blocks = blocks;
    this.draft = "";
    this.committed = blocks;
    this.chunk = "";
    this.invalid = null;
    this.deselect();
    this.#blocksSource = this.text;
  }

  selectBlock(index: number | null) {
    this.selected = index;
    if (this.opened !== null && this.opened !== index) this.opened = null;
  }

  openBlock(index: number) {
    this.selected = index;
    this.opened = index;
    this.openedTyped = null;
    this.menuCursor = -1;
  }

  deselect() {
    this.querySelected = false;
    this.selected = null;
    this.opened = null;
    this.openedTyped = null;
  }

  async loadPool(prefix: string) {
    const ticket = ++this.#poolTicket;
    try {
      const pool = this.privatePool
        ? this.privatePool(prefix).slice(0, POOL_LIMIT)
        : await listTagPool(prefix, POOL_LIMIT);
      if (ticket === this.#poolTicket) this.pool = pool;
    } catch (error) {
      if (!this.sealed)
        void warn(`Failed to list the tag pool: ${String(error)}`);
    }
  }

  async readCommitted() {
    const dates = this.committed.filter(block => block.kind === "date");
    const ticket = ++this.#readingTicket;
    if (dates.length === 0) {
      this.readings = {};
      return;
    }
    const parsed = await this.#parseTyped(blocksText(dates));
    if (!parsed || ticket !== this.#readingTicket) return;
    this.readings = Object.fromEntries(
      parsed.blocks.map(item => [blockText(item.block), item.reading]),
    );
  }

  async replaceBlock(
    index: number,
    text: string,
    scopeSlug: string | null,
    keepOpen = false,
  ): Promise<boolean> {
    if (this.passwordMode) return false;
    this.cancelPush();
    const parsed = await this.#parseTyped(text);
    if (this.passwordMode) return false;
    const item = parsed?.blocks[0];
    if (!parsed || !item || parsed.blocks.length !== 1 || item.error) {
      this.invalid = item?.error ?? null;
      return false;
    }
    this.committed = this.committed.map((block, position) =>
      position === index ? item.block : block,
    );
    this.invalid = null;
    if (keepOpen) this.openBlock(index);
    else this.deselect();
    await this.commit(this.text, scopeSlug);
    return true;
  }

  pullBackToChunk(index: number) {
    if (this.passwordMode) return;
    const block = this.committed[index];
    if (!block) return;
    this.committed = dropBlock(this.committed, index);
    this.chunk = blockText(block);
    this.invalid = null;
    this.deselect();
  }

  async #parseTyped(typed: string): Promise<ParsedSearchText | null> {
    if (this.acceptsPasswords && passwordDraftFrom(typed)) return null;
    try {
      return await parseSearchText(typed);
    } catch {
      if (!this.sealed) void warn("Failed to read the typed chunk");
      return null;
    }
  }

  #absorb(parsed: ParsedSearchText, open: string): boolean {
    const { accepted, remainder } = settleParsed(parsed);
    this.committed = [...this.committed, ...accepted];
    this.chunk = [remainder, open].filter(Boolean).join(", ");
    this.invalid = firstError(parsed);
    this.deselect();
    return accepted.length > 0;
  }

  async promote(scopeSlug: string | null): Promise<boolean> {
    if (this.passwordMode) return false;
    this.cancelPush();
    const typed = this.chunk;
    if (typed.trim() === "") return false;
    const parsed = await this.#parseTyped(typed);
    if (!parsed || this.chunk !== typed) return false;
    if (settleParsed(parsed).accepted.length === 0) {
      this.invalid = firstError(parsed);
      return false;
    }
    this.#absorb(parsed, "");
    await this.commit(this.text, scopeSlug);
    return true;
  }

  async splitTyped(scopeSlug: string | null): Promise<boolean> {
    if (this.passwordMode) return false;
    this.cancelPush();
    const typed = this.chunk;
    const { completed, open } = splitTyped(typed);
    if (completed === "") {
      this.chunk = open;
      return false;
    }
    const parsed = await this.#parseTyped(completed);
    if (!parsed || this.chunk !== typed) return false;
    if (settleParsed(parsed).accepted.length === 0) {
      this.invalid = firstError(parsed);
      return false;
    }
    this.#absorb(parsed, open);
    await this.commit(this.text, scopeSlug);
    return true;
  }

  async removeBlock(index: number, scopeSlug: string | null) {
    if (this.passwordMode) return;
    this.committed = dropBlock(this.committed, index);
    this.deselect();
    await this.commit(this.text, scopeSlug);
  }

  async load(text: string, scopeSlug: string | null) {
    if (this.passwordMode) return;
    const blocks = await this.resolve(text);
    if (!blocks) return;
    this.committed = blocks;
    this.chunk = this.draft;
    this.invalid = null;
    this.deselect();
    await this.commit(this.text, scopeSlug);
  }

  async hrefFor(scopeSlug: string | null = null): Promise<string | null> {
    if (this.sealed || this.passwordMode) return null;
    const resolved = await this.#read(this.text);
    return resolved ? buildSearchUrl(resolved.blocks, scopeSlug) : null;
  }

  async rememberAfterOpening(
    query: string,
    href: string,
    completion: Promise<void>,
  ) {
    if (
      this.local ||
      this.sealed ||
      this.passwordMode ||
      !query.trim() ||
      passwordDraftFrom(query) ||
      query.trimStart().startsWith(COMMAND_MARK) ||
      page.url.pathname.startsWith("/vault/")
    )
      return;
    const expected = new URL(href, page.url.href);
    if (expected.origin !== page.url.origin) return;
    try {
      await completion;
    } catch {
      return;
    }
    if (
      locationOf(page.url) !== locationOf(expected) ||
      page.status !== 200 ||
      (page.route.id !== "/[id]" && page.route.id !== "/spaces/[slug]")
    )
      return;
    const resolved = await this.#read(query);
    if (!resolved || resolved.draft.trim()) return;
    const ticket = ++this.#recentsTicket;
    const recents = await rememberRecentSearch(blocksText(resolved.blocks));
    if (ticket === this.#recentsTicket) this.recents = recents;
  }

  async commit(text: string, scopeSlug: string | null) {
    this.cancelPush();
    if (this.sealed || this.passwordMode) return;
    const blocks = await this.resolve(text);
    if (!blocks) return;
    if (this.local || this.passwordMode) return;
    const key = blocksKey(blocks);
    const current = blocksKey(page.data.searchBlocks ?? []);
    if (key === current && page.url.pathname === "/") return;
    this.#pushedKeys.push(key);
    const refining = current !== "" && key !== "" && page.url.pathname === "/";
    const href = buildSearchUrl(blocks, scopeSlug);
    this.#handoff =
      this.focused && this.input && page.url.pathname !== "/" ? href : null;
    void goto(href, { replaceState: refining, reset: false });
  }

  get carrying(): boolean {
    return this.#carry !== null;
  }

  carryFocus() {
    const node = this.input;
    if (!node || document.activeElement !== node) return;
    this.#carry = {
      start: node.selectionStart ?? node.value.length,
      end: node.selectionEnd ?? node.value.length,
    };
  }

  settleCarry() {
    this.#carry = null;
  }

  claimHandoff(node: HTMLInputElement) {
    if (this.#carry) {
      const { start, end } = this.#carry;
      this.#carry = null;
      node.focus({ preventScroll: true });
      node.setSelectionRange(start, end);
      return;
    }
    const target = this.#handoff;
    this.#handoff = null;
    if (
      !target ||
      locationOf(new URL(target, page.url.origin)) !== locationOf(page.url)
    )
      return;
    node.focus({ preventScroll: true });
    node.setSelectionRange(node.value.length, node.value.length);
    const slug = page.url.searchParams.get("space");
    void this.commit(this.text, slug);
  }

  schedulePush(text: string, scopeSlug: string | null) {
    this.cancelPush();
    if (
      this.passwordMode ||
      (this.acceptsPasswords &&
        omitPendingPasswordPrefix(this.chunk) !== this.chunk)
    )
      return;
    this.#prepare(text);
    this.#pushTimer = setTimeout(
      () => this.commit(text, scopeSlug),
      PUSH_DELAY_MS,
    );
  }

  #prepare(text: string) {
    if (
      this.local ||
      this.sealed ||
      !text.trim() ||
      passwordDraftFrom(text) ||
      text.trimStart().startsWith(COMMAND_MARK) ||
      page.url.pathname.startsWith("/vault/")
    )
      return;
    this.#prepareTimer = setTimeout(
      () => prepareSearchText(text),
      PREPARE_DELAY_MS,
    );
  }

  cancelPush() {
    clearTimeout(this.#prepareTimer);
    clearTimeout(this.#pushTimer);
  }

  absorbEcho(key: string): boolean {
    const echoed = this.#pushedKeys.indexOf(key);
    if (echoed === -1) {
      this.#pushedKeys.length = 0;
      return false;
    }
    this.#pushedKeys.splice(0, echoed + 1);
    return true;
  }

  openPower(commands = false) {
    if (this.local) return;
    this.power = true;
    this.cursor = 0;
    if (commands && !this.commands) this.text = COMMAND_MARK;
    this.focus();
  }

  closePower() {
    this.power = false;
    this.cursor = -1;
    if (this.commands) this.dismissed = `commands:${this.text}`;
  }

  focusAndSelect() {
    if (this.passwordMode) {
      this.focus();
      this.input?.select();
      return;
    }
    const text = this.editableText;
    this.deselect();
    this.querySelected = true;
    this.dismissed = null;
    this.focus();
    if (!this.input) return;
    this.input.value = text;
    this.input.select();
  }

  focus() {
    this.input?.focus();
  }

  blur() {
    this.deselect();
    this.input?.blur();
  }
}

export const search = new SearchModel();
