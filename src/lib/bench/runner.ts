import { goto } from "$app/navigation";
import { PUSH_DELAY_MS } from "$lib/components/Shell/search.svelte";
import {
  beforeEachPaint,
  everyFrame,
  frameWhen,
  nextFrame,
  recordFrames,
  sleep,
  summarizeGaps,
} from "./frames";
import { virtualMasonryFor } from "$lib/runes/virtualMasonry.svelte";
import {
  CardWatch,
  detailState,
  isVirtualGrid,
  type DetailState,
} from "./readiness";
import type {
  BenchPlan,
  BenchQuery,
  BenchSurface,
  BenchTarget,
  Mark,
  Sample,
} from "./types";

const DASHBOARD_MS = 15_000;
const DETAIL_MS = 10_000;
const VIDEO_MS = 15_000;

export interface RunOutput {
  samples: Sample[];
  surfaces: Record<string, unknown>[];
  typing: Record<string, unknown>[];
  marks: Mark[];
  errors: string[];
  cards: number;
}

function here() {
  return location.pathname + location.search;
}

function round(ms: number) {
  return Math.round(ms * 10) / 10;
}

function random(seed: number) {
  let state = seed >>> 0;
  return () => {
    state = (state * 1664525 + 1013904223) >>> 0;
    return state / 2 ** 32;
  };
}

export class Runner {
  out: RunOutput = {
    samples: [],
    surfaces: [],
    typing: [],
    marks: [],
    errors: [],
    cards: 0,
  };

  constructor(
    private plan: BenchPlan,
    private watch: CardWatch,
    private progress: (entry: Record<string, unknown>) => void,
  ) {}

  sample(sample: Sample) {
    this.out.samples.push(sample);
  }

  mark(phase: string, extra: Partial<Mark> = {}) {
    const mark = { phase, epochMs: Date.now(), ...extra };
    this.out.marks.push(mark);
    this.progress({ type: "mark", ...mark });
  }

  async dashboard(url = "/") {
    if (here() !== url) await goto(url);
    const at = await frameWhen(
      now => here() === url && this.watch.allReady(now),
      DASHBOARD_MS,
    );
    if (at === null) this.out.errors.push(`dashboard ${url} not ready`);
    return at;
  }

  /**
   * Waits for the progressive mount: until `expected` cards are mounted when the plan
   * knows the count, otherwise until the count stops changing for 5 s.
   */
  async settleMount(maxMs: number, expected?: number) {
    const cards = document.getElementsByClassName("memory-card");
    const started = performance.now();
    if (isVirtualGrid()) {
      // A virtual grid never mounts the whole list: settled once the screen shows.
      await frameWhen(now => this.watch.allReady(now), maxMs);
      await sleep(1000);
      return {
        cards: cards.length,
        ms: Math.round(performance.now() - started),
        virtual: true,
      };
    }
    let count = -1;
    let stableSince = started;
    while (performance.now() - started < maxMs) {
      await sleep(250);
      if (expected && cards.length >= expected * 0.98) {
        count = cards.length;
        break;
      }
      if (cards.length !== count) {
        count = cards.length;
        stableSince = performance.now();
      } else if (!expected && performance.now() - stableSince >= 5000) break;
    }
    return {
      cards: count,
      ms: Math.round(performance.now() - started),
      virtual: false,
    };
  }

  // ---- scrolling -------------------------------------------------------

  scroller(): Element {
    let node = document.querySelector(".memory-card")?.parentElement ?? null;
    while (node && node !== document.body) {
      const style = getComputedStyle(node);
      if (
        /(auto|scroll)/.test(style.overflowY) &&
        node.scrollHeight > node.clientHeight + 4
      )
        return node;
      node = node.parentElement;
    }
    return document.scrollingElement ?? document.documentElement;
  }

  /** Repeated flings: each starts at `flingVelocity` px/s and decays exponentially. */
  scrollOffset(t: number) {
    const {
      flingVelocity: v,
      flingDecayMs: tau,
      flingPeriodMs: period,
    } = this.plan.scroll;
    const perFling = (v / 1000) * tau * (1 - Math.exp(-period / tau));
    const done = Math.floor(t / period);
    const into = t - done * period;
    return done * perFling + (v / 1000) * tau * (1 - Math.exp(-into / tau));
  }

