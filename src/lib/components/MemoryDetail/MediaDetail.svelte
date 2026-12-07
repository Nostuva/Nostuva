<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { mediaPrefs, loadMediaPrefs } from "$lib/runes/mediaPrefs.svelte";
  import ImageGlow from "./ImageGlow.svelte";
  import VideoGlow from "./VideoGlow.svelte";
  import { imagePlaceholder } from "$lib/assets/icons";
  import type { MemoryDetailProps, MemoryColor } from "$types";
  import { heldAttachmentUrl, isSealed } from "$lib/utils/sealedAttachment";
  import SealedMedia from "$lib/components/Protected/SealedMedia.svelte";
  import { bindDetailVideoSource } from "$lib/utils/videoSource";
  import { memoryStore } from "$lib/memoryStore";
  import { watchVideoStart } from "$lib/utils/videoStartWatch";
  import { warn } from "@tauri-apps/plugin-log";
  import VideoUnplayable from "./VideoUnplayable.svelte";
  import ZoomControls from "./ZoomControls.svelte";
  import { createImageZoom, type ImageZoomState } from "./imageZoom";
  import { attachZoomGestures, panKey, zoomKey } from "$lib/utils/zoomGestures";
  import { keepFullSizeDecoded } from "$lib/utils/imageWarmup";
  import { afterPaint } from "$lib/utils/afterPaint";
  import { attachmentThumbnailUrl } from "$lib/utils/attachmentUrl";
  import {
    derivativeUrl,
    devicePixels,
    hasDerivatives,
  } from "$lib/utils/imageDerivative";
  import {
    fitInto,
    hasStoredThumbnail,
    placeholderBox,
  } from "$lib/components/MemoryCard/mediaProps";
  import { getProtectedScope } from "$lib/runes/protectedScope";
  import {
    paintThumbnail,
    thumbnailMissing,
    type PaintedSize,
  } from "$lib/scene/stillCache";

  import type { PlaybackFacts } from "./sections/infoMetadata";

  let {
    memory,
    onPlaybackFacts,
  }: MemoryDetailProps & { onPlaybackFacts?: (facts: PlaybackFacts) => void } =
    $props();
  const store = memoryStore();
  $effect(() => {
    void loadMediaPrefs().catch(error =>
      warn(`Could not load media preferences: ${error}`),
    );
  });
  const wipedOnRelock = store.sealed ? "" : undefined;

  const primaryAttachment = $derived(memory.attachments?.[0]);
  const isVideo = $derived(memory.type === "video");
  const sealed = $derived(isSealed(primaryAttachment));
  let video = $state<HTMLVideoElement>();
  let unplayable = $state(false);
  let slowToStart = $state(false);
  const insideProtectedScope = !!getProtectedScope();
  const poster = $derived.by(() => {
    if (
      !isVideo ||
      !hasStoredThumbnail(primaryAttachment, insideProtectedScope)
    )
      return undefined;
    const url = attachmentThumbnailUrl(primaryAttachment!.id);
    return thumbnailMissing(url) ? undefined : url;
  });
  let posterSize = $state<PaintedSize | null>(null);
  let posterBox = $state<{ w: number; h: number } | null>(null);
  let posterFailed = $state(false);
  let metadataLoaded = $state(false);
  let firstFrame = $state(false);

  function fitPlaceholder(node: HTMLDivElement) {
    const room = node.parentElement;
    if (!room) return;
    const { width, height } = primaryAttachment ?? {};
    const box = fitInto(
      width && height ? { w: width, h: height } : { w: 16, h: 9 },
      { w: room.clientWidth, h: room.clientHeight },
    );
    if (!box) return;
    node.style.width = `${box.w}px`;
    node.style.height = `${box.h}px`;
  }
  const shaped = $derived(
    !poster || !!posterBox || posterFailed || metadataLoaded,
  );

  function fitPoster(room = stage) {
    if (!posterSize || !room) return;
    posterBox = fitInto(posterSize, {
      w: room.clientWidth,
      h: room.clientHeight,
    });
  }

  $effect(() => {
    if (!posterSize || !stage) return;
    fitPoster();
    const observer = new ResizeObserver(() => fitPoster());
    observer.observe(stage);
    return () => observer.disconnect();
  });

  let image = $state<HTMLImageElement>();
  let loadedUrl = $state("");
  let fallbackPalette = $state<{ url: string; colors: MemoryColor[] }>({
    url: "",
    colors: [],
  });

  const mediaUrl = $derived.by(() => {
    if (primaryAttachment) {
      return heldAttachmentUrl(primaryAttachment);
    }
    if (memory.source_url) return memory.source_url;
    if (memory.payload_json) {
      try {
        const payload = JSON.parse(memory.payload_json);
        return payload.url || payload.path || null;
      } catch {
        return null;
      }
    }
    return null;
  });

  // At fit the page shows a copy at least as large as the window's device pixels; the original
  // is fetched and decoded only once the picture is zoomed past fit.
  let windowPeak = $state({ w: window.innerWidth, h: window.innerHeight });
  function growWindowPeak() {
    if (window.innerWidth > windowPeak.w || window.innerHeight > windowPeak.h) {
      windowPeak = {
        w: Math.max(windowPeak.w, window.innerWidth),
        h: Math.max(windowPeak.h, window.innerHeight),
      };
    }
  }
  let copyFailed = $state<string | null>(null);
  const fitUrl = $derived(
    !isVideo &&
      mediaUrl &&
      copyFailed !== mediaUrl &&
      hasDerivatives(primaryAttachment, insideProtectedScope)
      ? derivativeUrl(
          primaryAttachment!.id,
          "contain",
          devicePixels(windowPeak.w),
          devicePixels(windowPeak.h),
        )
      : mediaUrl,
  );
  let originalWanted = $state<string | null>(null);
  let originalReady = $state<string | null>(null);
  const displayUrl = $derived(
    originalReady && originalReady === mediaUrl ? mediaUrl : fitUrl,
  );

  // The copy holds at least the fitted size in device pixels; the original is wanted once the
  // zoom asks for more pixels than the copy has.
  $effect(() => {
    if (!zoom.zoomed || fitUrl === mediaUrl || !image?.naturalWidth) return;
    const shown = (zoom.percent / 100) * devicePixels(image.offsetWidth);
    if (shown > image.naturalWidth) originalWanted = mediaUrl;
  });

  $effect(() => {
    const url = originalWanted;
    if (!url || url !== mediaUrl || originalReady === url) return;
    const loader = new Image();
    loader.crossOrigin = "anonymous";
    loader.src = url;
    let live = true;
    loader.decode().then(
      () => {
        if (live) originalReady = url;
      },
      () => {},
    );
    return () => {
      live = false;
      loader.removeAttribute("src");
    };
  });

  function handleImageError() {
    if (displayUrl !== mediaUrl && mediaUrl) copyFailed = mediaUrl;
  }

  function sourceWidth(): number | undefined {
    if (!image?.naturalWidth) return undefined;
    const { width, height } = primaryAttachment ?? {};
    const long = Math.max(width ?? 0, height ?? 0);
    const shown = Math.max(image.naturalWidth, image.naturalHeight);
    return long > shown
      ? (image.naturalWidth * long) / shown
      : image.naturalWidth;
  }

  const imageThumbnail = $derived(
    !isVideo && hasStoredThumbnail(primaryAttachment, insideProtectedScope)
      ? attachmentThumbnailUrl(primaryAttachment!.id)
      : null,
  );
  let thumbnailBox = $state<{ w: number; h: number } | null>(null);
  let thumbnailFailed = $state<string | null>(null);
  let shownFull = $state<string | null>(null);
  let retiredThumbnail = $state<string | null>(null);
  const underlay = $derived(
    imageThumbnail && thumbnailFailed !== imageThumbnail
      ? imageThumbnail
      : null,
  );
  const holdingFull = $derived(!!underlay && shownFull !== mediaUrl);

  // The canvas outlives a page turn, so it is only this image's thumbnail once
  // this image's thumbnail has been painted into it.
  let paintedThumbnail: { node: HTMLCanvasElement; url: string } | null = null;

  function fitThumbnailOf(url: string) {
    return (size: PaintedSize, node: HTMLCanvasElement) => {
      paintedThumbnail = { node, url };
      fitThumbnail(size, node);
    };
  }

  function fitThumbnail(size: PaintedSize, node: HTMLCanvasElement) {
    const room = node.parentElement;
    if (!room) return;
    thumbnailBox = placeholderBox(primaryAttachment, size, {
      w: room.clientWidth,
      h: room.clientHeight,
    });
  }

  // `source` (the copy, or the original after a fallback or a zoom) decoding reveals `media`.
  function revealWhenDecoded(source: string, media: string) {
    return (node: HTMLImageElement) => {
      void source;
      let live = true;
      node.decode().then(
        () => {
          if (live) shownFull = media;
        },
        () => {},
      );
      return () => {
        live = false;
      };
    };
  }

  $effect(() => {
    if (!underlay || shownFull !== mediaUrl) return;
    const retiring = underlay;
    // The full picture may still be rastering in tiles, so the thumbnail stays under it a moment longer.
    const timer = setTimeout(() => (retiredThumbnail = retiring), 300);
    return () => clearTimeout(timer);
  });

  // The glow creates a WebGL context and samples the picture: about 60 ms on
  // the main thread. It fades in anyway, so it starts once the picture is up.
  let glowFor = $state<string | null>(null);
  $effect(() => {
    if (shownFull !== mediaUrl) return;
    const url = mediaUrl;
    let live = true;
    void afterPaint().then(() => {
      if (live) glowFor = url;
    });
    return () => {
      live = false;
    };
  });

  const glowColors = $derived(
    memory.colors?.length
      ? memory.colors
      : fallbackPalette.url === mediaUrl
        ? fallbackPalette.colors
        : [],
  );

  $effect(() => {
    if (!isVideo || !video || !mediaUrl || sealed) return;
    unplayable = false;
    slowToStart = false;
    const stopWatching = watchVideoStart(
      video,
      () => (slowToStart = true),
      () => (slowToStart = false),
    );
    const failed = (error: unknown) =>
      warn(
        store.sealed
          ? "Protected video failed to load"
          : `Video detail failed to load: ${String(error)}`,
      );
    const unbind = primaryAttachment
      ? store.media.bindVideo(video, primaryAttachment, failed)
      : bindDetailVideoSource(video, mediaUrl, failed);
    return () => {
      stopWatching();
      unbind();
    };
  });

  function readImagePalette(img: CanvasImageSource): MemoryColor[] {
    try {
      const sample = document.createElement("canvas");
      sample.width = sample.height = 48;
      const ctx = sample.getContext("2d", { willReadFrequently: true });
      if (!ctx) return [];
      ctx.drawImage(img, 0, 0, 48, 48);
      const { data } = ctx.getImageData(0, 0, 48, 48);
      const buckets = new Map<number, { sum: number[]; area: number }>();
      let total = 0;
      for (let i = 0; i < data.length; i += 4) {
        if (data[i + 3] < 16) continue;
        const area = data[i + 3] / 255;
        const key =
          ((data[i] >> 3) << 10) |
          ((data[i + 1] >> 3) << 5) |
          (data[i + 2] >> 3);
        const bucket = buckets.get(key) ?? { sum: [0, 0, 0], area: 0 };
        for (let channel = 0; channel < 3; channel++)
          bucket.sum[channel] += data[i + channel] * area;
        bucket.area += area;
        total += area;
        buckets.set(key, bucket);
      }
      const palette = Array.from(buckets.values(), bucket => {
        const rgb = bucket.sum.map(channel =>
          Math.round(channel / bucket.area),
        );
        return {
          hex: `#${rgb.map(channel => channel.toString(16).padStart(2, "0")).join("")}`,
          weight: bucket.area / total,
          lightness: rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722,
        };
      }).sort((a, b) => b.weight - a.weight);
      const dominant = palette.slice(0, 12);
      const brightest = palette.reduce(
        (best, color) => (color.lightness > best.lightness ? color : best),
        palette[0],
      );
      if (brightest && !dominant.includes(brightest)) dominant.push(brightest);
      return dominant.map(({ hex, weight }) => ({ hex, weight }));
    } catch {
      return [];
    }
  }

  function handleImageLoad(e: Event) {
    const img = e.currentTarget as HTMLImageElement;
    loadedUrl = mediaUrl;
    imageZoom.prepare();
    if (memory.colors?.length || fallbackPalette.url === mediaUrl) return;
    const url = mediaUrl;
    // Drawing the picture before it is decoded decodes all of it on the main
    // thread (50 ms for a 3200 px copy), holding back the thumbnail's frame.
    // The thumbnail has the same colours; without one, wait for the decode.
    const thumbnail = paintedThumbnail;
    if (thumbnail?.url === underlay && thumbnail.node.isConnected) {
      fallbackPalette = { url, colors: readImagePalette(thumbnail.node) };
      return;
    }
    img.decode().then(
      () => {
        if (url === mediaUrl && fallbackPalette.url !== url)
          fallbackPalette = { url, colors: readImagePalette(img) };
      },
      () => {},
    );
  }

  let stage = $state<HTMLDivElement>();
  let zoom = $state<ImageZoomState>({
    zoomed: false,
    engaged: false,
    percent: 100,
  });
  const zoomable = $derived(!isVideo && !sealed && !!mediaUrl);
  const imageZoom = createImageZoom({
    stage: () => stage,
    image: () => image,
    sourceWidth,
    changed: state => (zoom = state),
  });

  function outsideZoomControls(event: Event) {
    return !(event.target as Element | null)?.closest("[data-zoom-ui]");
  }

  $effect(() => {
    if (!stage || !zoomable) return;
    const detach = attachZoomGestures(stage, imageZoom.sink, {
      touchPan: true,
      mouseDrag: outsideZoomControls,
      doubleTap: outsideZoomControls,
    });
    const observer = new ResizeObserver(() => imageZoom.resize());
    observer.observe(stage);
    return () => {
      detach();
      observer.disconnect();
      imageZoom.destroy();
    };
  });

  $effect(() => {
    void memory.id;
    void mediaUrl;
    imageZoom.reset(false);
  });

  $effect(() => {
    if (!image || !zoomable || loadedUrl !== mediaUrl) return;
    return keepFullSizeDecoded(image);
  });

  function handleKeydown(event: KeyboardEvent) {
    if (!zoomable) return;
    const key = zoomKey(event);
    if (key) {
      event.preventDefault();
      if (key === "reset") imageZoom.reset();
      else imageZoom.step(key === "in" ? 1 : -1);
      return;
    }
    const direction = zoom.zoomed ? panKey(event) : null;
    if (!direction) return;
    event.preventDefault();
    imageZoom.nudge(direction);
  }
