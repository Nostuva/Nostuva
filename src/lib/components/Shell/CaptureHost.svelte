<script lang="ts">
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import { info, warn, error } from "@tauri-apps/plugin-log";
  import { goto } from "$app/navigation";
  import { flushSync, onMount, onDestroy } from "svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { ingestFiles } from "$lib/commands";
  import { COUNTER_MAKER_ROUTE } from "$lib/components/CounterMaker/model";
  import { page } from "$app/state";
  import { clipboardUrl } from "$lib/links/clipboardUrl";
  import { saveLink } from "$lib/links/saveLink";
  import { notice, voiceRecorder } from "$runes";
  import SaveLinkDialog from "./SaveLinkDialog.svelte";
  import type { CaptureId } from "./types";
  import { captureHost, type SealedCaptureTarget } from "./captureState.svelte";
  import { protectedFilePick } from "$lib/runes/protectedFilePick.svelte";
  import { handledProtectedFilePick } from "$lib/utils/androidDocuments";
  import { sessionSpaces } from "$runes";
  import { requestCameraAccess } from "$lib/utils/cameraPermission";
  import { sealFilesAsMemories } from "$lib/memoryStore/protectedCreate";

  let { onIngested }: { onIngested?: (added: number) => void } = $props();

  type CaptureTarget = SealedCaptureTarget & { authorization: string };
  let capture = $state.raw<CaptureTarget | null>(null);
  let fileCapture = $state.raw<CaptureTarget | null>(null);

  function holdForResume(target: SealedCaptureTarget, files: File[]) {
    protectedFilePick.remember({ spaceId: target.spaceId, files });
  }

  async function deliverSealed(target: CaptureTarget, files: File[]) {
    if (!sessionSpaces.stillAuthorized(target.spaceId, target.authorization)) {
      if (!sessionSpaces.has(target.spaceId)) holdForResume(target, files);
      return 0;
    }
    try {
      return await sealFilesAsMemories(target.spaceId, target.epoch, files);
    } catch {
      if (sessionSpaces.has(target.spaceId))
        notice.error("Couldn't add to the protected space");
      return 0;
    }
  }

  $effect(() => {
    if (capture && showDesktopCamera && !sessionSpaces.has(capture.spaceId))
      void closeDesktopCamera();
  });

  let fileInput: HTMLInputElement | null = $state(null);
  let mobilePhotoInput: HTMLInputElement | null = $state(null);
  let mobileVideoInput: HTMLInputElement | null = $state(null);
  let desktopCameraVideo: HTMLVideoElement | null = $state(null);
  let isUploading = $state(false);
  let linkDraft = $state<{ initialUrl: string } | null>(null);
  let platform: string | null = $state(null);
  let showDesktopCamera = $state(false);
  let cameraMode = $state<"photo" | "video">("photo");
  let microphoneDenied = $state(false);
  let isCameraReady = $state(false);
  let isOpeningCamera = $state(false);
  let isRecording = $state(false);
  let stream: MediaStream | null = $state(null);
  let mediaRecorder: MediaRecorder | null = $state(null);
  let recordedChunks: Blob[] = [];

  const isMobilePlatform = $derived(
    platform === "android" || platform === "ios",
  );
  const isLinuxDesktop = $derived(platform === "linux");

  onMount(() => {
    platform = getOsType();
  });

  $effect(() => {
    if (desktopCameraVideo) {
      desktopCameraVideo.srcObject = stream;
    }
  });

  onDestroy(() => {
    if (stream) {
      for (const track of stream.getTracks()) {
        track.stop();
      }
    }
  });

  function openFilePicker() {
    flushSync(() => {
      fileCapture = capture;
    });
    fileInput?.click();
  }

  useLayer(
    "modal",
    () => showDesktopCamera,
    () => void closeDesktopCamera(),
  );

  async function ingestSelectedFiles(
    files: File[],
    input?: HTMLInputElement | null,
    target = capture,
  ) {
    if (input) input.value = "";
    if (files.length === 0 || files.some(handledProtectedFilePick)) return;
    if (!target && page.url.pathname.startsWith("/vault/")) return;

    isUploading = true;
    try {
      info(`Ingesting ${files.length} file(s) from the shell`);
      const added = target
        ? await deliverSealed(target, files)
        : (await ingestFiles({ files, createMemory: true })).successCount;
      if (showDesktopCamera) {
        await closeDesktopCamera();
      }
      onIngested?.(added);
    } catch (captureError) {
      const message =
        captureError instanceof Error
          ? captureError.message
          : String(captureError);
      error(`Shell media ingest failed (${message.length} error characters)`);
      throw captureError;
    } finally {
      isUploading = false;
    }
  }

  async function handleFileChange(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const files = input.files ? Array.from(input.files) : [];
    const target = fileCapture;
    fileCapture = null;
    await ingestSelectedFiles(files, input, target);
  }

  async function handleMobileCaptureChange(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const files = input.files ? Array.from(input.files) : [];
    await ingestSelectedFiles(files, input);
  }

  function buildCaptureFileName(kind: "photo" | "video", extension: string) {
    const timestamp = new Date().toISOString().replaceAll(":", "-");
    return `camera-${kind}-${timestamp}.${extension}`;
  }

  async function switchToVideo() {
    cameraMode = "video";
    const current = stream;
    if (!current || current.getAudioTracks().length > 0) return;
    const { audio } = await requestCameraAccess(true);
    if (stream !== current) return;
    microphoneDenied = !audio;
    if (!audio || current.getAudioTracks().length > 0) return;
    try {
      const sound = await navigator.mediaDevices.getUserMedia({ audio: true });
      for (const track of sound.getAudioTracks()) current.addTrack(track);
    } catch (soundError) {
      warn(`Video will record without sound: ${String(soundError)}`);
    }
  }

  function captureIsCurrent(target: CaptureTarget | null) {
    return (
      capture === target &&
      (!target ||
        sessionSpaces.stillAuthorized(target.spaceId, target.authorization))
    );
  }

  async function openDesktopCamera(mode: "photo" | "video") {
    if (typeof navigator === "undefined" || !navigator.mediaDevices) {
      notice.error(
        "Camera unavailable",
        "This device doesn't allow camera access from the app.",
      );
      return;
    }

    isOpeningCamera = true;
    cameraMode = mode;
    const target = capture;
    const withSound = mode === "video";

    try {
      // The WebView's own camera prompt never settles once the blur it causes relocks a vault, so Android asks first.
      const { camera, audio } = await requestCameraAccess(withSound);
      if (!captureIsCurrent(target)) return;
      if (!camera) {
        notice.error(
          "Camera access is off",
          "Allow it in Android settings, then try again.",
        );
        return;
      }
      info("Opening desktop camera from the shell");
      const opened = await navigator.mediaDevices.getUserMedia({
        video: {
          facingMode: { ideal: "environment" },
        },
        audio,
      });
      if (!captureIsCurrent(target)) {
        for (const track of opened.getTracks()) track.stop();
        return;
      }
      stream = opened;
      showDesktopCamera = true;
      isCameraReady = true;
      microphoneDenied = withSound && !audio;

      requestAnimationFrame(() => {
        desktopCameraVideo?.play().catch(playError => {
          warn(
            `Failed to autoplay desktop camera preview: ${String(playError)}`,
          );
        });
      });
    } catch (cameraError) {
      const message =
        cameraError instanceof Error
          ? cameraError.message
          : String(cameraError);
      error(`Failed to open desktop camera: ${message}`);
      notice.error(
        "Couldn't open the camera",
        "Check camera permission, then try again.",
      );
      await closeDesktopCamera();
    } finally {
      isOpeningCamera = false;
    }
  }

  async function closeDesktopCamera() {
    if (isRecording) {
      await stopRecording(true);
    }

    mediaRecorder = null;
    recordedChunks = [];
    isCameraReady = false;

    if (stream) {
      for (const track of stream.getTracks()) {
        track.stop();
      }
      stream = null;
    }

    if (desktopCameraVideo) {
      desktopCameraVideo.pause();
      desktopCameraVideo.srcObject = null;
    }

    showDesktopCamera = false;
  }

  async function openCamera(mode: "photo" | "video") {
    if (isMobilePlatform && !capture) {
      info(`Opening ${mode} capture from the shell`);
      const input = mode === "photo" ? mobilePhotoInput : mobileVideoInput;
      input?.click();
      return;
    }

    if (isLinuxDesktop) {
      warn(
        "Desktop camera preview is not supported in the current Linux webview; falling back to file picker",
      );
      notice.silent(
        "No camera preview on Linux",
        "Opening your file picker instead.",
      );
      openFilePicker();
      return;
    }

    await openDesktopCamera(mode);
  }

  function saveDraftLink(url: string) {
    if (page.url.pathname.startsWith("/vault/")) return;
    void saveLink({ url, spaceId: currentSpaceId() });
  }

  async function openLinkDialog() {
    if (page.url.pathname.startsWith("/vault/")) return;
    linkDraft = { initialUrl: await clipboardUrl() };
  }

  function currentSpaceId(): string | undefined {
    const data = page.data as {
      space?: { id: string };
      memoryScopeId?: string | null;
    };
    if (page.route.id === "/spaces/[slug]") return data.space?.id;
    return data.memoryScopeId ?? undefined;
  }

  export function start(id: CaptureId) {
    const target = captureHost.sealedTarget;
    const authorization = target && sessionSpaces.authorization(target.spaceId);
    if (target && !authorization) return;
    capture = target && authorization ? { ...target, authorization } : null;
    const sealed = authorization ? target : null;
    if (!sealed && page.url.pathname.startsWith("/vault/")) return;
    if (id === "photo") void openCamera("photo");
    else if (id === "video") void openCamera("video");
    else if (id === "file") openFilePicker();
    else if (id === "link") void openLinkDialog();
    else if (id === "counter")
      void goto(
        sealed ? `/vault/${sealed.spaceId}/new/counter` : COUNTER_MAKER_ROUTE,
      );
    else if (id === "voice") void voiceRecorder.begin(sealed ?? undefined);
  }

  async function capturePhoto() {
    if (!desktopCameraVideo || !stream) return;

    const width = desktopCameraVideo.videoWidth;
    const height = desktopCameraVideo.videoHeight;

    if (!width || !height) {
      notice.error(
        "The camera isn't ready yet",
        "Give it a moment, then try again.",
      );
      return;
    }

    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;

    const context = canvas.getContext("2d");
    if (!context) {
      notice.error("Couldn't take the photo", "Try again.");
      return;
    }

    context.drawImage(desktopCameraVideo, 0, 0, width, height);

    const blob = await new Promise<Blob | null>(resolve =>
      canvas.toBlob(resolve, "image/jpeg", 0.92),
    );

    if (!blob) {
      notice.error("Couldn't take the photo", "Couldn't save the photo file.");
      return;
    }

    const file = new File([blob], buildCaptureFileName("photo", "jpg"), {
      type: "image/jpeg",
      lastModified: Date.now(),
    });

    await ingestSelectedFiles([file]);
  }

  function startRecording() {
    if (!stream) return;
    if (typeof MediaRecorder === "undefined") {
      notice.error(
        "Can't record video here",
        "This device doesn't support video recording.",
      );
      return;
    }

    const mimeCandidates = [
      "video/mp4",
      "video/webm;codecs=vp9,opus",
      "video/webm;codecs=vp8,opus",
      "video/webm",
    ];
    const mimeType =
      mimeCandidates.find(candidate =>
        MediaRecorder.isTypeSupported(candidate),
      ) || "";

    try {
      recordedChunks = [];
      mediaRecorder = mimeType
        ? new MediaRecorder(stream, { mimeType })
        : new MediaRecorder(stream);

      mediaRecorder.ondataavailable = event => {
        if (event.data.size > 0) {
          recordedChunks.push(event.data);
        }
      };

      mediaRecorder.start();
      isRecording = true;
      info("Started desktop camera recording from the shell");
    } catch (recordError) {
      const message =
        recordError instanceof Error
          ? recordError.message
          : String(recordError);
      error(`Failed to start desktop recording: ${message}`);
      notice.error(
        "Couldn't start recording",
        "Try again, or take a photo instead.",
      );
    }
  }

  async function stopRecording(discard = false) {
    const recorder = mediaRecorder;
    if (!recorder) return;

    await new Promise<void>(resolve => {
      recorder.onstop = async () => {
        isRecording = false;
        mediaRecorder = null;

        if (discard) {
          recordedChunks = [];
          resolve();
          return;
        }

        const mimeType = recorder.mimeType || "video/webm";
        const extension = mimeType.includes("mp4") ? "mp4" : "webm";
        const blob = new Blob(recordedChunks, { type: mimeType });
        recordedChunks = [];

        if (blob.size === 0) {
          notice.error("Nothing was recorded", "No video was captured.");
          resolve();
          return;
        }

        const file = new File(
          [blob],
          buildCaptureFileName("video", extension),
          {
            type: mimeType,
            lastModified: Date.now(),
          },
        );

        try {
          await ingestSelectedFiles([file]);
        } finally {
          resolve();
        }
      };

      recorder.stop();
    });
  }
