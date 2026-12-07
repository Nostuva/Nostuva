<script module lang="ts">
  import type { Memory } from "$types";
  import type { TodoMeta } from "$lib/db/todos";
  import type { CounterEntry, CounterMeta } from "$lib/types/counters";
  import type { AutoTag, TagMeta } from "$lib/db/tags";

  export interface PagePreviewData {
    memory: Memory;
    tags: string[];
    tagMetas: Record<string, TagMeta | null>;
    autoTags: AutoTag[];
    todoMeta: TodoMeta | null;
    counterMeta: CounterMeta | null;
    counterEntries: CounterEntry[];
  }
</script>

<script lang="ts">
  import {
    keepStill,
    paintThumbnail,
    stillDecoding,
    thumbnailMissing,
    type PaintedSize,
  } from "$lib/scene/stillCache";
  import { Icon } from "$components";
  import { info as infoIcon, imagePlaceholder } from "$icons";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import { readsPdfInline } from "$lib/pdf/isPdfReader";
  import { overlayTitlebar } from "$lib/utils/titlebar";
  import { motion as motionPrefs } from "$lib/motion/prefs.svelte";
  import { sceneSettings } from "$lib/scene/sceneSettings.svelte";
  import { noteScenePrefs } from "$lib/runes/noteScenePrefs.svelte";
  import { computeCounterValue } from "$lib/db/counters";
  import { liveToday } from "$lib/scene/room/today.svelte";
  import { roomFraming } from "$lib/scene/room/framing";
  import { edgeFade } from "$lib/scene/room/renderer";
  import { openingStill, roomGoal } from "$lib/scene/room/phase";
  import { ROOM, smallStillOf, stillUrl } from "$lib/scene/room/pack";
  import {
    arrivalSeen,
    browserSeenStore,
    interludeSeen,
  } from "$lib/scene/room/seen";
  import {
    GARDEN,
    gardenStillUrl,
    smallGardenStillOf,
    loadMarkPixels,
  } from "$lib/scene/garden/pack";
  import {
    ducksPeriod,
    gardenState,
    marksOf,
    openingFor,
    shownState,
  } from "$lib/scene/garden/schedule";
  import { markOverlay } from "$lib/scene/garden/marksStill";
  import { provideStillStage, type StageBox } from "$lib/scene/stage.svelte";
  import { resolveGlowColor } from "$lib/utils/counterColors";
  import { attachmentThumbnailUrl } from "$lib/utils/attachmentUrl";
  import { heldAttachmentUrl, isSealed } from "$lib/utils/sealedAttachment";
  import {
    derivativeUrl,
    devicePixels,
    hasDerivatives,
  } from "$lib/utils/imageDerivative";
  import { getProtectedScope } from "$lib/runes/protectedScope";
  import {
    hasStoredThumbnail,
    mediaRatio,
    placeholderBox,
  } from "$lib/components/MemoryCard/mediaProps";
  import { grainTexture } from "./backgrounds/inkTextures";
  import PlainBackground from "./backgrounds/PlainBackground.svelte";
  import SealedMedia from "$lib/components/Protected/SealedMedia.svelte";
  import MemoryTopBar from "./MemoryTopBar.svelte";
  import MemoryBottomBar from "./MemoryBottomBar.svelte";
  import CounterDetail from "./CounterDetail.svelte";
  import LinkDetail from "./LinkDetail.svelte";
  import FileDetail from "./FileDetail.svelte";
  import VoiceDetail from "./VoiceDetail.svelte";
  import NotePagePreview from "./NotePagePreview.svelte";

  let { data }: { data: PagePreviewData } = $props();

  const memory = $derived(data.memory);
  const counterMeta = $derived(data.counterMeta);
  const isNote = $derived(memory.type === "note");
  const isMedia = $derived(memory.type === "image" || memory.type === "video");
  const pdfReader = $derived(readsPdfInline(memory));
  const immersive = $derived(
    !pdfReader &&
      formFactor.short &&
      ["image", "video", "document"].includes(memory.type),
  );
  const floorChrome = $derived(
    memory.type === "counter" &&
      (counterMeta?.kind === "decrease" ||
        counterMeta?.kind === "increase_auto"),
  );
  const isPinned = $derived(!!memory.is_pinned);
  const peekDock = $derived({
    isPinned,
    isPinning: false,
    infoOpen: false,
    onTogglePin: () => {},
    onInfo: () => {},
  });

  const converted = $derived(
    counterMeta?.kind === "increase_auto" &&
      counterMeta.origin_kind === "decrease",
  );
  const scene = $derived.by(() => {
    if (memory.type !== "counter" || !counterMeta) return null;
    if (counterMeta.kind === "increase_manual") return "pond";
    if (counterMeta.kind === "decrease" || converted) return "room";
    return "garden";
  });

  const today = liveToday(() => counterMeta?.timezone ?? null);
  const count = $derived(
    counterMeta ? computeCounterValue(counterMeta, today.value) : 0,
  );
  const moving = $derived(
    sceneSettings.enabled &&
      !motionPrefs.reduced &&
      sceneSettings.motion !== "still",
  );
  const store = browserSeenStore();

  const interludeDue = $derived(
    converted &&
      moving &&
      !interludeSeen(store, memory.id, counterMeta?.origin_target_date ?? null),
  );
  const roomStill = $derived.by(() => {
    if (scene !== "room" || !counterMeta) return null;
    const undated = !counterMeta.target_date;
    const goal = roomGoal({
      undated: undated && !converted,
      count: converted ? 0 : count,
      seen: converted || arrivalSeen(store, memory.id, counterMeta.target_date),
      motion: moving,
      castFailed: false,
      waitingOnly: false,
    });
    const kind = openingStill(goal, converted, interludeDue);
    return kind ? stillUrl(kind) : null;
  });

  const garden = $derived.by(() => {
    if (scene !== "garden" || !counterMeta) return null;
    const start = counterMeta.start_date;
    const current = gardenState(count, start ?? today.value, today.value);
    const shown = start ? shownState(store, memory.id, start) : null;
    const opening = moving ? openingFor(shown, current) : null;
    if (opening?.kind === "dim")
      return {
        current,
        ducks: ducksPeriod(opening.from),
        heldCount: opening.from.count,
      };
    const ducks = opening?.kind === "arrival" ? false : ducksPeriod(current);
    return { current, ducks, heldCount: null };
  });

  let markPixels = $state<ImageData[] | null>(null);
  $effect(() => {
    if (!garden || markPixels) return;
    loadMarkPixels()
      .then(pixels => (markPixels = pixels))
      .catch(error => console.warn("garden marks failed to load", error));
  });
  const marks = $derived(
    garden && markPixels
      ? markOverlay(markPixels, garden.ducks, marksOf(garden.current))
      : null,
  );

  $effect(() => {
    if (scene === "room") void import("./backgrounds/RoomStage.svelte");
    if (scene === "garden") void import("./backgrounds/GardenStage.svelte");
  });

  let root = $state<HTMLElement>();
  let innerWidth = $state(window.innerWidth);
  let innerHeight = $state(window.innerHeight);
  let box = $state<StageBox>({
    left: 0,
    top: 0,
    width: window.innerWidth,
    height: window.innerHeight,
  });
  let bottomInset = $state(0);

  $effect(() => {
    const page = root;
    if (!page || !scene) return;
    const bar = page.querySelector("[data-memory-bottom-bar]");
    function measure() {
      const rect = page!.getBoundingClientRect();
      if (rect.width !== box.width || rect.height !== box.height)
        box = { left: 0, top: 0, width: rect.width, height: rect.height };
      bottomInset = bar
        ? Math.max(0, rect.bottom - bar.getBoundingClientRect().top)
        : 0;
    }
    const observer = new ResizeObserver(measure);
    observer.observe(page);
    if (bar) observer.observe(bar);
    return () => observer.disconnect();
  });

  const sceneBoxes = $derived(
    scene === "room" ? ROOM.boxes : scene === "garden" ? GARDEN.boxes : null,
  );
  const framing = $derived(
    sceneBoxes
      ? roomFraming(
          { w: box.width, h: box.height },
          sceneBoxes,
          { w: innerWidth, h: innerHeight },
          bottomInset,
        )
      : null,
  );
  const still = $derived(
    scene === "room"
      ? roomStill
      : garden
        ? gardenStillUrl(garden.ducks ? "resting" : "waiting")
        : null,
  );
  const smallStill = $derived(smallStillOf(still) ?? smallGardenStillOf(still));
  let decodedStill = $state<string | null>(null);
  const stillShown = $derived(!!still && decodedStill === still);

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

  const stillMask = $derived.by(() => {
    if (!framing || !sceneBoxes) return null;
    const width = sceneBoxes.master.w * framing.scale;
    const left = edgeFade(width, framing.offsetX);
    const right = edgeFade(width, box.width - framing.offsetX - width);
    if (left <= 0 && right <= 0) return null;
    return `linear-gradient(to right, transparent 0, #000 ${left}px, #000 calc(100% - ${right}px), transparent 100%)`;
  });

  provideStillStage({
    get box() {
      return box;
    },
    get framing() {
      return scene === "room" ? framing : null;
    },
    get gardenFraming() {
      return scene === "garden" ? framing : null;
    },
    get heldCount() {
      return garden?.heldCount ?? null;
    },
    phase: "waiting",
    veil: { stage: "done", darkness: 0, cover: 0 },
  });

  const detailProps = $derived({
    memory,
    tags: data.tags,
    tagMetas: data.tagMetas,
    autoTags: data.autoTags,
    todoMeta: data.todoMeta,
  });
  const primaryAttachment = $derived(memory.attachments?.[0]);
  const sealed = $derived(isSealed(primaryAttachment));
  const insideProtectedScope = !!getProtectedScope();
  const picture = $derived(
    memory.type === "video"
      ? null
      : primaryAttachment
        ? hasDerivatives(primaryAttachment, insideProtectedScope)
          ? derivativeUrl(
              primaryAttachment.id,
              "contain",
              devicePixels(window.innerWidth),
              devicePixels(window.innerHeight),
            )
          : heldAttachmentUrl(primaryAttachment)
        : memory.source_url,
  );
  const mediaThumbnail = $derived.by(() => {
    if (memory.type !== "image" && memory.type !== "video") return null;
    if (!hasStoredThumbnail(primaryAttachment, false)) return null;
    const url = attachmentThumbnailUrl(primaryAttachment!.id);
    return thumbnailMissing(url) ? null : url;
  });
  let thumbnailFailed = $state<string | null>(null);
  let pictureBox = $state<PaintedSize | null>(null);
  let fullShown = $state(false);

  function fitPicture(size: PaintedSize, node: HTMLCanvasElement) {
    const room = node.parentElement;
    if (!room) return;
    const room_ = { w: room.clientWidth, h: room.clientHeight };
    pictureBox =
      placeholderBox(primaryAttachment, size, room_) ?? fitWithin(size, room_);
  }

  function fitWithin(size: PaintedSize, room: PaintedSize): PaintedSize {
    const scale = Math.min(room.w / size.w, room.h / size.h);
    return { w: Math.round(size.w * scale), h: Math.round(size.h * scale) };
  }

  function revealFull(node: HTMLImageElement) {
    let live = true;
    node.decode().then(
      () => {
        if (live) fullShown = true;
      },
      () => {},
    );
    return () => {
      live = false;
    };
  }

  const documentStill = $derived(
    memory.type === "document" && primaryAttachment && !sealed
      ? attachmentThumbnailUrl(primaryAttachment.id)
      : null,
  );

  function paint(image: ImageData) {
    return (node: HTMLCanvasElement) => {
      node.width = image.width;
      node.height = image.height;
      node.getContext("2d")?.putImageData(image, 0, 0);
    };
  }

  function hide(event: Event) {
    (event.currentTarget as HTMLElement).style.visibility = "hidden";
  }
