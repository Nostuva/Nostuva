<script lang="ts">
  import {
    keepStill,
    paintSmallStill,
    stillDecoding,
  } from "$lib/scene/stillCache";
  import { ROUTE_SETTLED } from "$lib/utils/pagerSwipe";
  import { onMount, untrack } from "svelte";
  import { motion as motionPrefs } from "$lib/motion/prefs.svelte";
  import { sceneSettings } from "$lib/scene/sceneSettings.svelte";
  import {
    publishBox,
    publishGardenFraming,
    publishHeldCount,
    publishPhase,
    publishVeil,
  } from "$lib/scene/stage.svelte";
  import { roomFraming, type Framing } from "$lib/scene/room/framing";
  import { edgeFade } from "$lib/scene/room/renderer";
  import { memoryStore } from "$lib/memoryStore";
  import { decodeBitmap, FrameStream } from "$lib/scene/room/stream";
  import {
    DEPTH_SWITCHES,
    depthCues,
    depthProof,
    setDepthSwitch,
    tiltFromAngles,
    tiltFromPointer,
  } from "$lib/scene/garden/depth.svelte";
  import { CANVAS_TIERS, CanvasTier } from "$lib/scene/garden/tier";
  import {
    arrivalFrame,
    duckClip,
    eventFrames,
    GardenClock,
    smoothstep,
    type GardenFrame,
    type GardenPhase,
  } from "$lib/scene/garden/garden";
  import {
    GARDEN,
    gardenStillUrl,
    smallGardenStillOf,
    loadGardenStatics,
    loadMarkPixels,
    loadGardenStreams,
    type GardenStreams,
  } from "$lib/scene/garden/pack";
  import { duckImage, Ducks, duckTracks } from "$lib/scene/garden/ducks";
  import { markOverlay } from "$lib/scene/garden/marksStill";
  import {
    CURTAIN,
    crossFadeAt,
    curtainAt,
    curtainLength,
    ducksPeriod,
    gardenState,
    marksOf,
    shownWeights,
    openingFor,
    recordShown,
    shownState,
    type GardenState,
    type Marks,
  } from "$lib/scene/garden/schedule";
  import {
    closeStatics,
    GardenRenderer,
    type DuckImage,
    type GardenStatics,
  } from "$lib/scene/garden/renderer";
  import type { MotionLevel, Size } from "$lib/scene/types";

  export interface GardenPin {
    frame: number;
    light: number | null;
    months?: number;
    years?: number;
  }

  interface Props {
    memoryId?: string | null;
    startDate?: string | null;
    count?: number;
    today?: string | null;
    waitingOnly?: boolean;
    pageSize?: Size | null;
    framed?: boolean;
    motionOverride?: MotionLevel | null;
    enabledOverride?: boolean | null;
    pin?: GardenPin | null;
    fullResolution?: boolean;
  }

  let {
    memoryId = null,
    startDate = null,
    count = 1,
    today = null,
    waitingOnly = false,
    pageSize = null,
    framed = false,
    motionOverride = null,
    enabledOverride = null,
    pin = null,
    fullResolution = false,
  }: Props = $props();

  const WIND_AHEAD = 8;
  const PAGE_BAR = "[data-route-surface] [data-memory-bottom-bar]";
  const scene = GARDEN.scene;
  const store = memoryStore().seenStore();
  const clock = new GardenClock(scene);

  let host = $state<HTMLDivElement | null>(null);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let box = $state<Size>({ w: 0, h: 0 });
  let bottomInset = $state(0);
  let pageVisible = $state(true);
  let onScreen = $state(true);
  let ready = $state(false);
  let failed = $state(false);
  let lost = $state(false);
  let ducksFailed = $state(false);
  let marks: { from: Marks; to: Marks } = {
    from: { pebbles: 0, years: 0 },
    to: { pebbles: 0, years: 0 },
  };
  let change: {
    from: GardenState;
    to: GardenState;
    next: GardenClock | null;
    fade: number;
    held: number;
    lead: number;
    committed: boolean;
    elapsed: number;
    switched: boolean;
  } | null = null;
  let arriving: GardenState | null = null;
  let shownPhase = $state<GardenPhase>("waiting");

  let renderer: GardenRenderer | null = null;
  let streams: GardenStreams | null = null;
  let flow: FrameStream | null = null;
  let ducks: Ducks | null = null;
  let wind: ImageBitmap | null = null;
  let windCursor = -1;
  let drawnOnce = $state(false);
  let buildGeneration = 0;
  let windStart = -1;
  let streamsFailed = $state(false);
  let frameHandle = 0;
  let lastLoopAt = 0;
  let disposed = false;
  let lastFrame: GardenFrame | null = null;
  let heldWind = 0;
  let heldDucks = 0;
  let frames = 0;
  let longestFrameMs = 0;
  let lostEvents = 0;
  let restoredEvents = 0;
  let meter: { intervals: number[]; cpu: number[]; last: number } | null = null;

  const enabled = $derived(enabledOverride ?? sceneSettings.enabled);
  const level = $derived<MotionLevel>(
    !enabled || motionPrefs.reduced
      ? "still"
      : (motionOverride ?? sceneSettings.motion),
  );
  const moving = $derived(level !== "still");
  const current = $derived(
    gardenState(count, startDate ?? today ?? "", today ?? startDate ?? ""),
  );
  let openingDucks = $state<boolean | null>(null);
  const stillKind = $derived(
    waitingOnly
      ? "waiting"
      : (
            drawnOnce || !moving || failed || streamsFailed
              ? ducksPeriod(current)
              : (openingDucks ?? ducksPeriod(current))
          )
        ? "resting"
        : "waiting",
  );
  const frame = $derived(framed ? pageSize : null);
  const framing = $derived<Framing | null>(
    box.w > 0 && box.h > 0
      ? roomFraming(box, GARDEN.boxes, frame, bottomInset)
      : null,
  );
  const running = $derived(
    moving &&
      pageVisible &&
      onScreen &&
      ready &&
      !lost &&
      !pin &&
      !streamsFailed,
  );
  const stillPicture = $derived(
    (!moving && !pin) || failed || streamsFailed || lost || (!drawnOnce && !pin)
      ? gardenStillUrl(stillKind)
      : null,
  );
  const smallStill = $derived(smallGardenStillOf(stillPicture));
  let markPixels = $state<ImageData[] | null>(null);
  const stillMarks = $derived(
    stillPicture && markPixels
      ? markOverlay(
          markPixels,
          stillKind === "resting",
          waitingOnly ? { pebbles: 0, years: 0 } : marksOf(current),
        )
      : null,
  );

  $effect(() => {
    if (!stillPicture || markPixels) return;
    loadMarkPixels()
      .then(pixels => (markPixels = pixels))
      .catch(error => console.warn("garden marks failed to load", error));
  });

  let decodedStill = $state<string | null>(null);

  function decodeStill(source: string) {
    return (node: HTMLImageElement) => {
      let live = true;
      void keepStill(source);
      node
        .decode()
        .catch(() => {})
        .then(() => {
          if (live) decodedStill = source;
        });
      return () => {
        live = false;
      };
    };
  }

  function paint(image: ImageData) {
    return (node: HTMLCanvasElement) => {
      node.width = image.width;
      node.height = image.height;
      node.getContext("2d")?.putImageData(image, 0, 0);
    };
  }

  const stillMask = $derived.by(() => {
    if (!framing) return null;
    const width = GARDEN.boxes.master.w * framing.scale;
    const left = edgeFade(width, framing.offsetX);
    const right = edgeFade(width, box.w - framing.offsetX - width);
    if (left <= 0 && right <= 0) return null;
    return `linear-gradient(to right, transparent 0, #000 ${left}px, #000 calc(100% - ${right}px), transparent 100%)`;
  });

  function showLoop(state: GardenState, target = clock) {
    if (ducksPeriod(state) && !waitingOnly) target.rest();
    else target.wait();
  }

  function showState(state: GardenState) {
    const now = marksOf(state);
    marks = { from: now, to: now };
    showLoop(state);
  }

  function remember(state: GardenState) {
    if (memoryId && startDate && !waitingOnly)
      recordShown(store, memoryId, startDate, state);
  }

  function plan() {
    openingDucks = null;
    change = null;
    arriving = null;
    publishHeldCount(null);
    if (!waitingOnly) publishVeil(curtainAt(-1));
    renderer?.setVeil(0, 0);
    if (waitingOnly || !moving || streamsFailed) {
      showState(current);
      return;
    }
    const shown =
      memoryId && startDate ? shownState(store, memoryId, startDate) : null;
    const opening = openingFor(shown, current);
    if (
      opening.kind === "current" ||
      (opening.kind === "arrival" && ducksFailed)
    ) {
      showState(current);
      remember(current);
    } else if (opening.kind === "arrival") {
      marks = { from: marksOf(current), to: marksOf(current) };
      clock.wait();
      clock.startEvent();
      openingDucks = false;
      arriving = current;
    } else {
      showLoop(opening.from);
      openingDucks = ducksPeriod(opening.from);
      marks = { from: marksOf(opening.from), to: marksOf(opening.from) };
      publishHeldCount(opening.from.count);
      change = {
        from: opening.from,
        to: current,
        next: null,
        fade: 0,
        held: opening.from.count,
        lead: opening.lead,
        elapsed: 0,
        switched: false,
        committed: false,
      };
    }
  }

  $effect(() => {
    void [
      memoryId,
      startDate,
      current.period,
      current.months,
      moving,
      waitingOnly,
    ];
    untrack(() => {
      if (needsDucks()) {
        void loadDucks();
        return;
      }
      plan();
      ensureLoop();
    });
  });

  function stepChange(step: number) {
    if (!change) return;
    change.elapsed += step;
    const t = change.elapsed - change.lead;
    change.next?.advance(step, () => true);
    if (!change.committed && !change.next && t >= CURTAIN.darken) {
      change.next = clock.clone();
      if (ducksPeriod(change.from) !== ducksPeriod(change.to))
        showLoop(change.to, change.next);
      marks.to = marksOf(change.to);
    }
    change.fade = crossFadeAt(t);
    if (!change.switched && change.fade >= 0.5) {
      change.switched = true;
      publishHeldCount(null);
    }
    if (change.next && t >= CURTAIN.blackUntil) {
      Object.assign(clock, change.next);
      change.next = null;
      change.committed = true;
      change.fade = 0;
      marks.from = marks.to;
    }
    const veil = curtainAt(t);
    publishVeil(veil);
    renderer?.setVeil(veil.darkness, veil.cover);
    if (t >= curtainLength()) {
      remember(change.to);
      change = null;
      openingDucks = null;
    }
  }

  const canvasTier = new CanvasTier(store);
  let tier = $state(canvasTier.tier);
  let forcedCanvasScale = $state<number | null>(null);
  let drawRepeat = 1;
  let removeDepthListeners = () => {};

  $effect(() => {
    depthProof.live = !stillPicture && ready && moving;
  });

  function nativeTilt() {
    return (
      window as unknown as { NostuvaTilt?: { start(): boolean; stop(): void } }
    ).NostuvaTilt;
  }

  $effect(() => {
    if (depthProof.switches.tilt && depthProof.live) nativeTilt()?.start();
    else nativeTilt()?.stop();
  });
  let simulatedUntil = 0;
  let orientationEvents = 0;

  function canvasScale(): number {
    return forcedCanvasScale ?? CANVAS_TIERS[tier];
  }

  function renderScale(scale: number): number {
    if (fullResolution) return 1 / scale;
    const dpr = window.devicePixelRatio || 1;
    return Math.min(dpr, 1 / scale) * canvasScale();
  }

  function judgeTier(interval: number) {
    if (forcedCanvasScale !== null || pin || drawRepeat > 1) return;
    if (canvasTier.sample(interval)) tier = canvasTier.tier;
  }

  function sizeCanvas(): boolean {
    if (!canvas || !framing || !renderer) return false;
    const k = renderScale(framing.scale);
    const w = Math.max(1, Math.round(box.w * k));
    const h = Math.max(1, Math.round(box.h * k));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    renderer.setFraming({
      scale: framing.scale * (w / box.w),
      offsetX: framing.offsetX * (w / box.w),
      offsetY: framing.offsetY * (h / box.h),
    });
    return true;
  }

  function windFor(state: GardenFrame) {
    if (!flow) return wind;
    const frames = scene.wind.frames;
    if (windCursor < 0) {
      if (windStart < 0) windStart = state.frame % frames;
      flow.seek(windStart);
      const first = flow.frame(windStart);
      if (first) {
        windCursor = windStart;
        wind = first;
      } else heldWind += 1;
      return wind;
    }
    const target = state.frame % frames;
    const exact = flow.frame(target);
    if (exact) {
      flow.seek(target);
      windCursor = target;
      wind = exact;
      return wind;
    }
    // A slow decoder plays the wind slower instead of starving: decode on from the last shown frame.
    const next = (windCursor + 1) % frames;
    flow.seek(next);
    const following = flow.frame(next);
    if (following) {
      windCursor = next;
      wind = following;
    } else heldWind += 1;
    return wind;
  }

  function duckImages(state: GardenFrame): DuckImage[] {
    if (!ducks || state.duckFrame < 0) return [];
    ducks.seek(state.duckFrame);
    const images = ducks.images(state.duckFrame);
    if (images) return images;
    heldDucks += 1;
    return [];
  }

  function drawFrame(state: GardenFrame): boolean {
    if (streamsFailed || !renderer || !sizeCanvas()) return false;
    const next = change?.next ? change.next.at() : null;
    const windImage = windFor(state);
    if (!windImage) return false;
    const images = duckImages(state);
    renderer.setDepth(depthCues());
    if (
      !renderer.draw({
        frame: state.frame,
        seconds: state.seconds,
        light: state.light,
        windFrame: windCursor,
        flow: windImage,
        duckFrame: state.duckFrame,
        ducks: images,
        shown: shownWeights(marks.from, marks.from),
      })
    )
      return false;
    for (let extra = 1; extra < drawRepeat; extra += 1)
      renderer.draw({
        frame: state.frame,
        seconds: state.seconds,
        light: state.light,
        windFrame: windCursor,
        flow: windImage,
        duckFrame: state.duckFrame,
        ducks: images,
        shown: shownWeights(marks.from, marks.from),
      });
    if (next && change && change.fade > 0) {
      const nextImages =
        next.duckFrame === state.duckFrame ? images : duckImages(next);
      renderer.draw(
        {
          frame: next.frame,
          seconds: next.seconds,
          light: next.light,
          windFrame: windCursor,
          flow: windImage,
          duckFrame: next.duckFrame,
          ducks: nextImages,
          shown: shownWeights(marks.to, marks.to),
        },
        change.fade,
      );
    }
    frames += 1;
    if (!drawnOnce) drawnOnce = true;
    if (state.duckFrame >= 0 && images.length > 0) clock.shown(state.duckFrame);
    if (shownPhase !== state.phase) shownPhase = state.phase;
    publishPhase(state.phase);
    return true;
  }

  function giveUp() {
    if (streamsFailed) return;
    console.warn("garden scene streams failed; showing the still");
    ducksFailed = true;
    streamsFailed = true;
    flow?.close();
    ducks?.close();
    flow = null;
    ducks = null;
    wind = null;
    windCursor = -1;
    openingDucks = null;
    change = null;
    arriving = null;
    publishHeldCount(null);
    publishVeil(curtainAt(-1));
    renderer?.setVeil(0, 0);
    publishPhase("waiting");
  }

  function onSettled(state: GardenFrame) {
    if (!arriving || state.duckFrame < eventFrames(scene) - 1) return;
    remember(arriving);
    arriving = null;
    openingDucks = null;
  }

  function loop(now: number) {
    frameHandle = 0;
    if (disposed) return;
    const started = performance.now();
    const step = running && lastLoopAt ? (now - lastLoopAt) / 1000 : 0;
    if (lastLoopAt) {
      longestFrameMs = Math.max(longestFrameMs, now - lastLoopAt);
      if (running && drawnOnce) judgeTier(now - lastLoopAt);
    }
    lastLoopAt = now;
    if (ducks?.failed || flow?.failed) {
      giveUp();
      return;
    }
    const state = clock.advance(
      step,
      duckFrame => !ducks || ducks.images(duckFrame) !== null,
    );
    if (drawFrame(state)) {
      stepChange(step);
      onSettled(state);
    }
    lastFrame = state;
    if (meter) {
      if (meter.last) meter.intervals.push(now - meter.last);
      meter.cpu.push(performance.now() - started);
      meter.last = now;
    }
    if (running) frameHandle = requestAnimationFrame(loop);
    else lastLoopAt = 0;
  }

  function ensureLoop() {
    if (!running || frameHandle || disposed) return;
    frameHandle = requestAnimationFrame(loop);
  }

  $effect(() => {
    if (running) untrack(ensureLoop);
  });

  function redrawInPlace() {
    if (!framing) return;
    publishGardenFraming(framing);
    if (!ready || !renderer) return;
    if (pin && lastPinned) void drawPinned(lastPinned);
    else if (lastFrame && moving) drawFrame(lastFrame);
  }

  $effect(() => {
    void framing;
    untrack(redrawInPlace);
  });

  function windStream(blob: Blob, slices: GardenStreams["flow"]["slices"]) {
    return new FrameStream(blob, slices, {
      loop: true,
      ahead: WIND_AHEAD,
      concurrency: 2,
      premultiply: false,
    });
  }

  let lastPinned: GardenPin | null = null;

  async function decodeSlice(
    blob: Blob,
    slice: { offset: number; length: number },
    premultiply = false,
  ) {
    return decodeBitmap(
      blob.slice(slice.offset, slice.offset + slice.length),
      premultiply,
    );
  }

  async function drawPinned(state: GardenPin): Promise<boolean> {
    if (!renderer || !streams || !sizeCanvas()) return false;
    const k = state.frame % scene.wind.frames;
    const seconds = state.frame / scene.fps;
    const duckFrame =
      state.light === null
        ? -1
        : state.frame - arrivalFrame(scene, state.light);
    const at = duckClip(scene, duckFrame);
    const entries = at
      ? [...duckTracks(scene, streams.ducks.entries).values()]
          .map(track =>
            at.clip === "sleep"
              ? track.sleep[at.image]
              : track.event[duckFrame],
          )
          .filter(entry => !!entry)
      : [];
    const [flowImage, ...duckBitmaps] = await Promise.all([
      decodeSlice(streams.flow.blob, streams.flow.slices[k]),
      ...entries.map(entry => decodeSlice(streams!.ducks.blob, entry, true)),
    ]);
    renderer.setDepth(depthCues());
    renderer.draw({
      frame: state.frame,
      seconds,
      light: state.light,
      windFrame: k,
      flow: flowImage,
      duckFrame,
      ducks: entries.map((entry, i) => duckImage(duckBitmaps[i], entry)),
      shown:
        state.months === undefined
          ? null
          : shownWeights(
              { pebbles: state.months, years: state.years ?? 0 },
              { pebbles: state.months, years: state.years ?? 0 },
            ),
    });
    flowImage.close();
    for (const bitmap of duckBitmaps) bitmap.close();
    lastPinned = state;
    publishPhase(
      duckFrame < 0
        ? "waiting"
        : duckFrame < eventFrames(scene)
          ? "arrival"
          : "resting",
    );
    return true;
  }

  function installProbe() {
    Object.assign(window, {
      __sceneProbe: {
        record,
        state: probeState,
        pin: async (state: GardenPin) => drawPinned(state),
        capture: async (state: GardenPin) => {
          if (!(await drawPinned(state))) return null;
          return canvas?.toDataURL("image/png") ?? null;
        },
        loseContext: () =>
          renderer?.gl.getExtension("WEBGL_lose_context")?.loseContext(),
        restoreContext: () =>
          renderer?.gl.getExtension("WEBGL_lose_context")?.restoreContext(),
        setDepth: (keys: string[]) => {
          for (const [key] of DEPTH_SWITCHES)
            setDepthSwitch(key, keys.includes(key));
        },
        simulateTilt: (milliseconds: number) => {
          const start = performance.now();
          simulatedUntil = start + milliseconds;
          const step = (now: number) => {
            const t = (now - start) / 1000;
            depthProof.tilt = tiltFromAngles(
              14 * Math.sin(t * 0.9),
              8 * Math.sin(t * 0.6 + 1),
              [0, 0],
            );
            if (now - start < milliseconds) requestAnimationFrame(step);
          };
          requestAnimationFrame(step);
        },
        setDrawRepeat: (count: number) => {
          drawRepeat = Math.max(1, Math.floor(count));
          canvasTier.restart();
        },
        setCanvasScale: (scale: number | null) => {
          forcedCanvasScale = scale;
          longestFrameMs = 0;
          redrawInPlace();
        },
      },
    });
  }

  let duckLoad: Promise<void> | null = null;

  function needsDucks() {
    return !waitingOnly && !!streams && streams.ducks.entries.length === 0;
  }

  function loadDucks() {
    duckLoad ??= loadGardenStreams(true)
      .then(loaded => {
        if (disposed) return;
        streams = loaded;
        ducks ??= new Ducks(scene, loaded.ducks.blob, loaded.ducks.entries);
        installProbe();
      })
      .catch(error => {
        console.warn("garden ducks failed to load", error);
        ducksFailed = true;
      })
      .then(() => {
        if (disposed) return;
        plan();
        ensureLoop();
      });
    return duckLoad;
  }

  async function build() {
    if (!canvas) return;
    const generation = ++buildGeneration;
    let statics: GardenStatics | null = null;
    try {
      const wantDucks = !waitingOnly;
      const [staticsResult, streamsResult] = await Promise.allSettled([
        loadGardenStatics(),
        streams ? Promise.resolve(streams) : loadGardenStreams(wantDucks),
      ]);
      if (staticsResult.status === "fulfilled") statics = staticsResult.value;
      if (staticsResult.status === "rejected") throw staticsResult.reason;
      if (streamsResult.status === "rejected") throw streamsResult.reason;
      const loaded = streamsResult.value;
      streams = loaded;
      if (disposed || generation !== buildGeneration || lost) return;
      renderer?.dispose();
      renderer = null;
      const next = new GardenRenderer(
        canvas,
        scene,
        staticsResult.value,
        loaded.ducks.water,
      );
      if (next.gl.isContextLost()) {
        next.dispose();
        return;
      }
      renderer = next;
      drawnOnce = false;
      wind = null;
      windCursor = -1;
      windStart = -1;
      flow ??= windStream(loaded.flow.blob, loaded.flow.slices);
      if (wantDucks && !ducks)
        ducks = new Ducks(scene, loaded.ducks.blob, loaded.ducks.entries);
      if (needsDucks()) void loadDucks();
      lost = false;
      failed = false;
      ready = true;
      redrawInPlace();
      ensureLoop();
    } catch (error) {
      if (disposed || generation !== buildGeneration) return;
      console.warn("garden scene failed to build", error);
      failed = true;
    } finally {
      if (statics) closeStatics(statics);
    }
  }

  function onContextLost(event: Event) {
    event.preventDefault();
    lostEvents += 1;
    buildGeneration += 1;
    lost = true;
    ready = false;
    drawnOnce = false;
  }

  function onContextRestored() {
    restoredEvents += 1;
    lost = false;
    void build();
  }

  function record(milliseconds: number) {
    meter = { intervals: [], cpu: [], last: 0 };
    return new Promise(resolve =>
      setTimeout(() => {
        const result = meter!;
        meter = null;
        const sorted = [...result.intervals].sort((a, b) => a - b);
        const at = (q: number) =>
          sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * q))] ??
          0;
        resolve({
          frames: sorted.length,
          fps: sorted.length / (milliseconds / 1000),
          p50: at(0.5),
          p95: at(0.95),
          longest: sorted.at(-1) ?? 0,
          cpuP95: [...result.cpu].sort((a, b) => a - b)[
            Math.floor(result.cpu.length * 0.95)
          ],
          state: probeState(),
        });
      }, milliseconds),
    );
  }

  function probeState() {
    const state = clock.at();
    return {
      scene: "garden",
      picture: stillPicture ? `${stillKind} still` : "live",
      ready,
      period: current.period,
      months: current.months,
      marks,
      change: change
        ? {
            elapsed: change.elapsed,
            lead: change.lead,
            switched: change.switched,
          }
        : null,
      arriving: !!arriving,
      phase: shownPhase,
      seconds: state.seconds,
      frame: state.frame,
      light: state.light,
      duckFrame: state.duckFrame,
      heldWind,
      heldDucks,
      frames,
      decodeAhead: ducks?.readyAhead() ?? 0,
      longestFrameMs,
      memoryBytes: renderer?.memoryBytes ?? 0,
      lostEvents,
      restoredEvents,
      framing,
      canvas: canvas ? { w: canvas.width, h: canvas.height } : null,
      canvasScale: canvasScale(),
      orientationEvents,
      tilt: depthProof.tilt,
      tier,
    };
  }

  function measureNow(node: HTMLElement) {
    if (box.w === 0) box = { w: node.clientWidth, h: node.clientHeight };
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
    });
    if (host) observer.observe(host);
    const measureBar = () => {
      const bar = document.querySelector(PAGE_BAR);
      const stage = host?.getBoundingClientRect();
      const next =
        bar && stage
          ? Math.max(0, stage.bottom - bar.getBoundingClientRect().top)
          : 0;
      if (Math.abs(next - bottomInset) > 0.5) bottomInset = next;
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
    let tiltBase: [number, number] | null = null;
    let sensed = false;
    const onOrientation = (event: DeviceOrientationEvent) => {
      orientationEvents += 1;
      if (event.gamma === null || event.beta === null) return;
      if (performance.now() < simulatedUntil) return;
      sensed = true;
      tiltBase ??= [event.gamma, event.beta];
      depthProof.tilt = tiltFromAngles(event.gamma, event.beta, tiltBase);
    };
    const onPointer = (event: PointerEvent) => {
      if (sensed || event.pointerType !== "mouse") return;
      depthProof.tilt = tiltFromPointer(
        event.clientX,
        event.clientY,
        window.innerWidth,
        window.innerHeight,
      );
    };
    let press: { x: number; y: number; timer: number } | null = null;
    const onStone = (x: number, y: number) => {
      if (!framing || !host) return false;
      const rect = host.getBoundingClientRect();
      const { x0, y0, x1, y1 } = GARDEN.stone;
      const left = rect.left + framing.offsetX;
      const top = rect.top + framing.offsetY;
      return (
        x >= left + x0 * framing.scale &&
        x <= left + x1 * framing.scale &&
        y >= top + y0 * framing.scale &&
        y <= top + y1 * framing.scale
      );
    };
    const onPressStart = (event: PointerEvent) => {
      onPressEnd();
      if (!event.isPrimary || !onStone(event.clientX, event.clientY)) return;
      press = {
        x: event.clientX,
        y: event.clientY,
        timer: window.setTimeout(() => {
          depthProof.panelOpen = true;
          press = null;
        }, 900),
      };
    };
    const onPressMove = (event: PointerEvent) => {
      if (
        press &&
        Math.hypot(event.clientX - press.x, event.clientY - press.y) > 12
      ) {
        clearTimeout(press.timer);
        press = null;
      }
    };
    const onPressEnd = () => {
      if (press) clearTimeout(press.timer);
      press = null;
    };
    const onNativeTilt = (event: Event) => {
      const { gamma, beta } = (
        event as CustomEvent<{ gamma: number; beta: number }>
      ).detail;
      orientationEvents += 1;
      sensed = true;
      if (performance.now() < simulatedUntil) return;
      tiltBase ??= [gamma, beta];
      depthProof.tilt = tiltFromAngles(gamma, beta, tiltBase);
    };
    const onLeave = () => nativeTilt()?.stop();
    const onTiltRestart = () => {
      tiltBase = null;
    };
    window.addEventListener("pagehide", onLeave);
    window.addEventListener("app:resume", onTiltRestart);
    window.addEventListener("app:tilt", onNativeTilt);
    window.addEventListener("deviceorientation", onOrientation);
    window.addEventListener("pointermove", onPointer);
    window.addEventListener("pointerdown", onPressStart);
    window.addEventListener("pointermove", onPressMove);
    window.addEventListener("pointerup", onPressEnd);
    window.addEventListener("pointercancel", onPressEnd);
    removeDepthListeners = () => {
      window.removeEventListener("pagehide", onLeave);
      window.removeEventListener("app:resume", onTiltRestart);
      window.removeEventListener("app:tilt", onNativeTilt);
      nativeTilt()?.stop();
      window.removeEventListener("deviceorientation", onOrientation);
      window.removeEventListener("pointermove", onPointer);
      window.removeEventListener("pointerdown", onPressStart);
      window.removeEventListener("pointermove", onPressMove);
      window.removeEventListener("pointerup", onPressEnd);
      window.removeEventListener("pointercancel", onPressEnd);
      onPressEnd();
    };
    onVisibility();
    const intersection = new IntersectionObserver(entries => {
      onScreen = entries.some(entry => entry.isIntersecting);
    });
    if (host) intersection.observe(host);
    canvas?.addEventListener("webglcontextlost", onContextLost);
    canvas?.addEventListener("webglcontextrestored", onContextRestored);
    if (!waitingOnly) installProbe();
    void build();

    return () => {
      disposed = true;
      cancelAnimationFrame(frameHandle);
      observer.disconnect();
      window.removeEventListener(ROUTE_SETTLED, publishOuter);
      barObserver.disconnect();
      barSearch.disconnect();
      intersection.disconnect();
      document.removeEventListener("visibilitychange", onVisibility);
      removeDepthListeners();
      canvas?.removeEventListener("webglcontextlost", onContextLost);
      canvas?.removeEventListener("webglcontextrestored", onContextRestored);
      flow?.close();
      ducks?.close();
      renderer?.dispose();
      renderer = null;
      if (!waitingOnly) {
        Reflect.deleteProperty(window, "__sceneProbe");
        publishPhase("waiting");
        publishVeil(curtainAt(-1));
        publishHeldCount(null);
      }
      publishGardenFraming(null);
    };
  });