</script>

<svelte:window onkeydowncapture={handleKeydown} onresize={growWindowPeak} />

<div
  bind:this={stage}
  class="relative flex h-full w-full items-center justify-center self-center"
  class:overflow-hidden={isVideo || zoom.engaged}
  class:rounded-3xl={zoom.engaged}
  class:touch-none={zoomable}
  class:cursor-grab={zoom.zoomed}
  data-owns-swipe={zoom.zoomed || undefined}
>
  {#if sealed}
    <SealedMedia
      ratio="4 / 3"
      class="relative z-10 max-h-full max-w-full rounded-3xl"
    />
  {:else if mediaUrl}
    {#if !isVideo && mediaPrefs.ready && mediaPrefs.get("imageLights") && image && loadedUrl === mediaUrl && glowFor === mediaUrl && glowColors.length > 0}
      {#key mediaUrl}
        <ImageGlow colors={glowColors} {image} dimmed={zoom.engaged} />
      {/key}
    {:else if isVideo && mediaPrefs.ready && mediaPrefs.get("videoLights") && video && primaryAttachment}
      {#key mediaUrl}
        <VideoGlow {video} />
      {/key}
    {/if}

    {#if isVideo}
      {#if poster}
        <canvas
          {@attach paintThumbnail(
            poster,
            (size, node) => {
              posterSize = size;
              fitPoster(node.parentElement as HTMLDivElement);
            },
            () => (posterFailed = true),
          )}
          aria-hidden="true"
          class="video-poster rounded-3xl"
          class:invisible={!posterBox}
          style:width={posterBox ? `${posterBox.w}px` : undefined}
          style:height={posterBox ? `${posterBox.h}px` : undefined}
        ></canvas>
      {/if}
      {#if !poster && !firstFrame}
        <div
          aria-hidden="true"
          class="video-placeholder absolute inset-0 m-auto rounded-3xl bg-white/5 ring-1 ring-white/10"
          {@attach fitPlaceholder}
        ></div>
      {/if}
      <video
        bind:this={video}
        data-protected-media={wipedOnRelock}
        controls
        {poster}
        preload="metadata"
        onloadedmetadata={event => {
          metadataLoaded = true;
          const video = event.currentTarget;
          onPlaybackFacts?.({
            memoryId: memory.id,
            duration: video.duration * 1000,
            width: video.videoWidth,
            height: video.videoHeight,
          });
        }}
        onloadeddata={() => (firstFrame = true)}
        crossorigin={primaryAttachment ? "anonymous" : undefined}
        onerror={() => (unplayable = true)}
        style="view-transition-name: memory-{memory.id};"
        class="relative z-10 max-h-full max-w-full rounded-3xl object-contain"
        class:invisible={!shaped}
        style:width={posterBox ? `${posterBox.w}px` : undefined}
        style:height={posterBox ? `${posterBox.h}px` : undefined}
      >
        <track kind="captions" />
      </video>
      {#if unplayable || slowToStart}
        <VideoUnplayable
          attachmentId={primaryAttachment?.id}
          slow={slowToStart && !unplayable}
        />
      {/if}
    {:else}
      {#if underlay && retiredThumbnail !== underlay}
        <canvas
          {@attach paintThumbnail(
            underlay,
            fitThumbnailOf(underlay),
            () => (thumbnailFailed = underlay),
          )}
          aria-hidden="true"
          class:invisible={!thumbnailBox}
          style:width={thumbnailBox ? `${thumbnailBox.w}px` : undefined}
          style:height={thumbnailBox ? `${thumbnailBox.h}px` : undefined}
          class="media-thumbnail absolute inset-0 m-auto rounded-3xl"
        ></canvas>
      {/if}
      <img
        bind:this={image}
        data-protected-media={wipedOnRelock}
        src={displayUrl}
        decoding="async"
        {@attach revealWhenDecoded(displayUrl, mediaUrl)}
        style:width={holdingFull && thumbnailBox
          ? `${thumbnailBox.w}px`
          : undefined}
        style:height={holdingFull && thumbnailBox
          ? `${thumbnailBox.h}px`
          : undefined}
        crossorigin={primaryAttachment ? "anonymous" : undefined}
        alt={memory.title || "Image"}
        onload={handleImageLoad}
        onerror={handleImageError}
        draggable="false"
        style="view-transition-name: memory-{memory.id};"
        class="media-image relative z-10 max-h-full max-w-full rounded-3xl object-contain ring-1 ring-white/10 select-none"
        class:opacity-0={holdingFull}
        class:zoomed-image={zoom.engaged}
      />
      {#if zoomable}
        <ZoomControls
          percent={zoom.percent}
          zoomed={zoom.zoomed}
          onIn={() => imageZoom.step(1)}
          onOut={() => imageZoom.step(-1)}
          onReset={() => imageZoom.reset()}
        />
      {/if}
    {/if}
  {:else}
    <div class="text-center text-white/50">
      <Icon icon={imagePlaceholder} class="mx-auto mb-2 h-16 w-16" />
      <p class="text-sm">Can't find this media</p>
    </div>
  {/if}
</div>

<style>
  .video-poster {
    position: absolute;
    top: 50%;
    left: 50%;
    max-width: none;
    transform: translate(-50%, -50%);
  }

  .media-image {
    transition: border-radius 160ms ease-out;
  }
  .media-image.zoomed-image {
    border-radius: 0;
    box-shadow: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .media-image {
      transition: none;
    }
  }
</style>