</script>

<svelte:window bind:innerWidth bind:innerHeight />

<div class="page-preview" bind:this={root} inert aria-hidden="true">
  {#if scene === "room" || scene === "garden"}
    <div class="stage">
      {#if still && framing && sceneBoxes}
        {#if smallStill}
          <img
            class="still"
            class:pending={scene === "garden" && !markPixels}
            src={smallStill}
            decoding="sync"
            {@attach decodeStill(still)}
            alt=""
            draggable="false"
            style:left="{framing.offsetX}px"
            style:top="{framing.offsetY}px"
            style:width="{sceneBoxes.master.w * framing.scale}px"
            style:height="{sceneBoxes.master.h * framing.scale}px"
            style:mask-image={stillMask}
            style:-webkit-mask-image={stillMask}
          />
        {/if}
        <img
          class="still"
          class:pending={scene === "garden" && !markPixels}
          {@attach decodeStill(still)}
          decoding={stillDecoding(still)}
          src={still}
          alt=""
          draggable="false"
          style:left="{framing.offsetX}px"
          style:top="{framing.offsetY}px"
          style:width="{sceneBoxes.master.w * framing.scale}px"
          style:height="{sceneBoxes.master.h * framing.scale}px"
          style:mask-image={stillMask}
          style:-webkit-mask-image={stillMask}
        />
        {#if marks}
          {@const [x0, y0, x1, y1] = GARDEN.marksBox}
          <canvas
            class="still-marks"
            class:pending={!stillShown}
            {@attach paint(marks)}
            style:left="{framing.offsetX + x0 * framing.scale}px"
            style:top="{framing.offsetY + y0 * framing.scale}px"
            style:width="{(x1 - x0) * framing.scale}px"
            style:height="{(y1 - y0) * framing.scale}px"
          ></canvas>
        {/if}
      {/if}
    </div>
  {:else if scene === "pond"}
    <div
      class="pond"
      style:--glow={resolveGlowColor(counterMeta?.glow_color)}
    ></div>
  {:else if isNote && noteScenePrefs.enabled}
    <div class="note-scene" style:--grain="url({grainTexture(26)})"></div>
  {:else}
    <PlainBackground />
  {/if}

  <section
    class={[
      "safe-area-inset-padding relative z-10 flex size-full flex-col overflow-hidden",
      isNote ? "note-surface" : !pdfReader && "px-4",
    ]}
    style:padding-bottom={pdfReader ? "0" : undefined}
    style:padding-top={pdfReader && overlayTitlebar ? "0" : undefined}
    style:--pdf-top-inset={pdfReader && overlayTitlebar && formFactor.compact
      ? "48px"
      : undefined}
  >
    {#if !isNote && !pdfReader}
      <MemoryTopBar
        {isPinned}
        overlay={immersive}
        afterBookmark={immersive ? immersiveInfo : undefined}
        backOnly={floorChrome}
      />
    {/if}
    <article
      class={[
        "flex w-full flex-1 text-[#E4E4E7]",
        isNote ? "min-h-0 overflow-clip" : !floorChrome && "overflow-hidden",
      ]}
    >
      {#if isNote}
        <NotePagePreview {memory} tags={data.tags} {isPinned} />
      {:else if memory.type === "counter" && counterMeta}
        <CounterDetail
          {...detailProps}
          {counterMeta}
          counterEntries={data.counterEntries}
          dock={floorChrome ? peekDock : undefined}
          peek
        />
      {:else if isMedia}
        <div
          class="relative flex h-full w-full items-center justify-center self-center"
        >
          {#if sealed}
            <SealedMedia
              ratio="4 / 3"
              class="relative z-10 max-h-full max-w-full rounded-3xl"
            />
          {:else if mediaThumbnail && thumbnailFailed !== mediaThumbnail}
            <canvas
              {@attach paintThumbnail(
                mediaThumbnail,
                fitPicture,
                () => (thumbnailFailed = mediaThumbnail),
              )}
              class="relative z-10 rounded-3xl"
              class:invisible={!pictureBox}
              style:width={pictureBox ? `${pictureBox.w}px` : undefined}
              style:height={pictureBox ? `${pictureBox.h}px` : undefined}
            ></canvas>
            {#if memory.type === "image" && picture && pictureBox}
              <img
                src={picture}
                alt=""
                draggable="false"
                {@attach revealFull}
                class="absolute inset-0 z-10 m-auto rounded-3xl object-contain ring-1 ring-white/10 select-none"
                class:opacity-0={!fullShown}
                style:width="{pictureBox.w}px"
                style:height="{pictureBox.h}px"
              />
            {/if}
          {:else if picture}
            <img
              src={picture}
              alt=""
              draggable="false"
              class={[
                "relative z-10 max-h-full max-w-full rounded-3xl object-contain select-none",
                memory.type === "image" && "ring-1 ring-white/10",
              ]}
            />
          {:else if memory.type === "video"}
            <div
              aria-hidden="true"
              class="video-placeholder w-full max-w-md rounded-3xl bg-white/5 ring-1 ring-white/10"
              style:aspect-ratio={mediaRatio(memory)}
            ></div>
          {:else if memory.type === "image"}
            <div class="text-center text-white/50">
              <Icon icon={imagePlaceholder} class="mx-auto mb-2 h-16 w-16" />
              <p class="text-sm">Can't find this media</p>
            </div>
          {/if}
        </div>
      {:else if memory.type === "link"}
        <LinkDetail {...detailProps} />
      {:else if memory.type === "voice" || memory.type === "audio"}
        <VoiceDetail {...detailProps} peek />
      {:else if pdfReader}
        <div class="reader" class:with-row={!formFactor.compact}>
          {#if documentStill && thumbnailFailed !== documentStill}
            <canvas
              class="reader-page"
              {@attach paintThumbnail(
                documentStill,
                undefined,
                () => (thumbnailFailed = documentStill),
              )}
            ></canvas>
          {/if}
        </div>
      {:else if memory.type === "document"}
        <div class="flex h-full w-full items-start justify-center">
          {#if documentStill}
            <img
              src={documentStill}
              alt=""
              draggable="false"
              class="max-h-full max-w-full object-contain"
              onerror={hide}
            />
          {/if}
        </div>
      {:else}
        <FileDetail {...detailProps} />
      {/if}
    </article>

    {#if !isNote && !immersive && !floorChrome && !pdfReader}
      <MemoryBottomBar
        {memory}
        {counterMeta}
        infoOpen={false}
        calendarOpen={false}
      />
    {/if}
  </section>

  {#if interludeDue}
    <div class="curtain"></div>
  {/if}
</div>

{#snippet immersiveInfo()}
  <span
    class="flex size-11 items-center justify-center border border-(--nk-amber)/30 text-(--nk-amber)"
  >
    <Icon icon={infoIcon} class="size-5" />
  </span>
{/snippet}

<style>
  .reader {
    width: 100%;
    height: 100%;
    overflow: hidden;
    padding-top: calc(8px + var(--pdf-top-inset, 0px));
  }

  .reader.with-row {
    padding-top: calc(56px + var(--pdf-top-inset, 0px));
  }

  .reader-page {
    display: block;
    width: calc(100% - 7px);
    height: auto;
    max-width: none;
    margin: 16px auto;
    border-radius: 14px;
    background: #fff;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.3);
  }

  .pending {
    visibility: hidden;
  }

  .page-preview {
    position: absolute;
    inset: 0;
    overflow: hidden;
    background: var(--nk-base, #09090b);
  }

  .page-preview :global(*) {
    animation: none !important;
    transition: none !important;
  }

  .page-preview :global([style*="view-transition-name"]) {
    view-transition-name: none !important;
  }

  .stage,
  .pond,
  .note-scene,
  .curtain {
    position: absolute;
    inset: 0;
    z-index: 0;
    overflow: hidden;
  }

  .stage,
  .curtain {
    background: #000;
  }

  .curtain {
    z-index: 20;
  }

  .still,
  .still-marks {
    position: absolute;
    max-width: none;
  }

  .pond {
    background:
      radial-gradient(
        ellipse 80% 32% at 50% 38%,
        color-mix(in srgb, var(--glow) 19%, transparent) 0%,
        color-mix(in srgb, var(--glow) 14%, transparent) 18%,
        color-mix(in srgb, var(--glow) 8%, transparent) 38%,
        color-mix(in srgb, var(--glow) 3.5%, transparent) 58%,
        color-mix(in srgb, var(--glow) 1%, transparent) 78%,
        transparent 100%
      ),
      radial-gradient(
        ellipse 120% 40% at 50% 104%,
        rgb(18 40 52 / 0.33) 0%,
        rgb(18 40 52 / 0.1) 50%,
        transparent 100%
      ),
      linear-gradient(180deg, rgb(5 8 13) 0%, rgb(7 11 18) 46%, rgb(6 10 16));
  }

  .note-scene {
    background: var(--nk-base);
  }

  .note-scene::after {
    content: "";
    position: absolute;
    inset: 0;
    background-image: var(--grain);
    background-size: 192px 192px;
    opacity: 0.5;
  }

  .note-surface {
    box-sizing: border-box;
    height: var(--app-usable-viewport-height, 100dvh);
    padding-bottom: max(
      var(--app-safe-area-bottom),
      var(--app-keyboard-overlap-height, env(keyboard-inset-height, 0px)),
      var(--note-panel-height, 0px)
    );
  }
</style>