</script>

<div
  class="stage"
  aria-hidden="true"
  bind:this={host}
  {@attach measureNow}
  data-phase={shownPhase}
  data-scene="garden"
>
  <canvas bind:this={canvas} class:hidden={!!stillPicture}></canvas>
  {#if stillPicture && framing}
    {#if smallStill}
      <canvas
        class="still"
        class:pending={!markPixels}
        {@attach paintSmallStill(
          smallStill,
          () => (decodedStill = stillPicture),
        )}
        style:left="{framing.offsetX}px"
        style:top="{framing.offsetY}px"
        style:width="{GARDEN.boxes.master.w * framing.scale}px"
        style:height="{GARDEN.boxes.master.h * framing.scale}px"
        style:mask-image={stillMask}
        style:-webkit-mask-image={stillMask}
      ></canvas>
    {/if}
    <img
      class="still"
      class:pending={!markPixels}
      {@attach decodeStill(stillPicture)}
      decoding={stillDecoding(stillPicture)}
      src={stillPicture}
      alt=""
      draggable="false"
      style:left="{framing.offsetX}px"
      style:top="{framing.offsetY}px"
      style:width="{GARDEN.boxes.master.w * framing.scale}px"
      style:height="{GARDEN.boxes.master.h * framing.scale}px"
      style:mask-image={stillMask}
      style:-webkit-mask-image={stillMask}
    />
    {#if stillMarks && decodedStill === stillPicture}
      {@const [x0, y0, x1, y1] = GARDEN.marksBox}
      <canvas
        class="still-marks"
        {@attach paint(stillMarks)}
        style:left="{framing.offsetX + x0 * framing.scale}px"
        style:top="{framing.offsetY + y0 * framing.scale}px"
        style:width="{(x1 - x0) * framing.scale}px"
        style:height="{(y1 - y0) * framing.scale}px"
      ></canvas>
    {/if}
  {/if}
</div>

{#if depthProof.panelOpen && !waitingOnly}
  <div class="depth-panel" role="dialog" aria-label="Depth proof">
    {#each DEPTH_SWITCHES as [key, label] (key)}
      <label>
        <input
          type="checkbox"
          checked={depthProof.switches[key]}
          onchange={event => setDepthSwitch(key, event.currentTarget.checked)}
        />
        {label}
      </label>
    {/each}
    <button type="button" onclick={() => (depthProof.panelOpen = false)}
      >Close</button
    >
  </div>
{/if}

<style>
  .pending {
    visibility: hidden;
  }

  .depth-panel {
    position: fixed;
    left: 50%;
    bottom: calc(var(--app-safe-area-bottom, 0px) + 6rem);
    z-index: 50;
    display: grid;
    gap: 0.6rem;
    padding: 1rem 1.2rem;
    transform: translateX(-50%);
    border-radius: 0.75rem;
    background: rgb(20 20 24 / 0.92);
    color: #f2ede4;
    font-size: 1rem;
    pointer-events: auto;
  }

  .depth-panel label {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  .depth-panel input {
    width: 1.3rem;
    height: 1.3rem;
  }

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

  .still-marks {
    position: absolute;
    inset: auto;
  }
</style>