  async openSurface(surface: BenchSurface) {
    if (surface.kind === "dashboard") return this.dashboard("/");
    if (surface.kind === "space") {
      const start = performance.now();
      void goto(`/spaces/${encodeURIComponent(surface.slug ?? "")}`);
      const at = await frameWhen(
        now =>
          location.pathname.startsWith("/spaces/") && this.watch.allReady(now),
        120_000,
      );
      this.sample({
        metric: "space.open",
        ms: at === null ? null : round(at - start),
        phase: "scroll",
        label: surface.label,
        timedOut: at === null,
      });
      return at;
    }
    await this.dashboard("/");
    const typed = await this.type(surface.query ?? "", "/");
    return typed.readyAt;
  }

  async scrollSurface(surface: BenchSurface) {
    const opened = await this.openSurface(surface);
    if (opened === null) {
      this.out.errors.push(`scroll surface ${surface.label} did not open`);
      return;
    }
    const mount = await this.settleMount(
      this.plan.scroll.settleSeconds * 1000,
      surface.expectCards,
    );
    const scroller = this.scroller();
    scroller.scrollTop = 0;
    await sleep(500);
    await nextFrame();
    this.mark("scroll-start", { label: surface.label });
    this.watch.beginSession();
    const stop = recordFrames();
    const start = performance.now();
    let bottomSince: number | null = null;
    let reached = 0;
    let limit = scroller.scrollHeight - scroller.clientHeight;
    let wanted = 0;
    let timedOut = false;
    const stopWriting = beforeEachPaint(now => {
      wanted = Math.min(this.scrollOffset(now - start), limit);
      scroller.scrollTop = wanted;
    });
    await new Promise<void>(resolve => {
      const stopReading = everyFrame(now => {
        limit = scroller.scrollHeight - scroller.clientHeight;
        reached = Math.max(reached, scroller.scrollTop);
        if (this.plan.scroll.track !== false) this.watch.track(now);
        if (wanted >= limit - 1) bottomSince ??= now;
        else bottomSince = null;
        const atBottom = bottomSince !== null && now - bottomSince >= 800;
        timedOut = now - start >= this.plan.scroll.maxSeconds * 1000;
        if (atBottom || timedOut) {
          stopWriting();
          stopReading();
          resolve();
        }
      });
    });
    const gaps = summarizeGaps(stop());
    const { visits, blanks } = this.watch.endSession();
    const late = visits
      .map(visit => visit.readyAfterMs)
      .filter((ms): ms is number => ms !== null)
      .sort((a, b) => a - b);
    const neverReady = visits.filter(visit => visit.readyAfterMs === null);
    const summary = {
      label: surface.label,
      kind: surface.kind,
      cardsMounted: mount.cards,
      virtualGrid: mount.virtual,
      mountSettleMs: mount.ms,
      distancePx: Math.round(reached),
      scrollablePx: Math.round(limit),
      coverage: limit > 0 ? Math.round((reached / limit) * 1000) / 1000 : 1,
      timedOut,
      averagePxPerSecond:
        gaps.durationMs > 0
          ? Math.round(reached / (gaps.durationMs / 1000))
          : 0,
      ...gaps,
      cardsSeen: visits.length,
      blankAfter500: blanks.length,
      blankByType: blanks.reduce<Record<string, number>>((acc, blank) => {
        acc[blank.type] = (acc[blank.type] ?? 0) + 1;
        return acc;
      }, {}),
      blankReasons: blanks.reduce<Record<string, number>>((acc, blank) => {
        acc[blank.reason] = (acc[blank.reason] ?? 0) + 1;
        return acc;
      }, {}),
      neverReadyWhileVisible: neverReady.length,
      readyAfterVisibleP50Ms: late[Math.floor(late.length * 0.5)] ?? null,
      readyAfterVisibleP95Ms: late[Math.floor(late.length * 0.95)] ?? null,
      readyAfterVisibleMaxMs: late.at(-1) ?? null,
    };
    this.out.surfaces.push(summary);
    this.sample({
      metric: "scroll.maxGap",
      ms: gaps.maxGapMs,
      phase: "scroll",
      label: surface.label,
    });
    this.mark("scroll-end", { label: surface.label });
    this.progress({ type: "surface", ...summary, longGapsMs: undefined });
    scroller.scrollTop = 0;
  }

  // ---- search ----------------------------------------------------------