</script>

<input
  bind:this={fileInput}
  type="file"
  multiple
  data-protected-space-id={fileCapture?.spaceId}
  class="pointer-events-none fixed -top-10 -left-10 h-px w-px opacity-0"
  onchange={handleFileChange}
  oncancel={() => (fileCapture = null)}
/>

<input
  bind:this={mobilePhotoInput}
  type="file"
  accept="image/*"
  capture="environment"
  class="pointer-events-none fixed -top-10 -left-10 h-px w-px opacity-0"
  onchange={handleMobileCaptureChange}
/>

<input
  bind:this={mobileVideoInput}
  type="file"
  accept="video/*"
  capture="environment"
  class="pointer-events-none fixed -top-10 -left-10 h-px w-px opacity-0"
  onchange={handleMobileCaptureChange}
/>

{#if linkDraft}
  {#key linkDraft}
    <SaveLinkDialog
      initialUrl={linkDraft.initialUrl}
      onSave={saveDraftLink}
      onClose={() => (linkDraft = null)}
    />
  {/key}
{/if}

{#if showDesktopCamera}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    class="fixed inset-0 z-60 flex items-center justify-center bg-black/75 p-4 backdrop-blur-md"
    role="dialog"
    aria-modal="true"
    aria-label="Camera capture"
    onclick={async e => {
      if (e.target === e.currentTarget) {
        await closeDesktopCamera();
      }
    }}
    tabindex="-1"
  >
    <div
      class="w-full max-w-4xl overflow-hidden rounded-4xl border border-white/8 bg-[rgba(6,8,12,0.96)] shadow-2xl"
      onclick={e => e.stopPropagation()}
      role="presentation"
    >
      <div
        class="flex items-center justify-between border-b border-white/6 px-5 py-4"
      >
        <div>
          <h2 class="text-sm font-medium text-white/85">Camera</h2>
          {#if cameraMode === "video" && microphoneDenied}
            <p class="mt-1 text-xs text-white/70" role="status">
              Microphone access is off. Video will record without sound.
            </p>
          {:else}
            <p class="mt-1 text-xs text-white/50">
              Capture a photo or record a short video.
            </p>
          {/if}
        </div>
        <button
          type="button"
          onclick={closeDesktopCamera}
          class="rounded-xl border border-white/8 px-3 py-2 text-xs text-white/55 transition-colors hover:border-white/15 hover:text-white/80"
        >
          Close
        </button>
      </div>

      <div class="space-y-4 p-4 sm:p-5">
        <div class="overflow-hidden rounded-3xl border border-white/6 bg-black">
          <video
            bind:this={desktopCameraVideo}
            autoplay
            muted
            playsinline
            class="aspect-video h-auto w-full object-cover"
          ></video>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onclick={() => (cameraMode = "photo")}
            class="rounded-xl border px-3 py-2 text-xs transition-colors {cameraMode ===
            'photo'
              ? 'border-white/20 bg-white/8 text-white/85'
              : 'border-white/8 text-white/50 hover:border-white/15 hover:text-white/75'}"
          >
            Photo
          </button>
          <button
            type="button"
            onclick={() => void switchToVideo()}
            class="rounded-xl border px-3 py-2 text-xs transition-colors {cameraMode ===
            'video'
              ? 'border-white/20 bg-white/8 text-white/85'
              : 'border-white/8 text-white/50 hover:border-white/15 hover:text-white/75'}"
          >
            Video
          </button>

          <div class="ml-auto flex flex-wrap items-center gap-2">
            {#if cameraMode === "photo"}
              <button
                type="button"
                onclick={capturePhoto}
                disabled={!isCameraReady || isUploading}
                class="rounded-xl bg-white px-4 py-2 text-xs font-medium text-black transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
              >
                Take photo
              </button>
            {:else if isRecording}
              <button
                type="button"
                onclick={() => stopRecording()}
                disabled={isUploading}
                class="rounded-xl bg-red-500 px-4 py-2 text-xs font-medium text-white transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
              >
                Stop recording
              </button>
            {:else}
              <button
                type="button"
                onclick={startRecording}
                disabled={!isCameraReady || isUploading}
                class="rounded-xl bg-white px-4 py-2 text-xs font-medium text-black transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
              >
                Start recording
              </button>
            {/if}
          </div>
        </div>
      </div>
    </div>
  </div>
{/if}
