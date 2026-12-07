<script lang="ts" module>
  import type { ImageInspectRequest } from "./noteImageView";
  import type { FileInspectRequest } from "../FileAttachmentExtension.svelte";

  export type InspectRequest = ImageInspectRequest | FileInspectRequest;
</script>

<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { error as logError } from "@tauri-apps/plugin-log";
  import Icon from "$lib/components/Icon.svelte";
  import {
    close,
    externalLink,
    fileArchive,
    fileDocument,
    filePdf,
  } from "$lib/assets/icons";
  import { portal } from "$lib/attachments/portal";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { attachmentUrl, loadVoicePlayback } from "$lib/utils/attachmentUrl";
  import { bindDetailVideoSource } from "$lib/utils/videoSource";
  import { notice } from "$runes";
  import { memoryStore } from "$lib/memoryStore";
  import { STILL_RESTORING, stillRestoring } from "$lib/runes/restoring.svelte";
  import { attachZoomGestures, panKey, zoomKey } from "$lib/utils/zoomGestures";
  import ZoomControls from "$lib/components/MemoryDetail/ZoomControls.svelte";
  import {
    createImageZoom,
    type ImageZoomState,
  } from "$lib/components/MemoryDetail/imageZoom";
  import {
    fileGlyph,
    fileTypeLabel,
    formatFileSize,
    playableKind,
  } from "./fileFacts";

  let { request, onClose }: { request: InspectRequest; onClose: () => void } =
    $props();

  const glyphs = { pdf: filePdf, archive: fileArchive, document: fileDocument };

  let dialog = $state<HTMLDivElement>();
  let closeButton = $state<HTMLButtonElement>();
  let stage = $state<HTMLDivElement>();
  let image = $state<HTMLImageElement>();
  let audio = $state<HTMLAudioElement>();
  let video = $state<HTMLVideoElement>();
  let audioSrc = $state<string>();
  let playbackFailed = $state(false);
  let zoom = $state<ImageZoomState>({
    zoomed: false,
    engaged: false,
    percent: 100,
  });

  const imageZoom = createImageZoom({
    stage: () => stage,
    image: () => image,
    changed: state => (zoom = state),
  });

  const title = $derived(
    request.kind === "image" ? request.alt : request.fileName,
  );
  const playable = $derived(
    request.kind === "file" ? playableKind(request.mimeType) : null,
  );

  $effect(() => {
    request;
    playbackFailed = false;
  });

  function failPlayback(kind: string, failure: unknown) {
    playbackFailed = true;
    void logError(`Inspect ${kind} failed: ${String(failure)}`);
  }

  $effect(() => {
    if (request.kind !== "file" || playable !== "audio" || !audio) return;
    const player = audio;
    const id = request.attachmentId;
    let cancelled = false;
    let release = () => {};
    loadVoicePlayback(id)
      .then(loaded => {
        release = loaded.release;
        if (cancelled) release();
        else audioSrc = loaded.src;
      })
      .catch(failure => {
        if (!cancelled) failPlayback("audio", failure);
      });
    return () => {
      cancelled = true;
      player.pause();
      player.removeAttribute("src");
      player.load();
      audioSrc = undefined;
      release();
    };
  });

  $effect(() => {
    if (request.kind !== "file" || playable !== "video" || !video) return;
    return bindDetailVideoSource(
      video,
      attachmentUrl(request.attachmentId),
      failure => {
        failPlayback("video", failure);
      },
    );
  });

  useLayer(
    "imageZoom",
    () => true,
    () => onClose(),
  );

  $effect(() => {
    closeButton?.focus({ preventScroll: true });
  });

  $effect(() => {
    if (!dialog) return;
    const silenced = [...document.body.children].filter(
      (element): element is HTMLElement =>
        element instanceof HTMLElement &&
        !element.contains(dialog!) &&
        !element.inert,
    );
    for (const element of silenced) element.inert = true;
    return () => {
      for (const element of silenced) element.inert = false;
    };
  });

  function outsideZoomControls(event: Event) {
    return !(event.target as Element | null)?.closest("[data-zoom-ui]");
  }

  $effect(() => {
    if (!stage || request.kind !== "image") return;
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

  function keepFocusInside(event: KeyboardEvent) {
    if (event.key !== "Tab" || !dialog) return;
    const stops = [
      ...dialog.querySelectorAll<HTMLElement>(
        "button:not([disabled]), audio[controls], video[controls]",
      ),
    ];
    if (stops.length === 0) return;
    const index = stops.indexOf(document.activeElement as HTMLElement);
    const next = event.shiftKey
      ? stops[(index <= 0 ? stops.length : index) - 1]
      : stops[(index + 1) % stops.length];
    event.preventDefault();
    next.focus();
  }

  function closeOnBackdrop(event: MouseEvent) {
    if (zoom.zoomed || event.target !== event.currentTarget) return;
    onClose();
  }

  function handleKeydown(event: KeyboardEvent) {
    if (request.kind !== "image") return;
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

  const store = memoryStore();

  const restoring = $derived(
    stillRestoring(request.kind === "file" ? request.attachmentId : null),
  );

  async function openFile() {
    if (
      request.kind !== "file" ||
      restoring ||
      !store.allows("openFileOutside")
    )
      return;
    try {
      await invoke("attachments_open", { attachmentId: request.attachmentId });
    } catch (failure) {
      void logError(
        `Couldn't open attachment ${request.attachmentId}: ${String(failure)}`,
      );
      notice.error(
        "Couldn't open the file",
        "No app on this device opened it.",
      );
    }
  }
</script>

<svelte:window onkeydowncapture={handleKeydown} />

<div
  bind:this={dialog}
  class="block-inspect"
  onkeydown={keepFocusInside}
  role="dialog"
  tabindex="-1"
  aria-modal="true"
  aria-label={title || (request.kind === "image" ? "Image" : "File")}
  data-owns-swipe
  use:portal
>
  <header class="block-inspect__bar">
    <span class="block-inspect__title">{title}</span>
    <button
      bind:this={closeButton}
      type="button"
      class="block-inspect__close"
      aria-label="Close"
      title="Close (Esc)"
      onclick={onClose}
    >
      <Icon icon={close} class="size-5" />
    </button>
  </header>

  {#if request.kind === "image"}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      bind:this={stage}
      class="block-inspect__stage"
      class:is-zoomed={zoom.zoomed}
      onclick={closeOnBackdrop}
    >
      <img
        bind:this={image}
        src={request.src}
        alt={request.alt}
        draggable="false"
        class="block-inspect__image"
        onload={() => imageZoom.prepare()}
      />
      <ZoomControls
        percent={zoom.percent}
        zoomed={zoom.zoomed}
        onIn={() => imageZoom.step(1)}
        onOut={() => imageZoom.step(-1)}
        onReset={() => imageZoom.reset()}
      />
    </div>
  {:else}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="block-inspect__file" onclick={closeOnBackdrop}>
      {#if playable === "video" && !playbackFailed}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video
          bind:this={video}
          class="block-inspect__media"
          controls
          playsinline
          onerror={() =>
            failPlayback("video", `media error code=${video?.error?.code}`)}
        ></video>
      {:else}
        <span class="block-inspect__glyph">
          <Icon icon={glyphs[fileGlyph(request.mimeType)]} class="size-10" />
        </span>
      {/if}
      <p class="block-inspect__name">{request.fileName}</p>
      <p class="block-inspect__meta">
        {fileTypeLabel(request.mimeType)} · {formatFileSize(request.fileSize)}
      </p>
      {#if playable === "audio" && !playbackFailed}
        <audio
          bind:this={audio}
          class="block-inspect__audio"
          src={audioSrc}
          controls
          onerror={() =>
            failPlayback("audio", `media error code=${audio?.error?.code}`)}
        ></audio>
      {/if}
      <div class="mt-5 flex flex-wrap items-center justify-center gap-3">
        {#if playbackFailed}
          <p class="block-inspect__failure text-sm text-white/65">
            This file can’t be played here.
          </p>
        {/if}
        {#if store.allows("openFileOutside")}
          <button
            type="button"
            class="block-inspect__open"
            disabled={restoring}
            title={restoring ? STILL_RESTORING : undefined}
            onclick={openFile}
          >
            <Icon icon={externalLink} class="size-4" />
            Open
          </button>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .block-inspect {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: flex;
    flex-direction: column;
    background: var(--nk-base);
    animation: block-inspect-in 160ms ease-out;
    overscroll-behavior: contain;
    touch-action: none;
  }

  .block-inspect__bar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;
    padding: calc(var(--app-safe-area-top, 0px) + 6px) 8px 6px 20px;
  }

  .block-inspect__title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: rgb(255 255 255 / 0.62);
    font-size: 0.8125rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .block-inspect__close {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 999px;
    color: rgb(255 255 255 / 0.75);
    transition:
      background 140ms,
      color 140ms;
  }

  .block-inspect__close:hover {
    background: rgb(255 255 255 / 0.08);
    color: #fff;
  }

  .block-inspect__close:focus-visible,
  .block-inspect__open:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  .block-inspect__stage {
    position: relative;
    display: flex;
    flex: 1;
    min-height: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    padding: 8px 16px calc(var(--app-safe-area-bottom, 0px) + 16px);
  }

  .block-inspect__stage.is-zoomed {
    cursor: grab;
  }

  .block-inspect__image {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    border-radius: 12px;
    user-select: none;
    -webkit-user-select: none;
  }

  .block-inspect__stage.is-zoomed .block-inspect__image {
    border-radius: 0;
  }

  .block-inspect__file {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 16px 24px calc(var(--app-safe-area-bottom, 0px) + 32px);
    text-align: center;
    touch-action: auto;
  }

  .block-inspect__glyph {
    display: grid;
    place-items: center;
    width: 88px;
    height: 88px;
    margin-bottom: 12px;
    border-radius: 22px;
    background: rgb(255 255 255 / 0.06);
    color: rgb(255 255 255 / 0.8);
  }

  .block-inspect__media {
    max-width: min(100%, 960px);
    max-height: 60vh;
    margin-bottom: 12px;
    border-radius: 12px;
  }

  .block-inspect__audio {
    width: min(100%, 420px);
    margin-top: 12px;
  }

  .block-inspect__name {
    max-width: 36rem;
    overflow-wrap: anywhere;
    color: rgb(255 255 255 / 0.9);
    font-family: var(--font-serif);
    font-size: 1.375rem;
    line-height: 1.3;
  }

  .block-inspect__meta {
    color: rgb(255 255 255 / 0.5);
    font-size: 0.8125rem;
  }

  .block-inspect__open {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 0 22px;
    border-radius: 999px;
    background: var(--nk-cyan);
    color: var(--nk-base);
    font-size: 0.9375rem;
    font-weight: 500;
    transition: background 140ms;
  }

  .block-inspect__open:hover {
    background: var(--nk-cyan-soft);
  }

  .block-inspect__open:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }

  @keyframes block-inspect-in {
    from {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .block-inspect {
      animation: none;
    }
  }
</style>
