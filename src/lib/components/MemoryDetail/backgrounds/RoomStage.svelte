<script lang="ts">
  import { memoryStore } from "$lib/memoryStore";
  import { keepStill, stillDecoding } from "$lib/scene/stillCache";
  import { ROUTE_SETTLED } from "$lib/utils/pagerSwipe";
  import { onMount, tick as nextTick, untrack } from "svelte";
  import { afterPaint } from "$lib/utils/afterPaint";
  import { motion as motionPrefs } from "$lib/motion/prefs.svelte";
  import { sceneSettings } from "$lib/scene/sceneSettings.svelte";
  import {
    clearStage,
    publishBox,
    publishFraming,
    publishPhase,
    publishVeil,
  } from "$lib/scene/stage.svelte";
  import {
    roomFramingClearOfChip,
    type Framing,
    type TopChip,
  } from "$lib/scene/room/framing";
  import {
    FPS,
    RoomClock,
    castLookAhead,
    cellFrameAt,
    openingStill,
    roomGoal,
    type ClockFrame,
    type RoomPhase,
  } from "$lib/scene/room/phase";
  import {
    arrivalSeen,
    forgetArrival,
    interludeSeen,
    recordArrivalSeen,
    recordInterludeSeen,
  } from "$lib/scene/room/seen";
  import { Interlude, type Veil } from "$lib/scene/room/interlude";
  import { SteamGate } from "$lib/scene/room/ambience";
  import {
    ROOM,
    loadAfter,
    loadCast,
    loadCell,
    loadRest,
    loadStatics,
    stillUrl,
    smallStillOf,
    type AfterSource,
    type CastSource,
    type RestSource,
  } from "$lib/scene/room/pack";
  import { FrameStream } from "$lib/scene/room/stream";
  import {
    edgeFade,
    RoomRenderer,
    type RoomVeil,
  } from "$lib/scene/room/renderer";
  import type { MotionLevel, Size } from "$lib/scene/types";

  export interface RoomPin {
    phase: RoomPhase;
    seconds: number;
    arrivalFrame?: number;
    restSeconds?: number;
    variant?: "room" | "after" | "black";
    afterSeconds?: number;
    veil?: RoomVeil;
  }

  interface Props {
    memoryId?: string | null;
    targetDate?: string | null;
    count?: number;
    undated?: boolean;
    converted?: boolean;
    originDate?: string | null;
    waitingOnly?: boolean;
    paused?: boolean;
    pageSize?: Size | null;
    framed?: boolean;
    motionOverride?: MotionLevel | null;
    enabledOverride?: boolean | null;
    pin?: RoomPin | null;
    fullResolution?: boolean;
    grain?: boolean;
  }

  let {
    memoryId = null,
    targetDate = null,
    count = 0,
    undated = true,
    converted = false,
    originDate = null,
    waitingOnly = false,
    paused = false,
    pageSize = null,
    framed = false,
    motionOverride = null,
    enabledOverride = null,
    pin = null,
    fullResolution = false,
    grain = true,
  }: Props = $props();

  const RENDER_LONG_EDGE = 2200;
  const PAGE_BAR = "[data-route-surface] [data-memory-bottom-bar]";
  const REBUILD_DELAYS_MS = [1000, 3000, 8000, 20000, 60000];
  const STIR_AHEAD = 12;
  const CELL_AHEAD = 12;

  let host = $state<HTMLDivElement | null>(null);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let epoch = $state(0);
  let box = $state<Size>({ w: 0, h: 0 });
  let bottomInset = $state(0);
  let topChip = $state<TopChip | null>(null);
  let pageVisible = $state(true);
  let onScreen = $state(true);
  let ready = $state(false);
  let failed = $state(false);
  let lost = $state(false);
  let castFailed = $state(false);
  let seen = $state(false);
  let shownPhase = $state<RoomPhase>("waiting");
  let afterSeen = $state(false);
  let painted = $state(false);
  let interlude: Interlude | null = null;
  let veil: Veil = { stage: "done", darkness: 0, cover: 0 };
  let roomShown = false;
  let afterFrom: number | null = null;
  let roomLoading = false;
  let afterLoading = false;
  const NO_VEIL: RoomVeil = { darkness: 0, cover: 0 };

  const store = memoryStore().seenStore();
  const clock = new RoomClock(ROOM.arrivalFrames);
  let renderer: RoomRenderer | null = null;
  let cast: { source: CastSource; stream: FrameStream } | null = null;
  let rest: { source: RestSource; stream: FrameStream } | null = null;
  let cell: FrameStream | null = null;
  let leaving: { at: number; cat: number } | null = null;
  const LEAVE_MS = 400;
  let heldCells = 0;
  let castLoading = false;
  let restLoading = false;
  let frameHandle = 0;
  let disposed = false;
  let frames = 0;
  let firstFrameMs = 0;
  let mountedAt = 0;
  let lostEvents = 0;
  let restoredEvents = 0;
  let rebuilds = 0;
  let rebuildTimer: ReturnType<typeof setTimeout> | undefined;
  let lastFrame: ClockFrame | null = null;
  let heldCast = 0;
  let longestFrameMs = 0;
  let lastLoopAt = 0;
  let meter: {
    intervals: number[];
    cpu: number[];
    last: number;
    stalls: { atSeconds: number; milliseconds: number }[];
    startedAt: number;
    due: number;
    shown: number;
    held: number;
    depth: number[];
  } | null = null;

  const enabled = $derived(enabledOverride ?? sceneSettings.enabled);
  const level = $derived<MotionLevel>(
    !enabled || motionPrefs.reduced
      ? "still"
      : (motionOverride ?? sceneSettings.motion),
  );
  const moving = $derived(level !== "still");
  const goal = $derived(
    roomGoal({
      undated: undated && !converted,
      count: converted ? 0 : count,
      seen: seen || converted,
      motion: moving,
      castFailed,
      waitingOnly,
    }),
  );
  let interludeGaveUp = $state(false);
  let afterFailed = $state(false);
  const interludeDue = $derived(
    converted &&
      moving &&
      !afterSeen &&
      !pin &&
      !failed &&
      !afterFailed &&
      !interludeGaveUp,
  );
  const READY_WITHIN_MS = 15000;

  let everReady = $state(false);

  $effect(() => {
    if (ready) everReady = true;
  });

  $effect(() => {
    if (!interludeDue || ready || everReady) return;
    const timer = setTimeout(() => (interludeGaveUp = true), READY_WITHIN_MS);
    return () => clearTimeout(timer);
  });

  const stillMask = $derived.by(() => {
    if (!framing) return null;
    const width = ROOM.boxes.master.w * framing.scale;
    const left = edgeFade(width, framing.offsetX);
    const right = edgeFade(width, box.w - framing.offsetX - width);
    if (left <= 0 && right <= 0) return null;
    return `linear-gradient(to right, transparent 0, #000 ${left}px, #000 calc(100% - ${right}px), transparent 100%)`;
  });
  const frame = $derived(framed ? pageSize : null);
  const framing = $derived<Framing | null>(
    box.w > 0 && box.h > 0
      ? roomFramingClearOfChip(box, ROOM.boxes, frame, bottomInset, topChip)
      : null,
  );
  const running = $derived(
    moving && pageVisible && onScreen && !paused && ready && !lost && !pin,
  );
  const stillPicture = $derived.by(() => {
    if (
      (!moving && !pin) ||
      failed ||
      lost ||
      (converted && afterFailed && shownPhase !== "arrival")
    )
      return stillUrl(
        converted ? "after" : goal === "waiting" ? "waiting" : "resting",
      );
    const opening =
      painted || pin ? null : openingStill(goal, converted, interludeDue);
    return opening ? stillUrl(opening) : null;
  });
  const smallStill = $derived(smallStillOf(stillPicture));

  $effect(() => {
    const id = memoryId;
    const date = targetDate;
    untrack(() => {
      seen = id ? arrivalSeen(store, id, date) : false;
    });
  });

  $effect(() => {
    const id = memoryId;
    const date = originDate;
    untrack(() => {
      afterSeen = id ? interludeSeen(store, id, date) : false;
    });
  });

  $effect(() => {
    const due = interludeDue;
    untrack(() => {
      if (!due) {
        interlude = null;
        veil = { stage: "done", darkness: 0, cover: 0 };
      } else if (!interlude && !roomShown && clock.phase !== "arrival") {
        veil = { stage: "black", darkness: 1, cover: 1 };
      }
      publishVeil(veil);
    });
  });

  $effect(() => {
    if (memoryId && !undated && count > 0) {
      forgetArrival(store, memoryId);
      seen = false;
    }
  });

  function renderScale(view: Size, scale: number): number {
    if (fullResolution) return 1 / scale;
    const dpr = window.devicePixelRatio || 1;
    const k = Math.min(dpr, 1 / scale);
    const long = Math.max(view.w, view.h) * k;
    return long > RENDER_LONG_EDGE ? (k * RENDER_LONG_EDGE) / long : k;
  }

  function sizeCanvas(): Framing | null {
    if (!canvas || !framing) return null;
    const k = renderScale(box, framing.scale);
    const w = Math.max(1, Math.round(box.w * k));
    const h = Math.max(1, Math.round(box.h * k));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    const kx = w / box.w;
    return {
      scale: framing.scale * kx,
      offsetX: framing.offsetX * kx,
      offsetY: framing.offsetY * (h / box.h),
    };
  }

  function wantCast(): boolean {
    return (
      goal === "arrival" ||
      pin?.phase === "arrival" ||
      (converted && clock.phase === "arrival")
    );
  }

  function wantRest(): boolean {
    if (pin) return pin.phase !== "waiting";
    return goal !== "waiting" && (!converted || !!renderer?.roomLoaded);
  }

  async function ensureCast() {
    if (cast || castLoading || castFailed) return;
    castLoading = true;
    try {
      const source = await loadCast();
      if (disposed) return;
      cast = {
        source,
        stream: new FrameStream(source.blob, source.frames, {
          loop: false,
          ahead: castLookAhead("waiting"),
          concurrency: 3,
          premultiply: false,
        }),
      };
    } catch (error) {
      console.warn("room cast failed to load", error);
      castFailed = true;
    } finally {
      castLoading = false;
    }
  }

  async function ensureRest() {
    if (rest || restLoading) return;
    restLoading = true;
    try {
      const source = await loadRest();
      if (disposed) return;
      rest = {
        source,
        stream: new FrameStream(source.stir.blob, source.stir.frames, {
          loop: true,
          ahead: STIR_AHEAD,
          concurrency: 2,
          premultiply: false,
        }),
      };
      renderer?.setRest(source);
    } catch (error) {
      console.warn("room resting layer failed to load", error);
    } finally {
      restLoading = false;
    }
  }

  function releaseCast() {
    cast?.stream.close();
    cast = null;
    renderer?.releaseCast();
  }

  function decodedFrames(): number {
    if (!cast) return 0;
    if (cast.stream.failed) castFailed = true;
    const decoded = cast.stream.decodedThrough();
    if (renderer?.readyFor("resting")) return decoded;
    const settles = cast.source.frames.findIndex(entry => entry.settle > 0);
    return settles < 0 ? decoded : Math.min(decoded, settles);
  }

  let steamGate = new SteamGate();

  function steamFor(state: ClockFrame) {
    steamGate.track(state.phase !== "arrival", state.seconds);
    const gate = steamGate;
    return (age: number) => gate.strength(state.seconds - age, state.seconds);
  }

  function stirIndex(restSeconds: number): number {
    return Math.round(restSeconds * FPS) % ROOM.stirFrames;
  }

  function sceneVariant(): "room" | "after" | "black" {
    if (!converted) return "room";
    if (afterFailed) return clock.phase === "arrival" ? "room" : "black";
    if (!interlude && interludeDue)
      return clock.phase === "arrival" || roomShown ? "room" : "black";
    if (!interlude) return "after";
    if (veil.stage === "breath" || veil.stage === "darken") return "room";
    return veil.stage === "black" ? "black" : "after";
  }

  function afterSecondsAt(seconds: number, variant: string): number {
    if (variant !== "after" || !renderer?.hasAfter) {
      afterFrom = null;
      return 0;
    }
    afterFrom ??= seconds;
    return seconds - afterFrom;
  }

  function drawFrame(
    state: ClockFrame,
    variant = sceneVariant(),
    shadow: RoomVeil = interlude ? veil : NO_VEIL,
    afterSeconds = afterSecondsAt(state.seconds, variant),
  ): boolean {
    const view = sizeCanvas();
    if (!renderer || !view) return false;
    if (variant === "room" && !renderer.roomLoaded) void ensureRoom();
    if (variant === "after" && !renderer.hasAfter) void ensureAfter();
    const leave =
      leaving && state.phase === "waiting"
        ? Math.min(1, (performance.now() - leaving.at) / LEAVE_MS)
        : 1;
    if (leave >= 1) leaving = null;
    const catStrength =
      state.phase === "waiting"
        ? (leaving?.cat ?? 1) + (1 - (leaving?.cat ?? 1)) * leave
        : state.phase === "resting"
          ? 0
          : (cast?.source.frames[state.arrivalFrame]?.plateCat ?? 1);
    let cellBitmap: ImageBitmap | null = null;
    if (variant === "room" && catStrength > 0 && cell) {
      cell.seek(state.cellFrame);
      cellBitmap = cell.frame(state.cellFrame) ?? null;
      if (!cellBitmap) heldCells += 1;
    }
    let castFrame = null;
    if (state.phase === "arrival" && cast) {
      cast.stream.seek(state.arrivalFrame);
      const bitmap = cast.stream.frame(state.arrivalFrame);
      const entry = cast.source.frames[state.arrivalFrame];
      if (bitmap) castFrame = { entry, bitmap };
      else if (bitmap === undefined) heldCast += 1;
    }
    let restFrame = null;
    if (state.phase === "resting" && rest) {
      const index = stirIndex(state.restSeconds);
      rest.stream.seek(index);
      restFrame = {
        seconds: state.restSeconds,
        stir: rest.stream.frame(index) ?? null,
      };
    }
    const drawn = renderer.draw(view, {
      seconds: state.seconds,
      catStrength,
      cell: cellBitmap,
      cast: castFrame,
      rest: restFrame,
      settle:
        state.phase === "arrival"
          ? (cast?.source.frames[state.arrivalFrame]?.settle ?? 0)
          : 0,
      castOut: leave < 1 ? 1 - leave : 0,
      thin: level === "calm",
      steam: steamFor(state),
      grain,
      variant,
      afterSeconds,
      veil: shadow,
    });
    if (!drawn) return false;
    if (!painted && (state.phase !== "resting" || restFrame?.stir))
      painted = true;
    frames += 1;
    if (variant === "room") roomShown = true;
    if (shownPhase !== state.phase) shownPhase = state.phase;
    publishPhase(state.phase);
    return true;
  }

  function stepInterlude(state: ClockFrame, step: number) {
    if (!interludeDue) {
      if (interlude || veil.stage !== "done") {
        interlude = null;
        veil = { stage: "done", darkness: 0, cover: 0 };
        publishVeil(veil);
      }
      return;
    }
    if (!interlude) {
      if (state.phase === "arrival") {
        if (veil.stage !== "pending") {
          veil = { stage: "pending", darkness: 0, cover: 0 };
          publishVeil(veil);
        }
        return;
      }
      interlude = new Interlude(roomShown);
    }
    veil = interlude.advance(step, !!renderer?.hasAfter);
    publishVeil(veil);
    if (veil.stage !== "done") return;
    if (memoryId && originDate)
      recordInterludeSeen(store, memoryId, originDate);
    afterSeen = true;
    interlude = null;
  }

  function onFinished() {
    const date = targetDate ?? (converted ? originDate : null);
    if (!memoryId || !date || pin) return;
    recordArrivalSeen(store, memoryId, date);
    seen = true;
  }

  function loop(now: number) {
    frameHandle = 0;
    if (disposed) return;
    const started = performance.now();
    const step = running && lastLoopAt ? (now - lastLoopAt) / 1000 : 0;
    if (lastLoopAt) longestFrameMs = Math.max(longestFrameMs, now - lastLoopAt);
    lastLoopAt = now;
    if (wantCast()) void ensureCast();
    if (wantRest()) void ensureRest();
    if (cast) {
      cast.stream.setAhead(castLookAhead(clock.phase));
      if (clock.phase === "waiting") cast.stream.seek(0);
    }
    const state = clock.advance(now, {
      running,
      goal: converted
        ? clock.phase === "arrival" && moving
          ? "arrival"
          : "resting"
        : goal,
      decodedFrames: decodedFrames(),
    });
    stepInterlude(state, step);
    if (lastFrame?.phase === "arrival" && state.phase === "waiting" && moving)
      leaving = {
        at: now,
        cat: cast?.source.frames[lastFrame.arrivalFrame]?.plateCat ?? 1,
      };
    if (state.phase === "resting" && clock.restedAfterArrival && cast)
      releaseCast();
    if (
      state.phase === "resting" &&
      goal === "arrival" &&
      clock.restedAfterArrival
    )
      onFinished();
    const drawn = drawFrame(state);
    if (state.finished && drawn) {
      clock.confirmLastShown();
      onFinished();
    }
    lastFrame = state;
    if (meter) {
      if (meter.last) {
        meter.intervals.push(now - meter.last);
        if (now - meter.last > 100)
          meter.stalls.push({
            atSeconds: (now - meter.startedAt) / 1000,
            milliseconds: now - meter.last,
          });
      }
      meter.cpu.push(performance.now() - started);
      meter.last = now;
      if (state.phase === "arrival")
        meter.depth.push(cast?.stream.readyAhead() ?? 0);
    }
    if (running) frameHandle = requestAnimationFrame(loop);
    else lastLoopAt = 0;
  }

  function redrawInPlace() {
    if (!framing) return;
    publishFraming(framing);
    if (!ready || !renderer) return;
    if (pin && lastPinned) drawPinned();
    else if (lastFrame && moving) drawFrame(lastFrame);
  }

  function ensureLoop() {
    if (!frameHandle && !disposed) frameHandle = requestAnimationFrame(loop);
  }

  $effect(() => {
    if (running) untrack(ensureLoop);
  });

  $effect(() => {
    void framing;
    void goal;
    void level;
    void converted;
    if (ready && !running && !pin)
      untrack(() => {
        if (!moving) return;
        const state = clock.advance(performance.now(), {
          running: false,
          goal,
          decodedFrames: decodedFrames(),
        });
        drawFrame(state);
      });
  });

  $effect(() => {
    if (framing) publishFraming(framing);
  });

  $effect(() => {
    if (converted && ready) untrack(() => void ensureAfter());
  });

  let lastPinned: ClockFrame | null = null;
  let pinnedLook: {
    variant: "room" | "after" | "black";
    veil: RoomVeil;
    afterSeconds: number;
  } = { variant: "room", veil: NO_VEIL, afterSeconds: 0 };

  function drawPinned() {
    if (!lastPinned) return;
    drawFrame(
      lastPinned,
      pinnedLook.variant,
      pinnedLook.veil,
      pinnedLook.afterSeconds,
    );
  }

  async function settle(state: RoomPin): Promise<boolean> {
    steamGate = SteamGate.pinned(
      state.phase,
      state.seconds,
      state.phase === "arrival"
        ? (state.arrivalFrame ?? 0) / FPS
        : (state.restSeconds ?? 0),
    );
    clock.pin({
      phase: state.phase,
      seconds: state.seconds,
      arrivalFrame: state.arrivalFrame ?? 0,
      restSeconds: state.restSeconds ?? 0,
    });
    const target: ClockFrame = {
      phase: state.phase,
      seconds: state.seconds,
      cellFrame:
        state.phase === "waiting"
          ? Math.round(state.seconds * FPS) % ROOM.cellFrames
          : ROOM.arrivalCellFrame,
      arrivalFrame: state.arrivalFrame ?? 0,
      restSeconds: state.restSeconds ?? 0,
      finished: false,
    };
    const deadline = performance.now() + 20000;
    const variant = state.variant ?? "room";
    while (!disposed && performance.now() < deadline) {
      if (variant === "after") await ensureAfter();
      if (variant === "room") await ensureRoom();
      if (state.phase === "arrival") await ensureCast();
      if (state.phase !== "waiting") await ensureRest();
      if (state.phase === "arrival" && cast)
        cast.stream.seek(target.arrivalFrame);
      if (state.phase === "resting" && rest)
        rest.stream.seek(stirIndex(target.restSeconds));
      const castReady =
        state.phase !== "arrival" ||
        (!!cast && cast.stream.frame(target.arrivalFrame) !== undefined);
      const restReady =
        state.phase !== "resting" ||
        (!!rest &&
          rest.stream.frame(stirIndex(target.restSeconds)) !== undefined);
      if (cell && state.phase !== "resting") cell.seek(target.cellFrame);
      const cellReady =
        state.phase === "resting" ||
        (state.variant ?? "room") !== "room" ||
        (!!cell && cell.frame(target.cellFrame) !== undefined);
      const lookReady =
        variant === "after"
          ? !!renderer?.hasAfter
          : variant === "black" || !!renderer?.readyFor(state.phase);
      if (ready && castReady && restReady && cellReady && lookReady) {
        const nextFrame = () =>
          new Promise(resolve => requestAnimationFrame(resolve));
        await nextFrame();
        lastPinned = target;
        pinnedLook = {
          variant,
          veil: state.veil ?? NO_VEIL,
          afterSeconds: state.afterSeconds ?? state.seconds,
        };
        drawPinned();
        await nextFrame();
        await nextFrame();
        return true;
      }
      await new Promise(resolve => setTimeout(resolve, 30));
    }
    return false;
  }

  $effect(() => {
    const wanted = pin;
    if (!wanted || !ready) return;
    untrack(() => void settle(wanted));
  });

  async function primeCell(): Promise<void> {
    if (!cell) {
      const source = await loadCell();
      if (disposed) return;
      cell ??= new FrameStream(source.blob, source.frames, {
        loop: true,
        ahead: CELL_AHEAD,
        concurrency: 2,
        premultiply: true,
      });
    }
    if (clock.phase === "resting") return;
    const first =
      clock.phase === "arrival"
        ? ROOM.arrivalCellFrame
        : cellFrameAt(clock.seconds);
    cell.seek(first);
    const deadline = performance.now() + 10000;
    while (
      !disposed &&
      cell.frame(first) === undefined &&
      !cell.failed &&
      performance.now() < deadline
    )
      await new Promise(resolve => setTimeout(resolve, 15));
  }

  async function build() {
    ready = false;
    painted = false;
    renderer?.dispose();
    renderer = null;
    epoch += 1;
    const generation = epoch;
    mountedAt = performance.now();
    await nextTick();
    // The opening still goes on screen first: creating the renderer (its WebGL
    // context and shaders) holds the main thread for about 65 ms on an M2.
    await afterPaint();
    if (!canvas || disposed || epoch !== generation) return;
    const target = canvas;
    const current = () =>
      !disposed && epoch === generation && canvas === target;
    try {
      const built = new RoomRenderer(target);
      const room = needsRoom();
      const [statics, after] = await Promise.all([
        room ? loadStatics() : null,
        needsAfter() ? loadAfter() : null,
        room
          ? primeCell().catch(error =>
              console.warn("room cat cell failed to load", error),
            )
          : null,
      ]);
      if (!current() || built.isLost) {
        built.dispose();
        if (after) closeAfter(after);
        return;
      }
      if (statics) built.setRoom(statics);
      if (after) built.setAfter(after);
      renderer = built;
      if (rest && statics) renderer.setRest(rest.source);
      rebuilds = 0;
      failed = false;
      lost = false;
      ready = true;
      requestAnimationFrame(
        () => (firstFrameMs = performance.now() - mountedAt),
      );
    } catch (error) {
      if (!current()) return;
      console.warn("room scene failed to build", error);
      failed = true;
      scheduleRebuild();
    }
  }

  function needsRoom(): boolean {
    return (
      !converted ||
      clock.phase === "arrival" ||
      (!!pin && (pin.variant ?? "room") === "room")
    );
  }

  function needsAfter(): boolean {
    return converted || pin?.variant === "after";
  }

  async function ensureRoom() {
    if (!renderer || renderer.roomLoaded || roomLoading) return;
    roomLoading = true;
    const target = renderer;
    try {
      const [statics] = await Promise.all([loadStatics(), primeCell()]);
      if (disposed || renderer !== target) return;
      target.setRoom(statics);
      if (rest) target.setRest(rest.source);
    } catch (error) {
      console.warn("room scene failed to load", error);
    } finally {
      roomLoading = false;
    }
  }

  function closeAfter(after: AfterSource) {
    for (const bitmap of [
      after.plate,
      after.paper,
      after.light,
      ...after.levels,
    ])
      bitmap.close();
  }

  async function ensureAfter() {
    if (!renderer || renderer.hasAfter || afterLoading || afterFailed) return;
    afterLoading = true;
    const target = renderer;
    try {
      const after = await loadAfter();
      if (disposed || renderer !== target) {
        closeAfter(after);
        return;
      }
      target.setAfter(after);
    } catch (error) {
      if (disposed || renderer !== target) return;
      console.warn("room after scene failed to load", error);
      afterFailed = true;
    } finally {
      afterLoading = false;
    }
  }

  function scheduleRebuild() {
    clearTimeout(rebuildTimer);
    if (disposed || rebuilds >= REBUILD_DELAYS_MS.length) return;
    rebuildTimer = setTimeout(() => {
      rebuilds += 1;
      void build();
    }, REBUILD_DELAYS_MS[rebuilds]);
  }

  function onContextLost(event: Event) {
    event.preventDefault();
    lost = true;
    ready = false;
    lostEvents += 1;
    console.warn("room scene lost its WebGL context");
    scheduleRebuild();
  }

  function onContextRestored() {
    restoredEvents += 1;
    clearTimeout(rebuildTimer);
    void build();
  }

  $effect(() => {
    const live = canvas;
    if (!live) return;
    live.addEventListener("webglcontextlost", onContextLost);
    live.addEventListener("webglcontextrestored", onContextRestored);
    return () => {
      live.removeEventListener("webglcontextlost", onContextLost);
      live.removeEventListener("webglcontextrestored", onContextRestored);
    };
  });

  function percentile(sorted: number[], fraction: number): number {
    return sorted.length === 0
      ? 0
      : sorted[
          Math.min(sorted.length - 1, Math.floor(sorted.length * fraction))
        ];
  }

  function record(milliseconds: number) {
    const shownBefore = clock.shownFrames;
    const dueBefore = clock.dueFrames;
    const heldBefore = clock.heldFrames;
    meter = {
      intervals: [],
      cpu: [],
      last: 0,
      stalls: [],
      startedAt: performance.now(),
      due: dueBefore,
      shown: shownBefore,
      held: heldBefore,
      depth: [],
    };
    return new Promise(resolve =>
      setTimeout(() => {
        const taken = meter!;
        meter = null;
        const intervals = [...taken.intervals].sort((a, b) => a - b);
        const cpu = [...taken.cpu].sort((a, b) => a - b);
        const total = taken.intervals.reduce((sum, value) => sum + value, 0);
        const depth = [...taken.depth].sort((a, b) => a - b);
        resolve({
          frames: taken.intervals.length,
          fps: total > 0 ? (taken.intervals.length / total) * 1000 : 0,
          intervalP50: percentile(intervals, 0.5),
          intervalP95: percentile(intervals, 0.95),
          intervalMax: intervals[intervals.length - 1] ?? 0,
          over34: taken.intervals.filter(value => value > 34).length,
          cpuMean:
            cpu.reduce((sum, value) => sum + value, 0) /
            Math.max(1, cpu.length),
          cpuP95: percentile(cpu, 0.95),
          cpuMax: cpu[cpu.length - 1] ?? 0,
          arrivalShown: clock.shownFrames - taken.shown,
          arrivalDue: clock.dueFrames - taken.due,
          arrivalHeld: clock.heldFrames - taken.held,
          decodeAheadMin: depth[0] ?? null,
          decodeAheadP50: percentile(depth, 0.5),
          stalls: taken.stalls,
          memoryBytes: renderer?.memoryBytes ?? 0,
          lostEvents,
          restoredEvents,
          rebuilds,
          contextLostAtEnd: renderer?.isLost ?? false,
        });
      }, milliseconds),
    );
  }

  function probeState() {
    return {
      scene: "room",
      frames,
      firstFrameMs,
      ready,
      failed,
      lost,
      contextLost: renderer?.isLost ?? false,
      lostEvents,
      restoredEvents,
      rebuilds,
      level,
      running,
      goal,
      seen,
      converted,
      afterSeen,
      interlude: interlude ? veil : null,
      variant: sceneVariant(),
      afterSeconds:
        afterFrom === null || !lastFrame ? null : lastFrame.seconds - afterFrom,
      picture: stillPicture
        ? converted
          ? "after still"
          : goal === "waiting"
            ? "waiting still"
            : "resting still"
        : "live",
      memoryId,
      targetDate,
      count,
      phase: lastFrame?.phase ?? clock.phase,
      seconds: lastFrame?.seconds ?? clock.seconds,
      cellFrame: lastFrame?.cellFrame ?? null,
      arrivalFrame: clock.arrivalFrame,
      restSeconds: clock.restSeconds,
      arrivalShown: clock.shownFrames,
      arrivalDue: clock.dueFrames,
      heldFrames: clock.heldFrames,
      heldCast,
      heldCells,
      cellBitmaps: cell?.held ?? 0,
      decodeAhead: cast?.stream.readyAhead() ?? 0,
      castBitmaps: cast?.stream.held ?? 0,
      castLoaded: !!cast,
      castFailed,
      longestFrameMs,
      memoryBytes: renderer?.memoryBytes ?? 0,
      drawCalls: renderer?.drawCalls ?? 0,
    };
  }

  function probeLayout() {
    return {
      view: box,
      canvas: canvas ? { w: canvas.width, h: canvas.height } : null,
      framing,
      boxes: ROOM.boxes,
    };
  }

  function measureNow(node: HTMLElement) {
    if (box.w === 0) box = { w: node.clientWidth, h: node.clientHeight };
  }

  function keepDecoded(source: string) {
    return () => void keepStill(source);
  }

  function publishOuter() {
    const outer = host?.getBoundingClientRect();
    if (outer)
      publishBox({
        left: outer.left,
        top: outer.top,
        width: outer.width,
        height: outer.height,
      });
  }

  onMount(() => {
    window.addEventListener(ROUTE_SETTLED, publishOuter);
    const observer = new ResizeObserver(entries => {
      const entry = entries[0];
      box = { w: entry.contentRect.width, h: entry.contentRect.height };
      publishOuter();
      measureBar();
      redrawInPlace();
    });
    if (host) observer.observe(host);
    const measureBar = () => {
      const bar = document.querySelector(PAGE_BAR);
      const stage = host?.getBoundingClientRect();
      const next =
        bar && stage
          ? Math.max(0, stage.bottom - bar.getBoundingClientRect().top)
          : 0;
      if (Math.abs(next - bottomInset) > 0.5) {
        bottomInset = next;
        redrawInPlace();
      }
      measureChip();
    };
    const measureChip = () => {
      const chip = document.querySelector("[data-memory-top-chip]");
      const stage = host?.getBoundingClientRect();
      const rect = chip && stage ? chip.getBoundingClientRect() : null;
      const next = rect
        ? { right: rect.right - stage!.left, bottom: rect.bottom - stage!.top }
        : null;
      if (next?.right === topChip?.right && next?.bottom === topChip?.bottom)
        return;
      topChip = next;
      redrawInPlace();
    };
    const barObserver = new ResizeObserver(measureBar);
    const barSearch = new MutationObserver(() => watchBar());
    const watchBar = () => {
      const bar = document.querySelector(PAGE_BAR);
      if (bar) {
        barObserver.observe(bar);
        barSearch.disconnect();
      }
      measureBar();
    };
    barSearch.observe(document.body, { childList: true, subtree: true });
    watchBar();
    const onVisibility = () =>
      (pageVisible = document.visibilityState === "visible");
    document.addEventListener("visibilitychange", onVisibility);
    onVisibility();
    const intersection = new IntersectionObserver(entries => {
      onScreen = entries.some(entry => entry.isIntersecting);
    });
    if (host) intersection.observe(host);
    Object.assign(window, {
      __sceneProbe: {
        record,
        layout: probeLayout,
        state: probeState,
        pin: (state: RoomPin) => settle(state),
        capture: async (state: RoomPin) => {
          if (!(await settle(state)) || !lastPinned) return null;
          drawPinned();
          return canvas?.toDataURL("image/png") ?? null;
        },
        loseContext: () =>
          renderer?.gl.getExtension("WEBGL_lose_context")?.loseContext(),
        restoreContext: () =>
          renderer?.gl.getExtension("WEBGL_lose_context")?.restoreContext(),
      },
    });
    void build();

    return () => {
      cell?.close();
      disposed = true;
      cancelAnimationFrame(frameHandle);
      clearTimeout(rebuildTimer);
      observer.disconnect();
      window.removeEventListener(ROUTE_SETTLED, publishOuter);
      barObserver.disconnect();
      barSearch.disconnect();
      intersection.disconnect();
      document.removeEventListener("visibilitychange", onVisibility);
      cast?.stream.close();
      rest?.stream.close();
      renderer?.dispose();
      renderer = null;
      Reflect.deleteProperty(window, "__sceneProbe");
      clearStage();
    };
  });