  field(): HTMLInputElement | null {
    const field =
      document.querySelector("input[data-search-input]") ??
      document.querySelector('input[aria-label="Search memories"]');
    return field instanceof HTMLInputElement ? field : null;
  }

  key(input: HTMLInputElement, ch: string) {
    input.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: ch,
        bubbles: true,
        cancelable: true,
      }),
    );
    const before = new InputEvent("beforeinput", {
      inputType: "insertText",
      data: ch,
      bubbles: true,
      cancelable: true,
    });
    if (input.dispatchEvent(before)) {
      const start = input.selectionStart ?? input.value.length;
      const end = input.selectionEnd ?? start;
      input.setRangeText(ch, start, end, "end");
      input.dispatchEvent(
        new InputEvent("input", {
          inputType: "insertText",
          data: ch,
          bubbles: true,
        }),
      );
    }
    input.dispatchEvent(new KeyboardEvent("keyup", { key: ch, bubbles: true }));
  }

  /**
   * Types `text` character by character into the real search field. Results count as
   * shown when the URL has left `base` and every visible card shows its content (or no
   * card is left, the empty state). Latency is measured from the end of the debounce.
   */
  async type(text: string, base: string, seed = 1) {
    const input = this.field();
    if (!input) {
      this.out.errors.push("search field not found");
      return {
        readyAt: null,
        latency: null,
        urlMs: null,
        typingMaxGapMs: null,
        maxKeyGapMs: null,
        intermediateCommits: 0,
        finalUrlUnchanged: false,
        fieldValue: "",
      };
    }
    input.focus();
    if (input.value !== "") {
      input.select();
      input.setRangeText("", 0, input.value.length, "end");
      input.dispatchEvent(
        new InputEvent("input", {
          inputType: "deleteContentBackward",
          bubbles: true,
        }),
      );
      await sleep(PUSH_DELAY_MS + 400);
      if (here() !== base) await this.dashboard(base);
    }
    const rand = random(seed);
    const [low, high] = this.plan.search.keyDelayMs;
    const stop = recordFrames();
    let last = performance.now();
    let maxKeyGapMs = 0;
    let intermediateCommits = 0;
    let seen = here();
    for (const ch of text) {
      await sleep(low + rand() * (high - low));
      if (here() !== seen) {
        intermediateCommits++;
        seen = here();
      }
      const now = performance.now();
      if (ch !== text[0]) maxKeyGapMs = Math.max(maxKeyGapMs, now - last);
      this.key(input, ch);
      last = performance.now();
    }
    const committed = last + PUSH_DELAY_MS;
    // A late key (main thread busy) can let the debounce fire mid-word; only a URL
    // change after the last key is this query's result.
    const atLastKey = here();
    if (atLastKey !== seen) intermediateCommits++;
    const ready = () => {
      let quietFrames = 0;
      return frameWhen(now => {
        if (this.watch.allReady(now)) return true;
        const none =
          document.getElementsByClassName("memory-card").length === 0;
        quietFrames = none ? quietFrames + 1 : 0;
        return quietFrames >= 2;
      }, 10_000);
    };
    // A partial word committed before the last key can still land after it, so the
    // URL must hold for a debounce after the results show; otherwise measure again.
    let current = atLastKey;
    let urlAt: number | null = null;
    let readyAt: number | null = null;
    for (let attempt = 0; attempt < 4; attempt++) {
      const from = current;
      const changed = await frameWhen(
        now =>
          here() !== from ||
          (attempt === 0 && from !== base && now > committed + 1500),
        10_000,
      );
      if (changed === null || here() === from) break;
      if (attempt > 0) intermediateCommits++;
      urlAt = changed;
      current = here();
      readyAt = await ready();
      await sleep(PUSH_DELAY_MS + 300);
      if (here() === current) break;
    }
    const typing = summarizeGaps(stop());
    this.out.typing.push({
      text,
      maxGapMs: typing.maxGapMs,
      pausesOver50: typing.pausesOver50,
    });
    const unchanged = current === atLastKey;
    return {
      readyAt,
      latency:
        readyAt === null || unchanged ? null : round(readyAt - committed),
      urlMs: urlAt === null ? null : round(urlAt - committed),
      typingMaxGapMs: typing.maxGapMs,
      maxKeyGapMs: round(maxKeyGapMs),
      intermediateCommits,
      finalUrlUnchanged: unchanged,
      fieldValue: input.value,
    };
  }

  async search(query: BenchQuery, index: number) {
    const base = query.scope
      ? `/?space=${encodeURIComponent(query.scope)}`
      : "/";
    if ((await this.dashboard(base)) === null) return;
    await sleep(400);
    const result = await this.type(query.text, base, 1000 + index);
    await sleep(300);
    this.sample({
      metric: "search.results",
      ms: result.latency,
      phase: "search",
      label: query.label,
      kind: query.group,
      timedOut: result.latency === null,
      detail: {
        text: query.text,
        urlAfterDebounceMs: result.urlMs,
        cards: document.getElementsByClassName("memory-card").length,
        typingMaxGapMs: result.typingMaxGapMs,
        maxKeyGapMs: result.maxKeyGapMs,
        intermediateCommits: result.intermediateCommits,
        finalUrlUnchanged: result.finalUrlUnchanged,
        url: here(),
      },
    });
    this.field()?.blur();
  }

  // ---- opening ---------------------------------------------------------

  /**
   * Thumbnail and full-content times of the open memory. A video is started (muted) as
   * soon as its metadata is in, as a user pressing play on arrival would: WKWebView does
   * not decode a paused `preload="metadata"` video's first frame, WebKitGTK does. Its
   * full time is the first presented frame (`requestVideoFrameCallback`), or
   * `readyState >= 2` where that API is missing.
   */
  /** `arrived` tells whether the location is the memory being measured. */
  async waitDetail(
    arrived: () => boolean,
    kind: string,
    start: number,
    phase: string,
  ) {
    let thumbAt: number | null = null;
    let state: DetailState = { kind: "none", thumb: false, full: false };
    let frameAt: number | null = null;
    let playAt: number | null = null;
    let video: HTMLVideoElement | null = null;
    const fullAt = await frameWhen(
      now => {
        // A frame that began before the click or key cannot show its result,
        // even when its follow-up check already sees the new page.
        if (now < start || !arrived()) return false;
        state = detailState();
        if (state.thumb) thumbAt ??= now;
        const found = document.querySelector("video[controls]");
        if (found instanceof HTMLVideoElement && found !== video) {
          video = found;
          if ("requestVideoFrameCallback" in found)
            found.requestVideoFrameCallback(time => (frameAt ??= time));
        }
        if (!video) return state.full;
        if (playAt === null && video.readyState >= 1) {
          playAt = now;
          video.muted = true;
          video.play().catch(() => {});
        }
        return "requestVideoFrameCallback" in video
          ? frameAt !== null
          : state.full;
      },
      kind === "video" ? VIDEO_MS : DETAIL_MS,
    );
    (video as HTMLVideoElement | null)?.pause();
    const shownKind = state.kind;
    this.sample({
      metric: `${phase}.thumbnail`,
      ms: thumbAt === null ? null : round(thumbAt - start),
      phase,
      kind: shownKind,
      label: kind,
      timedOut: thumbAt === null,
    });
    const shownAt =
      shownKind === "video" && frameAt !== null ? frameAt : fullAt;
    this.sample({
      metric: `${phase}.full`,
      ms: fullAt === null || shownAt === null ? null : round(shownAt - start),
      phase,
      kind: shownKind,
      label: kind,
      timedOut: fullAt === null,
      detail:
        playAt === null
          ? undefined
          : { playRequestedMs: round(playAt - start) },
    });
    return { fullAt, kind: shownKind };
  }

  async open(target: BenchTarget, phase: string) {
    const selector = `.memory-card[data-memory-id="${CSS.escape(target.id)}"]`;
    let card = document.querySelector(selector);
    if (!card) this.scrollToVirtual(target.id);
    if (!card) {
      await frameWhen(
        () => !!(card = document.querySelector(selector)),
        20_000,
      );
    }
    const path = `/${target.id}`;
    let start: number;
    let via = "click";
    const anchor = card?.querySelector("a[href]");
    if (anchor instanceof HTMLAnchorElement) {
      anchor.scrollIntoView({ block: "center" });
      await frameWhen(now => this.watch.allReady(now), 5_000);
      await sleep(300);
      start = performance.now();
      anchor.click();
    } else {
      via = "goto";
      start = performance.now();
      void goto(path);
    }
    const shown = await this.waitDetail(
      () => location.pathname === path,
      target.kind,
      start,
      phase,
    );
    this.progress({ type: "open", phase, kind: target.kind, via });
    return shown;
  }

  /** In a virtual grid an off-screen card has no element: scroll its slot into view. */
  scrollToVirtual(id: string) {
    for (const card of document.getElementsByClassName("memory-card")) {
      const root = card.parentElement;
      const virtual = root ? virtualMasonryFor(root) : undefined;
      const top = virtual?.topOf(id);
      if (top === undefined || top === null) continue;
      window.scrollTo({ top: Math.max(0, top - innerHeight / 3) });
      return true;
    }
    return false;
  }

  async page(phase: string) {
    const from = location.pathname;
    (document.activeElement as HTMLElement | null)?.blur?.();
    const start = performance.now();
    document.body.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "ArrowRight",
        bubbles: true,
        cancelable: true,
      }),
    );
    // The frame that shows the new location is checked too: waiting for the
    // move first would skip it and read the next frame instead.
    const shown = await this.waitDetail(
      () => location.pathname !== from,
      "paged",
      start,
      phase,
    );
    if (location.pathname === from && shown.fullAt === null)
      this.out.errors.push(`paging from ${from} did not move`);
  }

  async back(base = "/", phase = "back") {
    const buttons = document.querySelectorAll(
      'button[aria-label="Back"], a[aria-label="Back"]',
    );
    const button = [...buttons].find(node => {
      const rect = node.getBoundingClientRect();
      return rect.width > 0 && rect.height > 0;
    });
    const start = performance.now();
    if (button instanceof HTMLElement) button.click();
    else history.back();
    let firstAt: number | null = null;
    const readyAt = await frameWhen(now => {
      if (here() !== base) return false;
      if (firstAt === null && this.watch.anyReady(now)) firstAt = now;
      return this.watch.allReady(now);
    }, DASHBOARD_MS);
    this.sample({
      metric: "dashboard.back",
      ms: readyAt === null ? null : round(readyAt - start),
      phase,
      timedOut: readyAt === null,
      detail: {
        firstCardMs: firstAt === null ? null : round(firstAt - start),
        via: button ? "button" : "history",
        scrollY: Math.round(scrollY),
      },
    });
  }

  // ---- phases ----------------------------------------------------------

  async run() {
    const { phases } = this.plan;
    await this.dashboard("/");
    const mount = await this.settleMount(
      this.plan.scroll.settleSeconds * 1000,
      this.plan.scroll.surfaces.find(surface => surface.kind === "dashboard")
        ?.expectCards,
    );
    this.out.cards = mount.cards;
    this.progress({ type: "mounted", ...mount });
    const steps: [string, () => Promise<void>][] = [
      ["scroll", () => this.scrollPhase()],
      ["search", () => this.searchPhase()],
      ["open", () => this.openPhase()],
      ["cycles", () => this.cyclesPhase()],
    ];
    for (const [name, step] of steps) {
      if (!phases.includes(name as never)) continue;
      this.mark(`${name}-start`);
      try {
        await step();
      } catch (error) {
        this.out.errors.push(`${name}: ${String(error)}`);
      }
      this.mark(`${name}-end`);
    }
  }

  async scrollPhase() {
    for (const surface of this.plan.scroll.surfaces)
      await this.scrollSurface(surface);
  }

  async searchPhase() {
    const queries = this.plan.search.queries;
    for (let i = 0; i < queries.length; i++) await this.search(queries[i], i);
    await this.dashboard("/");
  }

  async openPhase() {
    const { targets, repeats, paging } = this.plan.open;
    for (let round = 0; round < repeats; round++) {
      for (const target of targets) {
        if ((await this.dashboard("/")) === null) continue;
        await sleep(300);
        await this.open(target, "open");
        if (paging) {
          await sleep(300);
          await this.page("paging");
        }
        await sleep(300);
        await this.back("/", "back");
      }
    }
  }

  async cyclesPhase() {
    const { count, settleMs } = this.plan.cycles;
    const targets = this.plan.cycles.targets ?? this.plan.open.targets;
    if (targets.length === 0) return;
    await this.dashboard("/");
    await sleep(settleMs);
    this.mark("cycle", { index: -1 });
    await sleep(settleMs);
    for (let i = 0; i < count; i++) {
      await this.open(targets[i % targets.length], "cycle");
      await sleep(300);
      await this.back("/", "cycle");
      this.mark("cycle", { index: i });
      await sleep(settleMs);
    }
  }
}