</script>

<div
  class="stage"
  aria-hidden="true"
  bind:this={host}
  {@attach measureNow}
  data-phase={shownPhase}
>
  {#key epoch}
    <canvas bind:this={canvas} class:hidden={!!stillPicture}></canvas>
  {/key}
  {#if stillPicture && framing}
    {#if smallStill}
      <img
        class="still"
        src={smallStill}
        decoding="sync"
        alt=""
        draggable="false"
        style:left="{framing.offsetX}px"
        style:top="{framing.offsetY}px"
        style:width="{ROOM.boxes.master.w * framing.scale}px"
        style:height="{ROOM.boxes.master.h * framing.scale}px"
        style:mask-image={stillMask}
        style:-webkit-mask-image={stillMask}
      />
    {/if}
    <img
      class="still"
      {@attach keepDecoded(stillPicture)}
      decoding={stillDecoding(stillPicture)}
      src={stillPicture}
      alt=""
      draggable="false"
      style:left="{framing.offsetX}px"
      style:top="{framing.offsetY}px"
      style:width="{ROOM.boxes.master.w * framing.scale}px"
      style:height="{ROOM.boxes.master.h * framing.scale}px"
      style:mask-image={stillMask}
      style:-webkit-mask-image={stillMask}
    />
  {/if}
</div>

<style>
  .stage {
    position: fixed;
    inset: var(--scene-inset-top, 0px) var(--scene-inset-right, 0px)
      var(--scene-inset-bottom, 0px) var(--scene-inset-left, 0px);
    z-index: 0;
    pointer-events: none;
    overflow: hidden;
    background: #000;
  }

  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  canvas.hidden {
    visibility: hidden;
  }

  .still {
    position: absolute;
    max-width: none;
  }
</style>
