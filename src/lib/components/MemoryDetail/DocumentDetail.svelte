<script lang="ts" module>
  let activeViewer: symbol | null = null;
</script>

<script lang="ts">
  import { protectedCopyFailure } from "$lib/commands/saveCopy";
  import { onMount, untrack } from "svelte";
  import { beforeNavigate, goto, invalidate } from "$app/navigation";
  import {
    arrowHead,
    arrowOutline,
    beginPdfShapeEdit,
    editPdfShape,
    handleArea,
    handlePoint,
    movePdfShape,
    shapeHandles,
    MOUSE_REACH,
    TOUCH_REACH,
    type PdfShapeEdit,
    type Point,
    type ShapePart,
  } from "$lib/pdf/shapeEditing";
  import {
    editorAt,
    nextPick,
    pdfTargets,
    pickAll,
    sameRef,
    shapeTargets,
    TAP_SLOP,
    type AnnotationRef,
    type TapMemory,
  } from "$lib/pdf/annotationPick";
  import PdfLoupe from "./PdfLoupe.svelte";
  import {
    beginEditorGesture,
    clearEditorGesture,
    commitEditorGesture,
    isReplay,
    previewEditorGesture,
    type EditorGesture,
  } from "$lib/pdf/editorGesture";
  import { layerStack } from "$lib/utils/layerStack";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { portal } from "$lib/attachments/portal";
  import { error, warn, info, debug } from "@tauri-apps/plugin-log";
  import Icon from "$lib/components/Icon.svelte";
  import {
    isStroke,
    newShapeStyleFields,
    patchShapeStyle,
    resolveShapeStyle,
    styleOfShape,
    withFillTint,
  } from "$lib/pdf/shapeStyle";
  import { loadPdfStyles, pdfStyle } from "$lib/pdf/pdfStyle.svelte";
  import {
    pushEditorStyle,
    styleFromEditorParams,
    type EditorStyleHost,
  } from "$lib/pdf/editorStyle";
  import { drawInkToLastPoint } from "$lib/pdf/inkEndPoint";
  import {
    shapeGroup,
    type EditorTool,
    type StyleOf,
    type StyleTool,
  } from "$lib/pdf/styleModel";
  import PdfDock from "./pdfChrome/PdfDock.svelte";
  import PdfRow from "./pdfChrome/PdfRow.svelte";
  import type {
    ChromeShapeType,
    ChromeTool,
    PdfChromeApi,
  } from "./pdfChrome/types";
  import { createChromeLayers } from "$lib/pdf/chromeLayers.svelte";
  import {
    loadPdfChromePrefs,
    pdfChromePrefs,
  } from "$lib/pdf/pdfChromePrefs.svelte";
  import { memoryDisplayTitle } from "$lib/utils/memoryTypeLabel";
  import { attachTouchHighlight } from "$lib/pdf/touchHighlight";
  import FactRow from "./sections/FactRow.svelte";
  import SegmentedControl from "$lib/components/Places/ui/SegmentedControl.svelte";
  import { detailDate, fileFacts } from "./sections/infoMetadata";
  import { countPdfMarks } from "$lib/pdf/annotations";
  import { claimReaderInfo } from "./readerInfo.svelte";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import {
    fileDocument,
    annotateText,
    annotatePen,
    annotateHighlight,
    annotateShapes,
    search as searchIcon,
    arrowLeft,
    plus,
    check,
    download,
    redo as redoIcon,
    trash,
    undo as undoIcon,
  } from "$icons";
  import type { MemoryDetailProps } from "$lib/types";
  import { type } from "@tauri-apps/plugin-os";
  import { attachmentUrl, consumePrefetch } from "$lib/utils";
  import {
    PDF_RANGE_CHUNK_SIZE,
    openPdfRangeTransport,
    readPdfSourceBytes,
  } from "$lib/utils/pdfRangeTransport";
  import { isSealed } from "$lib/utils/sealedAttachment";
  import { attachmentThumbnailUrl } from "$lib/utils/attachmentUrl";
  import { hasStoredThumbnail } from "$lib/components/MemoryCard/mediaProps";
  import { getProtectedScope } from "$lib/runes/protectedScope";
  import { paintThumbnail } from "$lib/scene/stillCache";
  import SealedMedia from "$lib/components/Protected/SealedMedia.svelte";
  import {
    capturePdfAnnotationLayer,
    exportAnnotatedPdfBytes,
    joinPdfBytes,
    layerDelta,
    loadPdfAnnotationLayer,
    savePdfAnnotationLayer,
    isTerminalPdfSaveFailure,
    verifiedPdfOriginalSize,
    verifyPdfOriginalBytes,
    type PdfAnnotationLayer,
    type PdfAnnotationTarget,
    type PdfOpenedFrom,
    type PdfShape,
  } from "$lib/pdf/annotations";
  import {
    createPdfHistory,
    EMPTY_LAYER,
    HISTORY_STEPS,
    pdfFingerprint,
    type HistoryStep,
    type PdfHistory,
  } from "$lib/pdf/history";
  import {
    historyShortcut,
    OTHER_LAYER,
    TEXT_ENTRY,
  } from "$lib/pdf/historyKeys";
  import { memoryStore } from "$lib/memoryStore";
  import { STILL_RESTORING, stillRestoring } from "$lib/runes/restoring.svelte";
  import {
    onProtectedWipe,
    protectedWipeCount,
  } from "$lib/utils/protectedMedia";
  import { registerCloseGuard } from "$lib/pdf/closeGuard";
  import { createPdfCloseGuard } from "$lib/pdf/pdfCloseGuard";
  import {
    commitOpenFreeText,
    hasUnfinishedFreeText,
  } from "$lib/pdf/commitOpenEditors";
  import { readNativeOriginal } from "$lib/pdf/nativeOriginal";
  import { readerWorker, releaseReaderWorker } from "$lib/pdf/readerWorker";
  import { registerProtectedFlush } from "$lib/utils/protectedFlush";
  import { notice } from "$runes";
  import { activity } from "$lib/runes/activity.svelte";
  import { replayDroppedTaps } from "$lib/utils/droppedTap";
  import {
    attachZoomGestures,
    DOUBLE_TAP_MS,
    DOUBLE_TAP_SLOP,
    zoomKey,
    type ZoomChange,
    type ZoomGestureSink,
  } from "$lib/utils/zoomGestures";
  import { clamp, easeOut } from "$lib/utils/zoomMotion";

  import {
    PDFViewer,
    EventBus,
    PDFLinkService,
    RenderingStates,
  } from "pdfjs-dist/legacy/web/pdf_viewer.mjs";
  import "pdfjs-dist/legacy/web/pdf_viewer.css";

  import {
    getDocument,
    GlobalWorkerOptions,
    AnnotationEditorLayer,
    AnnotationEditorType,
    AnnotationMode,
  } from "pdfjs-dist/legacy/build/pdf.mjs";
  import pdfWorkerUrl from "pdfjs-dist/legacy/build/pdf.worker.mjs?url";
  import pencilCursorUrl from "$lib/assets/cursors/pencil.svg?url";

  GlobalWorkerOptions.workerSrc = pdfWorkerUrl;

  interface ReaderHost {
    backHref: string;
    onBack: (event: MouseEvent) => void;
    isPinned: boolean;
    isPinning: boolean;
    onTogglePin: () => void;
    infoOpen: boolean;
    onInfo: () => void;
  }

  let {
    memory,
    pageNavOpen = $bindable(false),
    annotationTarget,
    reader,
  }: MemoryDetailProps & {
    pageNavOpen?: boolean;
    annotationTarget?: PdfAnnotationTarget;
    reader?: ReaderHost;
  } = $props();

  const protectedScope = getProtectedScope();
  const store = memoryStore();

  onMount(() => {
    if (!protectedScope) return;
    return onProtectedWipe(() => {
      session += 1;
      destroyed = true;
      resetThumbnails();
      enqueueLifecycle(async () => {
        await destroyViewer();
        releaseReaderWorker();
      });
    });
  });
  const pdfTarget = $derived(
    annotationTarget ?? {
      memoryId: memory.id,
      originalContentHash: memory.attachments?.[0]?.content_hash ?? "",
      ...(protectedScope
        ? { spaceId: protectedScope.spaceId, epoch: protectedScope.epoch }
        : {}),
    },
  );

  const sealed = $derived(isSealed(memory.attachments?.[0]));
  const attachmentId = $derived(
    sealed ? undefined : memory.attachments?.[0]?.id,
  );

  const fileInfo = $derived.by(() => {
    if (memory.payload_json) {
      try {
        const payload = JSON.parse(memory.payload_json);
        return {
          name:
            payload.name || payload.original_name || memory.title || "Document",
          size: payload.size ?? payload.byte_size,
          mimeType: payload.mime_type || payload.mimeType,
        };
      } catch {
        return {
          name: memory.title || "Document",
          size: undefined,
          mimeType: undefined,
        };
      }
    }
    return {
      name: memory.title || "Document",
      size: undefined,
      mimeType: undefined,
    };
  });

  const isPdf = $derived(fileInfo.mimeType === "application/pdf");
  const insideProtectedScope = !!protectedScope;
  let firstPageDoneFor = $state<string | undefined>();
  let firstPagePainted = $state<string | null>(null);
  const firstPageThumbnail = $derived(
    isPdf &&
      firstPageDoneFor !== attachmentId &&
      hasStoredThumbnail(memory.attachments?.[0], insideProtectedScope)
      ? attachmentThumbnailUrl(memory.attachments![0].id)
      : null,
  );

  function formatBytes(bytes: number | undefined): string {
    if (!bytes) return "";
    const k = 1024;
    const sizes = ["B", "KB", "MB", "GB"];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return `${parseFloat((bytes / Math.pow(k, i)).toFixed(1))} ${sizes[i]}`;
  }

  // --- viewer state ---
  let viewerContainer = $state<HTMLDivElement | null>(null);
  let viewerElement = $state<HTMLDivElement | null>(null);
  let overlayElement = $state<SVGSVGElement | null>(null);
  let pdfLoading = $state(true);
  let pdfError = $state<string | null>(null);
  let currentPage = $state(1);
  let totalPages = $state(0);
  let currentZoomPercent = $state(100);
  let fitPercent = $state(100);
  let hasRenderedPage = $state(false);
  let zoomSurface = $state<HTMLDivElement | null>(null);
  const isZoomed = $derived(currentZoomPercent > fitPercent * 1.02);
  const atFit = $derived(
    Math.abs(currentZoomPercent - fitPercent) <= fitPercent * 0.02,
  );
  const relativeZoomPercent = $derived(
    Math.round((currentZoomPercent / fitPercent) * 100),
  );

  const PENCIL_CURSOR = `url("${pencilCursorUrl}") 2 22, crosshair`;
  const ZOOM_OUT_LIMIT = 0.25;
  const ZOOM_MAX = 8;
  const ZOOM_TOGGLE = 2.5;
  const ZOOM_STEP = 1.25;
  const ZOOM_REDRAW_MS = 350;
  const ZOOM_TWEEN_MS = 200;
  const FIT_SNAP = 1.06;

  let viewer: any = null;
  let eventBus: any = null;
  let linkService: any = null;
  let pdfDoc: any = null;
  let destroyed = false;
  let session = 0;

  // --- annotation state ---
  type AnnotationTool = "none" | "text" | "pen" | "highlight" | "shape";
  type ShapeType = "rect" | "ellipse" | "arrow" | "line";
  type Shape = PdfShape;

  let activeTool = $state<AnnotationTool>("none");
  const LEAVE_TOOL_GUARD_MS = 800;
  let leaveToolUntil = 0;
  let shapeType = $state<ShapeType>("rect");
  let shapes = $state<Shape[]>([]);
  let draftShape = $state<Shape | null>(null);
  let selectedShapeId = $state<string | null>(null);
  let shapeEdit: PdfShapeEdit | null = null;
  let pdfSelection = $state<AnnotationRef | null>(null);
  let editorSelected = $state(false);
  let selectedEditorStyle = $state<Partial<StyleOf[EditorTool]> | null>(null);
  const pickedShape = $derived(
    shapes.find(shape => shape.id === selectedShapeId),
  );
  const editorToolOfRef = (kind: string | undefined): EditorTool | null =>
    kind === "text" || kind === "highlight"
      ? kind
      : kind === "ink"
        ? "pen"
        : null;
  const selectedEditorTool = $derived(editorToolOfRef(pdfSelection?.kind));
  const styleKind = $derived<StyleTool>(
    isEditorTool(activeTool)
      ? activeTool
      : (selectedEditorTool ?? shapeGroup(pickedShape?.type ?? shapeType)),
  );
  const shownStyle = $derived.by(() => {
    if (pickedShape) return styleOfShape(pickedShape);
    const current = pdfStyle.get(styleKind);
    return isEditorTool(styleKind) && selectedEditorStyle
      ? { ...current, ...selectedEditorStyle }
      : current;
  });

  function isEditorTool(tool: string): tool is EditorTool {
    return tool === "text" || tool === "pen" || tool === "highlight";
  }

  function selectShape(id: string | null) {
    selectedShapeId = id;
  }

  let editorHost: EditorStyleHost | null = null;

  function editorStyleHost(source?: unknown): EditorStyleHost | null {
    if (
      source &&
      typeof (source as EditorStyleHost).updateParams === "function"
    )
      editorHost = source as EditorStyleHost;
    return editorHost;
  }

  let styleQueue: Promise<void> = Promise.resolve();
  let styleEditOpen = false;

  function pushStoredStyleToArmedTool() {
    const host = editorStyleHost();
    if (host && isEditorTool(activeTool))
      pushEditorStyle(host, activeTool, pdfStyle.get(activeTool) as never);
  }

  useLayer(
    "readerTop",
    () => editorSelected && isEditorTool(activeTool),
    () => editorStyleHost()?.unselectAll?.(),
  );

  async function flushHistory(ctx: LoadedPdf) {
    if (!historyDirty) return;
    clearTimeout(historyTimer);
    await recordHistory(ctx);
  }

  async function closeOpenText(ctx: LoadedPdf) {
    if (!hasUnfinishedFreeText(ctx.viewer?.viewer)) return;
    commitOpenFreeText(ctx.viewer?.viewer);
    for (
      let attempt = 0;
      attempt < 30 && hasUnfinishedFreeText(ctx.viewer?.viewer);
      attempt++
    )
      await new Promise(resolve => setTimeout(resolve, 20));
    markChanged();
  }

  async function startRestyle() {
    const ctx = loaded;
    if (!ctx || styleEditOpen) return;
    await closeOpenText(ctx);
    await flushHistory(ctx);
    styleEditOpen = true;
  }

  let restyledEditor = false;
  let styleIdleTimer: ReturnType<typeof setTimeout> | undefined;

  function finishRestyleWhenIdle() {
    clearTimeout(styleIdleTimer);
    styleIdleTimer = setTimeout(() => {
      if (!styleEditOpen) return;
      if (
        document.activeElement?.closest?.(
          "[data-panel-action], [data-shape-color-popup], [data-colour-sheet]",
        )
      )
        return finishRestyleWhenIdle();
      commitStyle();
    }, HISTORY_MS);
  }

  async function finishRestyle() {
    clearTimeout(styleIdleTimer);
    styleEditOpen = false;
    if (!loaded) return;
    if (restyledEditor)
      await new Promise(resolve => setTimeout(resolve, HISTORY_MS));
    markChanged(true);
    await historyQueue;
  }

  function commitStyle() {
    styleQueue = styleQueue.then(finishRestyle);
  }

  // pdf.js commits an open drawing with the style it started with, whatever the screen shows after a change.
  function finishOpenDrawing(host: EditorStyleHost): unknown {
    if (openStrokes === 0 && undoneStrokes === 0) return null;
    const page = host.currentLayer?.pageIndex;
    const before = new Set(page === undefined ? [] : host.getEditors?.(page));
    host.endCurrentEditing?.();
    closeStrokes();
    markChanged(true);
    if (page === undefined) return null;
    for (const editor of host.getEditors?.(page) ?? [])
      if (!before.has(editor)) return editor;
    return null;
  }

  function applyStyle(patch: Partial<StyleOf[StyleTool]>, final = true) {
    if (readOnly || switching) return;
    const kind = styleKind;
    const target = pickedShape;
    const calledOn = editorStyleHost();
    const selectedEditor = calledOn?.hasSelection
      ? calledOn.firstSelectedEditor
      : null;
    styleQueue = styleQueue.then(async () => {
      await startRestyle();
      restyledEditor = isEditorTool(kind);
      if (isEditorTool(kind)) {
        pdfStyle.set(kind, patch as never);
        const host = editorStyleHost();
        const drawing =
          host && kind === "pen" && !selectedEditor
            ? finishOpenDrawing(host)
            : null;
        if (host) {
          pushEditorStyle(
            host,
            kind,
            patch as never,
            drawing ?? selectedEditor,
          );
          if (
            selectedEditor &&
            host.firstSelectedEditor === selectedEditor &&
            selectedEditor.propertiesToUpdate
          )
            selectedEditorStyle = styleFromEditorParams(
              kind,
              selectedEditor.propertiesToUpdate,
            );
        }
        markChanged(false, false);
      } else {
        const current = target ? styleOfShape(target) : pdfStyle.get(kind);
        const tinted = withFillTint(current, patch as Partial<StyleOf["box"]>);
        pdfStyle.set(kind, tinted);
        if (target) {
          shapes = shapes.map(shape =>
            shape.id === target.id ? patchShapeStyle(shape, tinted) : shape,
          );
          markChanged(false, false);
        }
      }
      if (final) await finishRestyle();
      else finishRestyleWhenIdle();
    });
  }

  let layerLoadFailed = $state(false);
  let isDirty = $state(false);
  type SaveStatus = "idle" | "saving" | "saved" | "failed" | "stale";
  type PdfVersion = "annotated" | "original";
  interface PdfSource {
    url: string;
    /** Range-read through the attachment protocol; the original is never held whole. */
    ranged: boolean;
    original: Uint8Array | null;
  }
  interface LoadedPdf {
    document: any;
    target: PdfAnnotationTarget;
    source: PdfSource;
    /** The open document is the original followed by this delta. */
    delta: Uint8Array;
    /** Known once a transport, the held bytes or Rust's check have measured it. */
    originalLength: number | null;
    verified: Promise<void> | null;
    revision: string | null;
    savedKey: string | null;
    savedContentKey: string;
    changes: number;
    saved: number;
    shapes: () => PdfShape[];
    readOnly: boolean;
    running: Promise<boolean> | null;
    viewer: any;
    eventBus: any;
    again: boolean;
    commit: boolean;
    failure: string | null;
    holding: boolean;
    closing: boolean;
    leaveOnNext: boolean;
    unregister: (() => void) | null;
  }

  const AUTOSAVE_MS = 1500;
  const SAVED_VISIBLE_MS = 2000;
  const HISTORY_MS = 400;
  const PAGES_READY_MS = 5000;

  let loaded: LoadedPdf | null = null;
  let refusedOriginal: { attachmentId: string; failure: unknown } | null = null;
  let saveStatus = $state<SaveStatus>("idle");
  let viewVersion = $state<PdfVersion>("annotated");
  let hasLayer = $state(false);
  let switching = $state(false);
  let exportOpen = $state(false);
  let exportResult = $state<{
    phase: "idle" | "working" | "saved" | "failed";
    version?: PdfVersion;
    message?: string;
  }>({ phase: "idle" });
  let sessionLayer: PdfAnnotationLayer | null = null;
  let annotationHistory: PdfHistory | null = null;
  let historyTimer: ReturnType<typeof setTimeout> | undefined;
  let historyQueue: Promise<void> = Promise.resolve();
  let historyDirty = false;
  let historyEpoch = 0;
  let afterPagesInit: (() => void) | null = null;
  let canUndo = $state(false);
  let canRedo = $state(false);
  let stepping = $state(false);
  let openStrokes = $state(0);
  let undoneStrokes = $state(0);
  const undoReady = $derived(canUndo || openStrokes > 0);
  const redoReady = $derived(canRedo || undoneStrokes > 0);

  $effect(() => {
    if (activeTool !== "pen") closeStrokes();
  });

  function strokeEnding(container: HTMLElement) {
    return (
      activeTool === "pen" &&
      !!container.querySelector(".annotationEditorLayer.drawing")
    );
  }

  function closeStrokes() {
    openStrokes = 0;
    undoneStrokes = 0;
  }
  let autosaveTimer: ReturnType<typeof setTimeout> | undefined;
  let savedTimer: ReturnType<typeof setTimeout> | undefined;
  let pendingView: {
    fit: boolean;
    scale: number;
    left: number;
    top: number;
  } | null = null;
  const hasAnnotations = $derived(hasLayer || shapes.length > 0);
  const readOnly = $derived(
    layerLoadFailed || viewVersion === "original" || pdfError !== null,
  );
  const styleOpen = $derived(
    !readOnly &&
      (activeTool === "shape" ||
        isEditorTool(activeTool) ||
        selectedShapeId !== null),
  );

  const statusKind = $derived(
    viewVersion === "original"
      ? "hidden"
      : layerLoadFailed
        ? "unavailable"
        : saveStatus,
  );

  $effect(() => {
    if (activeTool !== "highlight" || readOnly || !viewerContainer) return;
    return attachTouchHighlight(viewerContainer, {
      move(finger) {
        const hit = pageAtPoint(finger.x, finger.y);
        const pageDiv = hit ? pageDivOf(hit.page) : null;
        if (!pageDiv) return;
        editGesture = true;
        loupe?.show(pageDiv, true);
        loupe?.move(finger, finger);
      },
      end() {
        editGesture = false;
        loupe?.hide();
      },
    });
  });

  const viewerLive = $derived(isPdf && !!attachmentId && !sealed);
  let layoutVersion = $state(0);

  // --- page navigation sheet ---
  let pageQuery = $state("");
  let thumbnails = $state<Record<number, string>>({});
  let thumbAspect = $state(3 / 4);

  const filteredPages = $derived.by(() => {
    const q = pageQuery.trim();
    const pages = Array.from({ length: totalPages }, (_, index) => index + 1);
    return q ? pages.filter(page => String(page).includes(q)) : pages;
  });

  const rangeTransportOsTypes = ["linux", "macos"];

  function readsNatively(target: PdfAnnotationTarget) {
    return !rangeTransportOsTypes.includes(type()) && !!target.spaceId;
  }

  async function readOriginalBytes(url: string, target: PdfAnnotationTarget) {
    if (rangeTransportOsTypes.includes(type()))
      return verifyPdfOriginalBytes(
        await readPdfSourceBytes(url),
        target.originalContentHash,
      );
    if (target.spaceId) return readNativeOriginal(target);
    const response = await fetch(url);
    if (response.status !== 200)
      throw new Error("Couldn't read the complete original PDF");
    return verifyPdfOriginalBytes(
      new Uint8Array(await response.arrayBuffer()),
      target.originalContentHash,
    );
  }

  function showPdfFailure() {
    pdfError = "Couldn't open this PDF";
    pdfLoading = false;
    hasRenderedPage = false;
    try {
      viewer?.setDocument(null);
    } catch (e) {
      warn(`Failed to reset PDF viewer: ${String(e)}`);
    }
    viewerElement?.replaceChildren();
  }

  function showRangeReadFailure(reason: unknown, loadSession: number) {
    if (loadSession !== session || destroyed) return;
    error(`PDF range read failed for memory ${memory.id}: ${String(reason)}`);
    showPdfFailure();
  }

  function readsRanges() {
    return rangeTransportOsTypes.includes(type());
  }

  async function createLoadingTask(
    url: string,
    onFailure: (reason: unknown) => void,
    tail: Uint8Array = new Uint8Array(),
  ) {
    let task: ReturnType<typeof getDocument> | undefined;
    const transport = readsRanges()
      ? await openPdfRangeTransport(
          url,
          reason => {
            onFailure(reason);
            task?.destroy();
          },
          fetch,
          tail,
        )
      : null;
    if (tail.length && !transport)
      throw new Error("Couldn't read the original PDF");
    const wholeFile = {
      useWorkerFetch: false,
      isOffscreenCanvasSupported: false,
      worker: readerWorker(),
    };
    const originalLength = transport ? transport.length - tail.length : null;
    task = transport
      ? getDocument({
          range: transport,
          rangeChunkSize: PDF_RANGE_CHUNK_SIZE,
          disableAutoFetch: true,
          disableStream: true,
          ...wholeFile,
        })
      : getDocument({ url, ...wholeFile, disableRange: true });
    return { task, originalLength };
  }

  async function initializeViewer() {
    if (!isPdf || !attachmentId || !viewerContainer || !viewerElement) return;

    session += 1;
    const currentSession = session;
    destroyed = false;
    pdfLoading = true;
    pdfError = null;
    totalPages = 0;
    currentPage = 1;
    currentZoomPercent = 100;
    fitPercent = 100;
    hasRenderedPage = false;

    try {
      const url = attachmentUrl(attachmentId);
      const openedAt = performance.now();
      info(`Loading PDF viewer for memory ${memory.id} from ${url}`);

      let state = { revision: null, layer: null } as Awaited<
        ReturnType<typeof loadPdfAnnotationLayer>
      >;
      let layerFailure: unknown =
        refusedOriginal?.attachmentId === attachmentId
          ? refusedOriginal.failure
          : null;
      refusedOriginal = null;
      let delta: Uint8Array = new Uint8Array();
      let doc: Awaited<ReturnType<typeof getDocument>["promise"]> | null = null;
      if (!layerFailure) {
        try {
          state = await loadPdfAnnotationLayer({ ...pdfTarget });
          delta = layerDelta(state.layer);
        } catch (failure) {
          layerFailure = failure;
          delta = new Uint8Array();
        }
      }
      const ranged = readsRanges();
      let originalLength: number | null = null;
      const source: PdfSource = { url, ranged, original: null };
      const verifying =
        ranged && delta.length
          ? verifiedPdfOriginalSize({ ...pdfTarget })
          : null;
      verifying?.catch(() => {});
      if (ranged && delta.length) {
        try {
          await consumePrefetch(attachmentId)?.destroy();
          const opened = await createLoadingTask(
            url,
            reason => showRangeReadFailure(reason, currentSession),
            delta,
          );
          originalLength = opened.originalLength;
          try {
            doc = await opened.task.promise;
          } catch (failure) {
            await opened.task.destroy();
            throw failure;
          }
        } catch (failure) {
          layerFailure = failure;
          delta = new Uint8Array();
        }
      } else if (!ranged && (delta.length || readsNatively(pdfTarget))) {
        try {
          await consumePrefetch(attachmentId)?.destroy();
          source.original = await readOriginalBytes(url, pdfTarget);
          const annotatedTask = getDocument({
            data: joinPdfBytes(source.original, delta),
            useWorkerFetch: false,
            isOffscreenCanvasSupported: false,
            worker: readerWorker(),
          });
          originalLength = source.original.length;
          try {
            doc = await annotatedTask.promise;
          } catch (failure) {
            await annotatedTask.destroy();
            throw failure;
          }
        } catch (failure) {
          layerFailure = failure;
          source.original = null;
          delta = new Uint8Array();
        }
      }
      if (!doc) {
        originalLength = null;
        let loadingTask = consumePrefetch(attachmentId);
        if (!loadingTask) {
          const opened = await createLoadingTask(url, reason =>
            showRangeReadFailure(reason, currentSession),
          );
          loadingTask = opened.task;
          originalLength = opened.originalLength;
        } else {
          debug(`Using prefetched PDF loading task for memory ${memory.id}`);
        }
        doc = await loadingTask.promise;
      }
      if (
        currentSession !== session ||
        destroyed ||
        !viewerContainer ||
        !viewerElement
      ) {
        await doc.loadingTask.destroy();
        return;
      }
      clearTimeout(autosaveTimer);
      clearTimeout(savedTimer);
      shapes = layerFailure ? [] : (state.layer?.shapes ?? []);
      selectedShapeId = null;
      layerLoadFailed = layerFailure !== null;
      isDirty = false;
      saveStatus = "idle";
      viewVersion = "annotated";
      sessionLayer = null;
      exportOpen = false;
      exportResult = { phase: "idle" };
      hasLayer = !layerFailure && layerHasContent(state.layer);
      resetHistory(layerFailure ? null : state.layer);
      loaded = {
        document: doc,
        target: { ...pdfTarget },
        source,
        delta,
        originalLength,
        verified: source.original ? Promise.resolve() : null,
        revision: layerFailure ? null : state.revision,
        savedKey: layerKey(state.layer ?? EMPTY_LAYER),
        savedContentKey: layerContentKey(state.layer ?? EMPTY_LAYER),
        changes: 0,
        saved: 0,
        shapes: committedShapes,
        readOnly: layerFailure !== null,
        running: null,
        again: false,
        commit: false,
        viewer: null,
        eventBus: null,
        failure: null,
        holding: false,
        closing: false,
        leaveOnNext: false,
        unregister: null,
      };
      if (verifying && delta.length) watchVerification(loaded, verifying);
      if (loaded.target.spaceId) {
        const registered = loaded;
        registered.unregister = registerProtectedFlush(
          loaded.target.spaceId,
          () =>
            registered.changes === registered.saved &&
            !editorOpen(registered) &&
            !registered.running
              ? Promise.resolve(true)
              : requestSave(registered, true),
        );
      }
      if (layerFailure) {
        error(
          `Failed to load PDF annotation layer for ${memory.id}: ${String(layerFailure)}`,
        );
        notice.error(
          "Couldn't open annotations",
          `Showing the original read-only. ${String(layerFailure)}`,
        );
      }

      pdfDoc = doc;
      totalPages = doc.numPages;

      eventBus = new EventBus();
      linkService = new PDFLinkService({ eventBus });

      eventBus.on("pagesinit", function () {
        if (currentSession !== session || destroyed || !viewer) return;
        pdfLoading = false;
        const firstView = viewer.getPageView(0)?.viewport;
        if (firstView) thumbAspect = firstView.width / firstView.height;
        const restore = pendingView;
        pendingView = null;
        fitToWidth();
        if (!restore && viewerContainer) {
          viewerContainer.scrollTop = 0;
          viewerContainer.scrollLeft = 0;
        }
        if (restore && !restore.fit) {
          viewer.currentScaleValue = String(restore.scale);
        }
        viewer.update();
        if (restore) {
          applyEditorAvailability();
          afterPagesInit?.();
          afterPagesInit = null;
          requestAnimationFrame(() => {
            if (!viewerContainer) return;
            viewerContainer.scrollLeft = restore.left;
            viewerContainer.scrollTop = restore.top;
          });
        }
      });

      eventBus.on("pagerendered", function () {
        if (currentSession !== session || destroyed) return;
        if (!hasRenderedPage)
          info(
            `PDF first page for memory ${memory.id} after ${Math.round(performance.now() - openedAt)} ms`,
          );
        hasRenderedPage = true;
        firstPageDoneFor = attachmentId;
        pdfLoading = false;
        bumpLayout();
      });

      eventBus.on("pagechanging", function (evt: { pageNumber: number }) {
        if (currentSession !== session || destroyed) return;
        currentPage = evt.pageNumber;
      });

      eventBus.on("scalechanging", function (evt: { scale: number }) {
        if (currentSession !== session || destroyed) return;
        currentZoomPercent = Math.round(evt.scale * 100);
        bumpLayout();
      });

      eventBus.on(
        "switchannotationeditormode",
        function (params: { source: unknown; mode: number }) {
          if (currentSession !== session || destroyed || !viewer || readOnly)
            return;
          if (switching && params.mode !== AnnotationEditorType.NONE) return;
          // PDF.js can request ink mode when it restores focus after deselection.
          if (
            params.mode === AnnotationEditorType.INK &&
            params.source !== viewer
          )
            return;
          if (params.mode === AnnotationEditorType.NONE)
            commitOpenFreeText(viewer.viewer);
          viewer.annotationEditorMode = params;
        },
      );
      // pdf.js initialises its editor types once per page load, so InkEditor keeps the first uiManager's scale.
      eventBus.on(
        "annotationeditoruimanager",
        function ({ uiManager }: { uiManager: any }) {
          AnnotationEditorLayer._initialized = false;
          drawInkToLastPoint(uiManager, AnnotationEditorType.INK);
        },
      );
      eventBus.on(
        "annotationeditorparamschanged",
        function (evt: { source: unknown; details: [number, unknown][] }) {
          if (currentSession !== session || destroyed) return;
          const host = editorStyleHost(evt.source);
          const tool = isEditorTool(activeTool)
            ? activeTool
            : selectedEditorTool;
          if (!tool) return;
          if (host?.hasSelection) {
            selectedEditorStyle = styleFromEditorParams(tool, evt.details);
            return;
          }
          selectedEditorStyle = null;
          if (host) pushEditorStyle(host, tool, pdfStyle.get(tool) as never);
        },
      );
      eventBus.on(
        "editingstateschanged",
        function (evt: {
          source: unknown;
          details: { hasSelectedEditor?: boolean };
        }) {
          if (currentSession !== session || destroyed) return;
          const host = editorStyleHost(evt.source);
          if (
            evt.details.hasSelectedEditor &&
            !pdfSelection &&
            viewer?.annotationEditorMode === AnnotationEditorType.NONE
          ) {
            host?.unselectAll?.();
            return;
          }
          editorSelected = !!evt.details.hasSelectedEditor;
          if (evt.details.hasSelectedEditor === false)
            selectedEditorStyle = null;
        },
      );
      eventBus.on(
        "annotationeditormodechanged",
        function (evt: { source: unknown; mode: number }) {
          if (currentSession !== session || destroyed) return;
          editorStyleHost(evt.source);
          const wasEditing = lastEditorMode > 0;
          lastEditorMode = evt.mode;
          const tool = toolForEditorMode(evt.mode);
          if (evt.mode === AnnotationEditorType.NONE && !pdfSelection)
            pdfSelecting = false;
          if (
            tool &&
            !pdfSelecting &&
            ((tool === "pen" && activeTool !== "pen") ||
              (activeTool === "none" && performance.now() < leaveToolUntil))
          )
            switchEditorMode(AnnotationEditorType.NONE);
          else if (pdfSelecting && evt.mode !== AnnotationEditorType.NONE)
            requestAnimationFrame(() => focusPickedEditor());
          else if (tool) {
            activeTool = tool;
            const host = editorStyleHost();
            if (isEditorTool(tool) && host) {
              if (tool === "pen" && host.hasSelection) host.unselectAll?.();
              pushEditorStyle(host, tool, pdfStyle.get(tool) as never);
            }
          } else if (
            evt.mode === AnnotationEditorType.NONE &&
            (activeTool === "text" ||
              activeTool === "pen" ||
              activeTool === "highlight")
          )
            activeTool = "none";
          if (evt.mode === AnnotationEditorType.NONE && wasEditing)
            markChanged();
        },
      );
      (
        doc.annotationStorage as unknown as {
          onSetModified: (() => void) | null;
        }
      ).onSetModified = function () {
        if (currentSession === session && !destroyed) markChanged();
      };

      viewer = new PDFViewer({
        container: viewerContainer,
        viewer: viewerElement,
        eventBus,
        linkService,
        removePageBorders: true,
        textLayerMode: 1,
        supportsPinchToZoom: false,
        enableDetailCanvas: true,
        annotationMode: AnnotationMode.ENABLE,
        annotationEditorMode: layerLoadFailed
          ? AnnotationEditorType.DISABLE
          : AnnotationEditorType.NONE,
        annotationEditorHighlightColors: "yellow=#fff066",
        enableAutoLinking: false,
      });

      if (loaded) {
        loaded.viewer = viewer;
        loaded.eventBus = eventBus;
      }
      leavingAfterSave = false;
      editorHost = null;
      lastEditorMode = 0;
      pdfSelection = null;
      pdfSelecting = false;
      resumeMode = null;
      linkService.setViewer(viewer);
      linkService.setDocument(doc);
      viewer.setDocument(doc);

      info(
        `PDF viewer initialized for memory ${memory.id}: ${doc.numPages} pages`,
      );
    } catch (loadError) {
      if (currentSession !== session || destroyed) return;
      error(`Failed to load PDF for memory ${memory.id}: ${String(loadError)}`);
      showPdfFailure();
    }
  }

  function flushOutgoing(): Promise<unknown> | null {
    const outgoing = loaded;
    loaded = null;
    outgoing?.unregister?.();
    clearTimeout(autosaveTimer);
    if (!outgoing || outgoing.readOnly || viewVersion === "original")
      return outgoing?.running ?? null;
    if (outgoing.changes === outgoing.saved && !editorOpen(outgoing))
      return outgoing.running;
    const frozen = $state.snapshot(shapes);
    outgoing.shapes = () => frozen;
    return requestSave(outgoing, true);
  }

  async function destroyViewer() {
    const flushing = flushOutgoing();
    destroyed = true;
    pdfLoading = false;
    hasRenderedPage = false;

    const retiringViewer = viewer;
    const retiringLinks = linkService;
    const retiring = pdfDoc;
    const element = viewerElement;
    viewer = null;
    eventBus = null;
    linkService = null;
    pdfDoc = null;

    if (flushing) await flushing;
    try {
      retiringViewer?.setDocument(null);
      retiringLinks?.setDocument(null);
    } catch (e) {
      warn(`Failed to detach PDF viewer: ${String(e)}`);
    }
    try {
      await retiring?.loadingTask.destroy();
    } catch (e) {
      warn(`Failed to destroy PDF document: ${String(e)}`);
    }
    element?.replaceChildren();
  }

  let lifecycle: Promise<unknown> = Promise.resolve();
  let leavingAfterSave = false;
  let lastEditorMode = 0;
  let resumeMode: number | null = null;
  let reloadGate: Promise<void> | null = null;

  function editorOpen(ctx: LoadedPdf | null) {
    const mode = ctx?.viewer?.annotationEditorMode;
    return (
      mode !== undefined &&
      mode !== AnnotationEditorType.NONE &&
      mode !== AnnotationEditorType.DISABLE
    );
  }

  function toolForEditorMode(mode: number): AnnotationTool | null {
    if (mode === AnnotationEditorType.FREETEXT) return "text";
    if (mode === AnnotationEditorType.INK) return "pen";
    if (mode === AnnotationEditorType.HIGHLIGHT) return "highlight";
    return null;
  }

  function enqueueLifecycle(task: () => Promise<unknown>) {
    lifecycle = lifecycle.then(task, task);
  }

  function restartViewer() {
    session += 1;
    destroyed = true;
    enqueueLifecycle(async () => {
      await destroyViewer();
      await initializeViewer();
    });
  }

  let fitScale = 1;
  let baseScale = 1;
  let pendingZoom: ZoomChange | null = null;
  let zoomAnchor: PageAnchor | null = null;
  let zoomFrame = 0;
  let tweenFrame = 0;

  interface ZoomPoint {
    x: number;
    y: number;
  }

  interface PageAnchor {
    page: number;
    fx: number;
    fy: number;
  }

  function containerCentre(): ZoomPoint {
    const rect = viewerContainer!.getBoundingClientRect();
    return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
  }

  function pageNearPoint(point: ZoomPoint): number {
    if (!viewer || !viewerContainer) return 1;
    const y =
      viewerContainer.scrollTop +
      point.y -
      viewerContainer.getBoundingClientRect().top;
    let low = 1;
    let high = totalPages;
    while (low < high) {
      const middle = Math.ceil((low + high) / 2);
      const div = viewer.getPageView(middle - 1)?.div;
      if (div && div.offsetTop <= y) low = middle;
      else high = middle - 1;
    }
    return low;
  }

  function anchorAt(point: ZoomPoint): PageAnchor | null {
    if (!viewer) return null;
    const near = pageNearPoint(point);
    const from = Math.max(1, near - 2);
    const to = Math.min(totalPages, near + 3);
    let nearest: PageAnchor | null = null;
    let nearestGap = Infinity;
    for (let page = from; page <= to; page += 1) {
      const rect = viewer.getPageView(page - 1)?.div?.getBoundingClientRect();
      if (!rect) continue;
      const gap = Math.max(rect.top - point.y, point.y - rect.bottom, 0);
      if (gap >= nearestGap) continue;
      nearestGap = gap;
      nearest = {
        page,
        fx: (point.x - rect.left) / rect.width,
        fy: (point.y - rect.top) / rect.height,
      };
    }
    return nearest;
  }

  // pdf.js anchors a zoom to a remembered location it can leave stale after its own panBy, so the page point is put back under the fingers here
  function holdAnchor(anchor: PageAnchor | null, point: ZoomPoint) {
    const rect = anchor
      ? viewer?.getPageView(anchor.page - 1)?.div?.getBoundingClientRect()
      : null;
    if (!anchor || !rect || !viewerContainer) return;
    viewerContainer.scrollLeft += rect.left + anchor.fx * rect.width - point.x;
    viewerContainer.scrollTop += rect.top + anchor.fy * rect.height - point.y;
  }

  function stopZoomMotion() {
    cancelAnimationFrame(tweenFrame);
    cancelAnimationFrame(zoomFrame);
    tweenFrame = 0;
    zoomFrame = 0;
    pendingZoom = null;
  }

  function containerTop(): ZoomPoint {
    const rect = viewerContainer!.getBoundingClientRect();
    return { x: rect.left + rect.width / 2, y: rect.top };
  }

  let readingAnchor: {
    anchor: PageAnchor | null;
    width: number;
    height: number;
  } | null = null;

  let heldScrollTop: number | null = null;
  let pinnedToEnd = false;

  function rememberReadingAnchor() {
    if (!viewer || !viewerContainer || !isPdf) return;
    if (heldScrollTop !== null) {
      const ours = Math.abs(viewerContainer.scrollTop - heldScrollTop) <= 1;
      if (ours) return;
      heldScrollTop = null;
    }
    const width = viewerContainer.clientWidth;
    const height = viewerContainer.clientHeight;
    if (
      readingAnchor &&
      (readingAnchor.width !== width || readingAnchor.height !== height)
    )
      return;
    readingAnchor = { anchor: anchorAt(containerTop()), width, height };
    pinnedToEnd =
      viewerContainer.scrollHeight -
        viewerContainer.clientHeight -
        viewerContainer.scrollTop <=
      2;
  }

  function holdReadingPoint() {
    if (!viewerContainer || !readingAnchor?.anchor) return;
    holdAnchor(readingAnchor.anchor, containerTop());
    heldScrollTop = viewerContainer.scrollTop;
    readingAnchor = {
      anchor: readingAnchor.anchor,
      width: viewerContainer.clientWidth,
      height: viewerContainer.clientHeight,
    };
  }

  function pinToEnd() {
    if (
      !pinnedToEnd ||
      !viewerContainer ||
      viewer?.currentScaleValue !== "page-width"
    )
      return;
    viewerContainer.scrollTop = viewerContainer.scrollHeight;
    heldScrollTop = viewerContainer.scrollTop;
  }

  function fitToWidth(keepTop = false) {
    if (!viewer) return;
    stopZoomMotion();
    const wasAtTop = keepTop && (viewerContainer?.scrollTop ?? 0) <= 1;
    const centre = keepTop ? containerTop() : containerCentre();
    const anchor =
      keepTop && readingAnchor?.anchor
        ? readingAnchor.anchor
        : anchorAt(centre);
    viewer.currentScaleValue = "page-width";
    holdAnchor(anchor, centre);
    if (keepTop && viewerContainer) {
      heldScrollTop = viewerContainer.scrollTop;
      readingAnchor = {
        anchor,
        width: viewerContainer.clientWidth,
        height: viewerContainer.clientHeight,
      };
    }
    if (wasAtTop && viewerContainer) viewerContainer.scrollTop = 0;
    if (keepTop) pinToEnd();
    fitScale = viewer.currentScale;
    fitPercent = Math.round(fitScale * 100);
  }

  function applyScale(
    target: number,
    redrawMs: number,
    hold: { anchor: PageAnchor | null; point: ZoomPoint },
  ) {
    if (!viewer) return;
    const bounded = clamp(target, fitScale * ZOOM_OUT_LIMIT, ZOOM_MAX);
    viewer.updateScale({
      drawingDelay: redrawMs,
      scaleFactor: bounded / viewer.currentScale,
    });
    holdAnchor(hold.anchor, hold.point);
  }

  function tweenScale(target: number, point: ZoomPoint, onDone?: () => void) {
    stopZoomMotion();
    if (!viewer) return;
    const hold = { anchor: anchorAt(point), point };
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
      applyScale(target, 0, hold);
      onDone?.();
      return;
    }
    const from = viewer.currentScale;
    const started = performance.now();
    function step(now: number) {
      const progress = clamp((now - started) / ZOOM_TWEEN_MS, 0, 1);
      const scale = from * Math.pow(target / from, easeOut(progress));
      applyScale(scale, progress < 1 ? ZOOM_REDRAW_MS : 0, hold);
      if (progress < 1) {
        tweenFrame = requestAnimationFrame(step);
        return;
      }
      tweenFrame = 0;
      onDone?.();
    }
    tweenFrame = requestAnimationFrame(step);
  }

  function toggleZoom(x: number, y: number) {
    if (!viewer || pdfLoading) return;
    const point = { x, y };
    if (!atFit) tweenScale(fitScale, point, fitToWidth);
    else tweenScale(fitScale * ZOOM_TOGGLE, point);
  }

  function stepZoom(direction: 1 | -1) {
    if (!viewer || pdfLoading) return;
    const next =
      viewer.currentScale * (direction === 1 ? ZOOM_STEP : 1 / ZOOM_STEP);
    if (nearFit(next) || crossesFit(viewer.currentScale, next)) {
      tweenScale(fitScale, containerCentre(), fitToWidth);
      return;
    }
    tweenScale(next, containerCentre());
  }

  function nearFit(scale: number) {
    return scale <= fitScale * FIT_SNAP && scale >= fitScale / FIT_SNAP;
  }

  function crossesFit(from: number, to: number) {
    return (from - fitScale) * (to - fitScale) < 0 && !nearFit(from);
  }

  function zoomIn() {
    stepZoom(1);
  }
  function zoomOut() {
    stepZoom(-1);
  }

  function flushZoom() {
    zoomFrame = 0;
    const change = pendingZoom;
    pendingZoom = null;
    if (!change || !viewer) return;
    applyScale(baseScale * change.ratio, ZOOM_REDRAW_MS, {
      anchor: zoomAnchor,
      point: { x: change.x, y: change.y },
    });
  }

  const zoomSink: ZoomGestureSink = {
    zoomed: () => isZoomed,
    begin(x, y, pointers) {
      if (pointers > 1) {
        abandonEdits();
        dropPinchStroke();
      }
      stopZoomMotion();
      baseScale = viewer?.currentScale ?? 1;
      zoomAnchor = anchorAt({ x, y });
    },
    change(change) {
      if (!viewer || !viewerContainer) return;
      if (change.pointers === 1) {
        viewerContainer.scrollLeft -= change.dx;
        viewerContainer.scrollTop -= change.dy;
        return;
      }
      pendingZoom = change;
      zoomFrame ||= requestAnimationFrame(flushZoom);
    },
    end() {
      cancelAnimationFrame(zoomFrame);
      flushZoom();
      if (viewer && nearFit(viewer.currentScale)) fitToWidth();
    },
    toggle: toggleZoom,
  };

  const ZOOM_CONTROLS =
    ".annotationLayer a, .annotationLayer section, .annotationEditorLayer, input, button, [data-shape-ui]";

  const NO_DOUBLE_TAP_ZOOM =
    ".annotationLayer a, input, button, [data-shape-ui], .freeTextEditor, .freeTextAnnotation";

  function startsOn(event: Event, selector: string) {
    return !!(event.target as Element | null)?.closest(selector);
  }

  function goToPage(n: number) {
    if (!viewer || isNaN(n) || n < 1 || n > totalPages) return;
    viewer.currentPageNumber = n;
  }
  function prevPage() {
    goToPage(currentPage - 1);
  }
  function nextPage() {
    goToPage(currentPage + 1);
  }
  function handlePageInput(e: Event) {
    const input = e.target as HTMLInputElement;
    const n = parseInt(input.value, 10);
    if (!viewer || isNaN(n) || n < 1 || n > totalPages) {
      input.value = String(currentPage);
      return;
    }
    goToPage(n);
  }

  function handleZoomKeys(e: KeyboardEvent) {
    if (!viewer || !isPdf) return;
    if (activeViewer !== null && activeViewer !== viewerId) return;
    const target = e.target instanceof Element ? e.target : null;
    const key = zoomKey(e, inPagesSheet(target));
    if (!key) return;
    e.preventDefault();
    if (key === "reset") fitToWidth();
    else stepZoom(key === "in" ? 1 : -1);
  }

  const viewerId = Symbol("pdf viewer");

  $effect(() => {
    if (!zoomSurface) return;
    const surface = zoomSurface;
    activeViewer ??= viewerId;
    const claim = () => (activeViewer = viewerId);
    surface.addEventListener("pointerdown", claim, true);
    surface.addEventListener("focusin", claim, true);
    const detach = attachZoomGestures(zoomSurface, zoomSink, {
      touchPan: false,
      mousePanAtFit: true,
      mouseDrag: event =>
        (activeTool === "none" || (event as MouseEvent).button === 1) &&
        !startsOn(event, ZOOM_CONTROLS) &&
        !startsOn(event, "[data-shape-edit]") &&
        ((event as MouseEvent).button === 1 ||
          !startsOn(event, ".textLayer span")),
      doubleTap: event =>
        activeTool === "none" && !startsOn(event, NO_DOUBLE_TAP_ZOOM),
    });
    return () => {
      detach();
      stopZoomMotion();
      surface.removeEventListener("pointerdown", claim, true);
      surface.removeEventListener("focusin", claim, true);
      if (activeViewer === viewerId) activeViewer = null;
    };
  });

  // --- annotation tools ---
  function selectTool(tool: AnnotationTool) {
    if (readOnly || switching) return;
    selectedShapeId = null;
    pdfSelection = null;
    pdfSelecting = false;
    activeTool = activeTool === tool ? "none" : tool;
    if (activeTool === "pen") {
      const host = editorStyleHost();
      if (host?.hasSelection) {
        host.unselectAll?.();
        pushEditorStyle(host, "pen", pdfStyle.get("pen"));
      }
      if (saveStatus === "saved") saveStatus = "idle";
    }
    const mode =
      activeTool === "text"
        ? AnnotationEditorType.FREETEXT
        : activeTool === "pen"
          ? AnnotationEditorType.INK
          : activeTool === "highlight"
            ? AnnotationEditorType.HIGHLIGHT
            : AnnotationEditorType.NONE;
    eventBus?.dispatch("switchannotationeditormode", { source: viewer, mode });
  }

  // --- shape overlay drawing ---
  function pageAtPoint(clientX: number, clientY: number, forcePage?: number) {
    if (!viewer) return null;
    const candidates = forcePage
      ? [forcePage]
      : Array.from({ length: totalPages }, (_, i) => i + 1);
    for (const n of candidates) {
      const pv = viewer.getPageView(n - 1);
      if (!pv?.div) continue;
      const r = pv.div.getBoundingClientRect();
      const inside =
        clientX >= r.left &&
        clientX <= r.right &&
        clientY >= r.top &&
        clientY <= r.bottom;
      if (forcePage || inside) {
        const nx = Math.min(Math.max((clientX - r.left) / r.width, 0), 1);
        const ny = Math.min(Math.max((clientY - r.top) / r.height, 0), 1);
        return { page: n, nx, ny };
      }
    }
    return null;
  }

  const overlayPointers = new Set<number>();
  const shapeLayerId = `pdf-shapes-${crypto.randomUUID()}`;
  const gripReach =
    typeof matchMedia === "function" &&
    matchMedia("(any-pointer: coarse)").matches
      ? TOUCH_REACH
      : MOUSE_REACH;
  const GHOST_CLICK_MS = 400;
  let ghostClick: {
    pointerId: number;
    x: number;
    y: number;
    until: number;
  } | null = null;

  function swallowGhostClick(e: MouseEvent) {
    const ghost = ghostClick;
    if (!ghost || e.timeStamp > ghost.until) return;
    if (e instanceof PointerEvent && e.pointerId !== ghost.pointerId) return;
    if (Math.hypot(e.clientX - ghost.x, e.clientY - ghost.y) > TAP_SLOP) return;
    if (!(e.target as Element | null)?.closest?.("[data-shape-ui]")) return;
    ghostClick = null;
    e.preventDefault();
    e.stopPropagation();
  }
  const EDITOR_MODES = {
    ink: AnnotationEditorType.INK,
    highlight: AnnotationEditorType.HIGHLIGHT,
    text: AnnotationEditorType.FREETEXT,
  } as const;

  interface Drag {
    pointerId: number;
    x: number;
    y: number;
    touch: boolean;
    started: boolean;
  }

  let loupe = $state<ReturnType<typeof PdfLoupe> | null>(null);
  let pdfSelecting = false;
  let pdfPick: { point: Point; reach: number; rank: number } | null = null;
  let editGesture = $state(false);
  interface TapPick {
    point?: Point;
    reach: number;
    rank?: number;
  }
  let lastTap:
    | (TapMemory & {
        time: number;
        before: TapPick & { ref: AnnotationRef | null };
      })
    | null = null;
  let selectedPick: TapPick | null = null;
  let tapStart: (Drag & { onHandle: boolean }) | null = null;
  let drag: Drag | null = null;
  let draftOnSelection = false;
  let editorGesture: EditorGesture | null = null;

  const annotationSelection = $derived.by<AnnotationRef | null>(() => {
    const shape = shapes.find(item => item.id === selectedShapeId);
    return shape
      ? { kind: "shape", id: shape.id, page: shape.page }
      : pdfSelection;
  });

  function startDrag(e: PointerEvent): Drag {
    return {
      pointerId: e.pointerId,
      x: e.clientX,
      y: e.clientY,
      touch: e.pointerType === "touch",
      started: false,
    };
  }

  function passedSlop(current: Drag, e: PointerEvent) {
    if (current.started) return true;
    if (Math.hypot(e.clientX - current.x, e.clientY - current.y) <= TAP_SLOP)
      return false;
    current.started = true;
    editGesture = true;
    return true;
  }

  function pageDivOf(page: number): HTMLElement | null {
    return viewer?.getPageView(page - 1)?.div ?? null;
  }

  function clientOf(page: number, point: Point): Point | null {
    const box = pageDivOf(page)?.getBoundingClientRect();
    if (!box) return null;
    return {
      x: box.left + point.x * box.width,
      y: box.top + point.y * box.height,
    };
  }

  function trackLoupe(
    current: Drag,
    page: number,
    finger: Point,
    active: Point,
  ) {
    if (!current.touch) return;
    const pageDiv = pageDivOf(page);
    if (!pageDiv) return;
    loupe?.show(pageDiv);
    loupe?.move(finger, active);
  }

  function endDrag() {
    drag = null;
    if (editorGesture) clearEditorGesture(editorGesture);
    editorGesture = null;
    editGesture = false;
    loupe?.hide();
  }

  function annotationsAt(x: number, y: number, pointerType: string) {
    const hit = pageAtPoint(x, y);
    const pageDiv = hit ? pageDivOf(hit.page) : null;
    if (!hit || !pageDiv) return [];
    const targets = [
      ...pdfTargets(pageDiv, hit.page),
      ...shapeTargets(
        $state.snapshot(shapes),
        hit.page,
        pageDiv.getBoundingClientRect(),
        (viewer?.getPageView(hit.page - 1)?.scale ?? 1) * POINTS_TO_CSS,
      ),
    ];
    const reach = pointerType === "mouse" ? MOUSE_REACH : TOUCH_REACH;
    return pickAll(targets, { x, y }, reach);
  }

  function switchEditorMode(mode: number, editId?: string) {
    eventBus?.dispatch("switchannotationeditormode", {
      source: viewer,
      mode,
      editId,
    });
  }

  function leavePdfSelection() {
    if (!pdfSelection) return;
    pdfSelection = null;
    pdfSelecting = false;
    switchEditorMode(AnnotationEditorType.NONE);
  }

  function selectAnnotation(
    ref: AnnotationRef | null,
    point?: Point,
    reach = TOUCH_REACH,
    rank = 0,
  ) {
    if (ref?.kind === "shape") {
      leavePdfSelection();
      selectShape(ref.id);
      return;
    }
    selectedShapeId = null;
    if (!ref) {
      leavePdfSelection();
      return;
    }
    if (sameRef(ref, pdfSelection)) return;
    const mode = EDITOR_MODES[ref.kind as keyof typeof EDITOR_MODES];
    pdfPick = point ? { point, reach, rank } : null;
    pdfSelecting = true;
    pdfSelection = ref;
    if (lastEditorMode === mode) {
      focusPickedEditor();
      return;
    }
    if (lastEditorMode !== AnnotationEditorType.NONE)
      switchEditorMode(AnnotationEditorType.NONE);
    switchEditorMode(mode);
  }

  const FOCUS_ATTEMPTS = 12;

  function focusPickedEditor(attempt = 0) {
    const ref = pdfSelection;
    const pageDiv = ref ? pageDivOf(ref.page) : null;
    if (!ref || !pdfPick || !pageDiv) return;
    const editor = editorAt(
      pageDiv,
      ref.page,
      ref.kind,
      pdfPick.point,
      pdfPick.reach,
      pdfPick.rank,
    );
    if (!editor) {
      if (attempt < FOCUS_ATTEMPTS)
        requestAnimationFrame(() => focusPickedEditor(attempt + 1));
      return;
    }
    pdfSelection = { ...ref, id: editor.id };
    editor.focus({ preventScroll: true });
    const host = editorStyleHost();
    const picked = host?.getEditor?.(editor.id);
    // PDF.js does not always select on focus, including when focus is already on the editor.
    if (picked && host?.firstSelectedEditor !== picked)
      host?.setSelected?.(picked);
  }

  function deleteSelected() {
    if (readOnly || switching) return;
    if (selectedShapeId) {
      void deleteSelectedShape();
      return;
    }
    if (!pdfSelection) return;
    eventBus?.dispatch("editingaction", { source: viewer, name: "delete" });
    leavePdfSelection();
    markChanged();
  }

  function readingPointerDown(e: PointerEvent) {
    if (isReplay(e)) return;
    const target = e.target as Element | null;
    if (
      activeTool === "pen" &&
      saveStatus === "saved" &&
      e.isPrimary &&
      e.button === 0 &&
      target?.closest(".annotationEditorLayer.inkEditing")
    )
      saveStatus = "idle";
    tapStart = {
      ...startDrag(e),
      onHandle: !!target?.closest?.("[data-shape-handle], .resizer"),
    };
    if (!pdfSelecting || !pdfSelection) return;
    if (target?.closest?.(".selectedEditor")) {
      drag = startDrag(e);
      if (e.pointerType !== "touch" || !target) return;
      editorGesture = beginEditorGesture(target, {
        x: e.clientX,
        y: e.clientY,
      });
      if (editorGesture) e.stopPropagation();
      return;
    }
    e.stopPropagation();
    if (e.pointerType === "mouse") leavePdfSelection();
  }

  function readingPointerMove(e: PointerEvent) {
    if (!drag || drag.pointerId !== e.pointerId || shapeEdit || draftShape)
      return;
    if (!passedSlop(drag, e)) return;
    const hit = pageAtPoint(e.clientX, e.clientY);
    const finger = { x: e.clientX, y: e.clientY };
    if (editorGesture) {
      e.stopPropagation();
      const transform = previewEditorGesture(editorGesture, finger);
      if (hit) trackLoupe(drag, hit.page, finger, finger);
      loupe?.mirrorEditor(editorGesture.editor, transform);
      return;
    }
    if (hit) trackLoupe(drag, hit.page, finger, finger);
  }

  function readingPointerUp(e: PointerEvent) {
    const start = tapStart;
    tapStart = null;
    if (drag?.pointerId === e.pointerId && editorGesture && drag.started) {
      const gesture = editorGesture;
      editorGesture = null;
      endDrag();
      commitEditorGesture(gesture);
      markChanged(true);
      return;
    }
    if (drag?.pointerId === e.pointerId && !shapeEdit && !draftShape) endDrag();
    if (!start || start.pointerId !== e.pointerId) return;
    if (Math.hypot(e.clientX - start.x, e.clientY - start.y) > TAP_SLOP) return;
    if (start.onHandle || activeTool !== "none" || readOnly || switching)
      return;
    if (
      (e.target as Element | null)?.closest?.(
        "[data-shape-ui], button, input, a",
      )
    )
      return;
    const point = { x: e.clientX, y: e.clientY };
    const reach = e.pointerType === "mouse" ? MOUSE_REACH : TOUCH_REACH;
    const hits = annotationsAt(point.x, point.y, e.pointerType);
    ghostClick = {
      pointerId: e.pointerId,
      x: e.clientX,
      y: e.clientY,
      until: e.timeStamp + GHOST_CLICK_MS,
    };
    const previous = lastTap;
    if (completesDoubleTap(previous, point, e.timeStamp)) {
      lastTap = null;
      if (hits[0]?.kind === "text") {
        openTextBox(hits[0], point, reach);
        return;
      }
      const before = previous!.before;
      selectAnnotation(before.ref, before.point, before.reach, before.rank);
      return;
    }
    const next = nextPick(hits, annotationSelection, point, previous);
    const rank = Math.max(
      hits
        .filter(hit => hit.kind === next?.kind)
        .findIndex(hit => sameRef(hit, next)),
      0,
    );
    lastTap = {
      point,
      hits,
      time: e.timeStamp,
      before: { ref: annotationSelection, ...(selectedPick ?? { reach }) },
    };
    selectAnnotation(next, point, reach, rank);
    selectedPick = { point, reach, rank };
  }

  function completesDoubleTap(
    previous: typeof lastTap,
    point: Point,
    time: number,
  ) {
    return (
      !!previous &&
      time - previous.time < DOUBLE_TAP_MS &&
      Math.hypot(point.x - previous.point.x, point.y - previous.point.y) <
        DOUBLE_TAP_SLOP
    );
  }

  function openTextBox(ref: AnnotationRef, point: Point, reach: number) {
    selectAnnotation(ref, point, reach);
    let attempts = 0;
    function open() {
      const pageDiv = pageDivOf(ref.page);
      const editor = pageDiv
        ? editorAt(pageDiv, ref.page, "text", point, reach)
        : undefined;
      if (!editor) {
        if (attempts++ < FOCUS_ATTEMPTS) requestAnimationFrame(open);
        return;
      }
      editor.dispatchEvent(
        new MouseEvent("dblclick", {
          bubbles: true,
          clientX: point.x,
          clientY: point.y,
        }),
      );
    }
    requestAnimationFrame(open);
  }

  function readingPointerCancel(e: PointerEvent) {
    if (tapStart?.pointerId === e.pointerId) tapStart = null;
    if (drag?.pointerId === e.pointerId && !shapeEdit && !draftShape) endDrag();
  }

  $effect(() => {
    if (!viewerContainer) return;
    const container = viewerContainer;
    const listeners: [string, (e: PointerEvent) => void][] = [
      ["pointerdown", readingPointerDown],
      ["pointermove", readingPointerMove],
      ["pointerup", readingPointerUp],
      ["pointercancel", readingPointerCancel],
    ];
    for (const [type, listener] of listeners)
      container.addEventListener(type, listener as EventListener, true);
    window.addEventListener("click", swallowGhostClick, true);
    return () => {
      window.removeEventListener("click", swallowGhostClick, true);
      for (const [type, listener] of listeners)
        container.removeEventListener(type, listener as EventListener, true);
    };
  });

  function gripPointerDown(e: PointerEvent, part: ShapePart) {
    if (readOnly || switching) return;
    if (e.pointerType === "mouse" && e.button !== 0) return;
    if (part === "move" && activeTool === "shape") return;
    e.preventDefault();
    e.stopPropagation();
    overlayPointers.add(e.pointerId);
    if (overlayPointers.size > 1) {
      abandonEdits();
      return;
    }
    const shape = shapes.find(item => item.id === selectedShapeId);
    const hit = shape ? pageAtPoint(e.clientX, e.clientY, shape.page) : null;
    if (!shape || !hit) return;
    shapeEdit = beginPdfShapeEdit($state.snapshot(shape), part, hit.nx, hit.ny);
    drag = startDrag(e);
    overlayElement?.setPointerCapture(e.pointerId);
  }

  function overlayPointerDown(e: PointerEvent) {
    if (readOnly || switching || activeTool !== "shape") return;
    if (e.pointerType === "mouse" && e.button !== 0) return;
    overlayPointers.add(e.pointerId);
    if (overlayPointers.size > 1) {
      abandonEdits();
      return;
    }
    const hit = pageAtPoint(e.clientX, e.clientY);
    if (!hit) return;
    e.preventDefault();
    drag = startDrag(e);
    draftOnSelection = !!(e.target as Element | null)?.closest?.(".grip-body");
    draftShape = {
      id: crypto.randomUUID(),
      page: hit.page,
      type: shapeType,
      x0: hit.nx,
      y0: hit.ny,
      x1: hit.nx,
      y1: hit.ny,
      ...newShapeStyleFields(shapeType, pdfStyle.get(shapeGroup(shapeType))),
    };
    overlayElement?.setPointerCapture(e.pointerId);
  }

  function overlayPointerMove(e: PointerEvent) {
    if (overlayPointers.size > 1 || !drag || drag.pointerId !== e.pointerId)
      return;
    if (!passedSlop(drag, e)) return;
    const finger = { x: e.clientX, y: e.clientY };
    if (shapeEdit) {
      const hit = pageAtPoint(e.clientX, e.clientY, shapeEdit.shape.page);
      if (!hit) return;
      const changed = editPdfShape(shapeEdit, hit.nx, hit.ny);
      shapes = shapes.map(shape => (shape.id === changed.id ? changed : shape));
      const active =
        shapeEdit.part === "move"
          ? finger
          : clientOf(changed.page, handlePoint(changed, shapeEdit.part));
      trackLoupe(drag, changed.page, finger, active ?? finger);
      return;
    }
    if (!draftShape) return;
    const hit = pageAtPoint(e.clientX, e.clientY, draftShape.page);
    if (!hit) return;
    draftShape = { ...draftShape, x1: hit.nx, y1: hit.ny };
    const corner = clientOf(draftShape.page, { x: hit.nx, y: hit.ny });
    trackLoupe(drag, draftShape.page, finger, corner ?? finger);
  }

  function overlayPointerUp(e: PointerEvent) {
    overlayPointers.delete(e.pointerId);
    if (drag?.pointerId !== e.pointerId) return;
    endDrag();
    if (shapeEdit) {
      const before = shapeEdit.shape;
      shapeEdit = null;
      const current = shapes.find(shape => shape.id === before.id);
      if (current && JSON.stringify(current) !== JSON.stringify(before))
        markChanged(true);
      return;
    }
    if (!draftShape) return;
    const big =
      Math.abs(draftShape.x1 - draftShape.x0) > 0.005 ||
      Math.abs(draftShape.y1 - draftShape.y0) > 0.005;
    if (big) {
      shapes = [...shapes, draftShape];
      selectShape(draftShape.id);
      markChanged(true);
    } else if (!draftOnSelection) selectedShapeId = null;
    draftShape = null;
  }

  function overlayPointerCancel(e: PointerEvent) {
    overlayPointers.delete(e.pointerId);
    abandonEdits();
  }

  function committedShapes(): PdfShape[] {
    const editing = shapeEdit?.shape;
    const current = $state.snapshot(shapes);
    return editing
      ? current.map(shape => (shape.id === editing.id ? editing : shape))
      : current;
  }

  function abandonEdits() {
    cancelShapeEdit();
    draftShape = null;
    endDrag();
  }

  // pdf.js keeps the first finger's stroke when it already has more than 10 points as the second finger lands.
  function dropPinchStroke() {
    const bus = loaded?.eventBus;
    const layer = viewerContainer?.querySelector(
      ".annotationEditorLayer.drawing",
    );
    if (activeTool !== "pen" || !bus || !layer) return;
    const watch = new MutationObserver(() => {
      if (layer.classList.contains("drawing")) return;
      watch.disconnect();
      bus.dispatch("editingaction", { source: viewer, name: "undo" });
    });
    watch.observe(layer, { attributes: true, attributeFilter: ["class"] });
    setTimeout(() => watch.disconnect(), 1000);
  }

  function cancelShapeEdit() {
    if (!shapeEdit) return;
    const original = shapeEdit.shape;
    shapes = shapes.map(shape => (shape.id === original.id ? original : shape));
    shapeEdit = null;
  }

  async function deleteSelectedShape() {
    const ctx = loaded;
    const picked = selectedShapeId;
    if (!ctx || !picked || readOnly || switching) return;
    await recordHistory(ctx);
    const target = shapes.find(shape => shape.id === picked);
    if (loaded !== ctx || !target || readOnly || switching) return;
    shapes = shapes.filter(shape => shape.id !== target.id);
    selectedShapeId = null;
    markChanged();
    const deleted = recordHistory(ctx).then(() => annotationHistory?.currentId);
    notice.undo("Shape deleted", async () => {
      if (
        loaded !== ctx ||
        destroyed ||
        ctx.readOnly ||
        readOnly ||
        switching
      ) {
        throw new Error("Open the PDF again to bring this shape back.");
      }
      const recorded = await deleted;
      await recordHistory(ctx);
      if (annotationHistory?.currentId !== recorded) {
        throw new Error("Use Undo in the toolbar to bring this shape back.");
      }
      await stepHistory("undo");
    });
  }

  function handleHistoryKeys(event: KeyboardEvent) {
    if (!viewer || !isPdf || readOnly || (switching && !stepping)) return;
    if (activeViewer !== null && activeViewer !== viewerId) return;
    const target = event.target instanceof Element ? event.target : null;
    const typing = !!target?.closest(TEXT_ENTRY);
    const direction = historyShortcut(event, typing);
    if (!direction) return;
    const layer = target?.closest(OTHER_LAYER);
    const sidePanel = layer?.getAttribute("aria-modal") === "false";
    if (exportOpen || (layer && !sidePanel && !inPagesSheet(layer))) {
      event.preventDefault();
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (direction === "undo" && activity.hasUndo) void activity.undo();
    else void stepHistory(direction);
  }

  function inPagesSheet(target: Element | null) {
    return pageNavOpen && !!target?.closest("[data-pdf-pages]");
  }

  const NUDGE_KEYS: Record<string, Point> = {
    ArrowLeft: { x: -1, y: 0 },
    ArrowRight: { x: 1, y: 0 },
    ArrowUp: { x: 0, y: -1 },
    ArrowDown: { x: 0, y: 1 },
  };

  function nudgeSelectedShape(step: Point) {
    const shape = shapes.find(item => item.id === selectedShapeId);
    const box = shape ? pageDivOf(shape.page)?.getBoundingClientRect() : null;
    if (!shape || !box) return;
    const moved = movePdfShape(shape, step.x / box.width, step.y / box.height);
    shapes = shapes.map(item => (item.id === moved.id ? moved : item));
    markChanged();
  }

  function handleShapeKeys(event: KeyboardEvent) {
    if (readOnly || switching || !annotationSelection) return;
    if (layerStack.overlays > 0 || event.defaultPrevented) return;
    if (event.key === "Escape" && layerStack.has("readerTop")) return;
    if (
      (event.target as Element | null)?.closest(
        "input,textarea,[contenteditable=true],[data-shape-ui]",
      )
    )
      return;
    const nudge = NUDGE_KEYS[event.key];
    const handled =
      event.key === "Escape" ||
      event.key === "Delete" ||
      event.key === "Backspace" ||
      (!!nudge && !!selectedShapeId);
    if (!handled) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") selectAnnotation(null);
    else if (nudge) {
      const size = event.shiftKey ? 10 : 1;
      nudgeSelectedShape({ x: nudge.x * size, y: nudge.y * size });
    } else deleteSelected();
  }

  function syncOverlay() {
    if (!overlayElement || !viewerElement) return;
    const style = overlayElement.style;
    style.left = `${viewerElement.offsetLeft}px`;
    style.top = `${viewerElement.offsetTop}px`;
    style.width = `${Math.max(viewerElement.offsetWidth, viewerElement.scrollWidth)}px`;
    style.height = `${Math.max(viewerElement.offsetHeight, viewerElement.scrollHeight)}px`;
  }

  function bumpLayout() {
    syncOverlay();
    layoutVersion += 1;
  }

  const POINTS_TO_CSS = 96 / 72;

  const renderedShapes = $derived.by(() => {
    void layoutVersion;
    const all = draftShape ? [...shapes, draftShape] : shapes;
    if (!viewer || !viewerElement || !overlayElement) return [];
    if (viewVersion === "original") return [];
    const o = viewerElement.getBoundingClientRect();
    return all
      .map(s => {
        const pv = viewer.getPageView(s.page - 1);
        if (!pv?.div) return null;
        const r = pv.div.getBoundingClientRect();
        const ax = r.left - o.left + s.x0 * r.width;
        const ay = r.top - o.top + s.y0 * r.height;
        const bx = r.left - o.left + s.x1 * r.width;
        const by = r.top - o.top + s.y1 * r.height;
        const pt = pv.scale * POINTS_TO_CSS;
        const look = resolveShapeStyle(s, "screen");
        return {
          ...s,
          ax,
          ay,
          bx,
          by,
          left: Math.min(ax, bx),
          top: Math.min(ay, by),
          w: Math.abs(bx - ax),
          h: Math.abs(by - ay),
          look,
          stroke: Math.max(1, look.width * pt),
          outline:
            s.type === "arrow" && s.strokeWidth !== undefined
              ? arrowOutline(
                  { x: ax, y: ay },
                  { x: bx, y: by },
                  Math.max(1, look.width * pt),
                  s.headSize,
                  s.headHeight,
                )
              : null,
          head:
            s.type === "arrow" && s.strokeWidth === undefined
              ? arrowHead(
                  { x: ax, y: ay },
                  { x: bx, y: by },
                  Math.max(1, look.width * pt),
                  false,
                )
              : null,
        };
      })
      .filter(Boolean) as (Shape & {
      ax: number;
      ay: number;
      bx: number;
      by: number;
      left: number;
      top: number;
      w: number;
      h: number;
      stroke: number;
      outline: ReturnType<typeof arrowOutline>;
      head: ReturnType<typeof arrowHead>;
      look: ReturnType<typeof resolveShapeStyle>;
    })[];
  });

  const selectedShape = $derived(
    renderedShapes.find(shape => shape.id === selectedShapeId) ?? null,
  );

  const RING_UNDER = {
    fill: "none",
    stroke: "rgba(16, 16, 20, 0.72)",
    "stroke-width": 4,
    "stroke-linecap": "round",
  } as const;
  const RING = {
    fill: "none",
    stroke: "#fff",
    "stroke-width": 1.5,
    "stroke-dasharray": "6 5",
    "stroke-linecap": "round",
  } as const;

  const grip = $derived.by(() => {
    if (!selectedShape || readOnly || switching || draftShape) return null;
    if (activeTool !== "none" && activeTool !== "shape") return null;
    const pixels = {
      ...selectedShape,
      x0: selectedShape.ax,
      y0: selectedShape.ay,
      x1: selectedShape.bx,
      y1: selectedShape.by,
    };
    return shapeHandles(pixels).map(part => {
      const point = handlePoint(pixels, part);
      const area = handleArea(pixels, part, 1, 1);
      const outX = area.left + area.width / 2 - point.x;
      const outY = area.top + area.height / 2 - point.y;
      return {
        part,
        area,
        ...point,
        cursor: isStroke(selectedShape.type)
          ? "crosshair"
          : outX * outY > 0
            ? "nwse-resize"
            : "nesw-resize",
      };
    });
  });

  $effect(() => {
    if (!zoomSurface) return;
    const surface = zoomSurface;
    return replayDroppedTaps(surface);
  });

  $effect(() => {
    const entrance = zoomSurface?.closest(".emerge-animation");
    if (!entrance) return;
    entrance.addEventListener("animationend", bumpLayout);
    return () => entrance.removeEventListener("animationend", bumpLayout);
  });

  function layerHasContent(layer: PdfAnnotationLayer | null) {
    return (
      !!layer && (layer.shapes.length > 0 || layer.pdfDeltaBase64.length > 0)
    );
  }

  function layerKey(layer: PdfAnnotationLayer) {
    return `${layer.pdfDeltaBase64}|${JSON.stringify(layer.shapes)}`;
  }

  function layerContentKey(layer: PdfAnnotationLayer) {
    return `${pdfFingerprint(layer)}|${JSON.stringify(layer.shapes)}`;
  }

  function openedFrom(ctx: LoadedPdf): PdfOpenedFrom {
    return { delta: ctx.delta };
  }

  /** The verified original, held only where PDFs are not range-read. */
  async function heldOriginal(ctx: LoadedPdf): Promise<Uint8Array> {
    if (!ctx.source.original) {
      const data = await ctx.document.getData();
      ctx.source.original = await verifyPdfOriginalBytes(
        data.slice(0, data.length - ctx.delta.length),
        ctx.target.originalContentHash,
      );
      ctx.originalLength = ctx.source.original.length;
    }
    return ctx.source.original;
  }

  async function originalCopy(ctx: LoadedPdf): Promise<Uint8Array> {
    if (ctx.source.ranged) return readOriginalBytes(ctx.source.url, ctx.target);
    return (await heldOriginal(ctx)).slice();
  }

  function refuseUnverified(ctx: LoadedPdf, failure: unknown) {
    if (loaded !== ctx || ctx.readOnly) return;
    error(
      `The original PDF of ${ctx.target.memoryId} failed verification: ${String(failure)}`,
    );
    ctx.readOnly = true;
    if (attachmentId) refusedOriginal = { attachmentId, failure };
    restartViewer();
  }

  function watchVerification(ctx: LoadedPdf, size: Promise<number>) {
    ctx.verified = size.then(bytes => {
      ctx.originalLength ??= bytes;
      if (bytes !== ctx.originalLength)
        throw new Error("The original PDF did not match its imported hash.");
    });
    ctx.verified.catch(failure => refuseUnverified(ctx, failure));
  }

  /** Saves and exports wait for this; reading and drawing do not. */
  function ensureVerified(ctx: LoadedPdf): Promise<void> {
    if (!ctx.verified) {
      if (ctx.source.ranged)
        watchVerification(ctx, verifiedPdfOriginalSize(ctx.target));
      else {
        ctx.verified = heldOriginal(ctx).then(() => {});
        ctx.verified.catch(failure => refuseUnverified(ctx, failure));
      }
    }
    return ctx.verified!;
  }

  function openSource(
    ctx: LoadedPdf,
    delta: Uint8Array,
    onFailure: (reason: unknown) => void,
  ) {
    if (ctx.source.ranged)
      return createLoadingTask(ctx.source.url, onFailure, delta);
    return heldOriginal(ctx).then(original => ({
      task: getDocument({
        data: joinPdfBytes(original, delta),
        useWorkerFetch: false,
        isOffscreenCanvasSupported: false,
        worker: readerWorker(),
      }),
      originalLength: original.length,
    }));
  }

  async function commitEditorOf(ctx: LoadedPdf) {
    const editor = ctx.viewer;
    const bus = ctx.eventBus;
    if (!editor || !bus) return;
    const mode = editor.annotationEditorMode;
    if (
      mode === AnnotationEditorType.NONE ||
      mode === AnnotationEditorType.DISABLE
    )
      return;
    commitOpenFreeText(editor.viewer);
    await new Promise<void>((resolve, reject) => {
      const timeout = window.setTimeout(() => {
        bus.off("annotationeditormodechanged", done);
        reject(new Error("PDF editor did not finish committing its changes"));
      }, 10000);
      function done() {
        window.clearTimeout(timeout);
        bus.off("annotationeditormodechanged", done);
        resolve();
      }
      bus.on("annotationeditormodechanged", done);
      editor.annotationEditorMode = { mode: AnnotationEditorType.NONE };
    });
  }

  function clearAnnotationSelection() {
    selectedShapeId = null;
    pdfSelection = null;
    pdfSelecting = false;
  }

  async function commitAndLeaveTool() {
    if (loaded) await commitEditorOf(loaded);
    activeTool = "none";
    clearAnnotationSelection();
  }

  function markChanged(step = false, record = true) {
    const ctx = loaded;
    if (!ctx || ctx.readOnly || destroyed || viewVersion === "original") return;
    ctx.leaveOnNext = false;
    ctx.changes += 1;
    isDirty = true;
    ensureVerified(ctx).catch(() => {});
    clearTimeout(autosaveTimer);
    autosaveTimer = setTimeout(() => {
      if (loaded === ctx) void requestSave(ctx);
    }, AUTOSAVE_MS);
    if (stepping || !record) return;
    historyDirty = true;
    clearTimeout(historyTimer);
    if (step) void recordHistory(ctx);
    else historyTimer = setTimeout(() => void recordHistory(ctx), HISTORY_MS);
  }

  function syncHistoryButtons() {
    canUndo = annotationHistory?.canUndo ?? false;
    canRedo = annotationHistory?.canRedo ?? false;
  }

  function resetHistory(layer: PdfAnnotationLayer | null) {
    clearTimeout(historyTimer);
    historyEpoch += 1;
    historyDirty = false;
    afterPagesInit = null;
    annotationHistory = createPdfHistory(layer ?? EMPTY_LAYER);
    syncHistoryButtons();
  }

  function recordHistory(ctx: LoadedPdf): Promise<boolean> {
    clearTimeout(historyTimer);
    let captured = true;
    historyQueue = historyQueue.then(async () => {
      const timeline = annotationHistory;
      if (
        !historyDirty ||
        !timeline ||
        loaded !== ctx ||
        ctx.readOnly ||
        destroyed ||
        viewVersion === "original"
      )
        return;
      const epoch = historyEpoch;
      const document = ctx.document;
      historyDirty = false;
      try {
        const layer = await capturePdfAnnotationLayer(
          openedFrom(ctx),
          document,
          ctx.shapes(),
        );
        if (epoch !== historyEpoch || loaded !== ctx) {
          historyDirty = true;
          return;
        }
        timeline.record(layer);
        syncHistoryButtons();
      } catch (failure) {
        historyDirty = true;
        captured = false;
        warn(`Failed to record PDF annotation history: ${String(failure)}`);
      }
    });
    return historyQueue.then(() => captured);
  }

  function rearm(tool: AnnotationTool) {
    if (tool === "none" || readOnly || switching) return;
    activeTool = "none";
    selectTool(tool);
  }

  let stepQueue: ("undo" | "redo")[] = [];
  let stepRun: Promise<void> | null = null;

  function stepHistory(direction: "undo" | "redo"): Promise<void> {
    if (!stepRun && stepOpenStroke(direction)) return Promise.resolve();
    if (stepQueue.length < HISTORY_STEPS) stepQueue.push(direction);
    stepRun ??= drainSteps().finally(() => (stepRun = null));
    return stepRun;
  }

  function stepOpenStroke(direction: "undo" | "redo") {
    const bus = loaded?.eventBus;
    if (!bus || activeTool !== "pen" || switching) return false;
    const steps = direction === "undo" ? openStrokes : undoneStrokes;
    if (steps === 0) return false;
    bus.dispatch("editingaction", { source: viewer, name: direction });
    openStrokes += direction === "undo" ? -1 : 1;
    undoneStrokes += direction === "undo" ? 1 : -1;
    markChanged(false, false);
    return true;
  }

  async function drainSteps() {
    while (stepQueue.length) {
      const directions = stepQueue;
      stepQueue = [];
      await applySteps(directions);
    }
  }

  async function applySteps(directions: ("undo" | "redo")[]) {
    const ctx = loaded;
    const timeline = annotationHistory;
    if (
      !ctx ||
      !timeline ||
      switching ||
      pdfLoading ||
      readOnly ||
      ctx.readOnly
    )
      return;
    const tool = activeTool;
    stepping = true;
    switching = true;
    const before = {
      shapes: $state.snapshot(shapes),
      selected: selectedShapeId,
    };
    const applied: ("undo" | "redo")[] = [];
    let rearmNow = true;
    try {
      cancelShapeEdit();
      draftShape = null;
      overlayPointers.clear();
      const hasPendingEditorEdit =
        openStrokes > 0 ||
        hasUnfinishedFreeText(ctx.viewer?.viewer) ||
        styleEditOpen;
      await commitAndLeaveTool();
      historyDirty ||= hasPendingEditorEdit;
      if (!(await recordHistory(ctx))) {
        throw new Error("The latest edit could not be captured. Try again.");
      }
      let last: HistoryStep | null = null;
      let pdfChanged = false;
      for (const direction of directions) {
        const step = direction === "undo" ? timeline.undo() : timeline.redo();
        if (!step) continue;
        applied.push(direction);
        last = step;
        pdfChanged ||= step.pdfChanged;
      }
      if (!last) return;
      historyEpoch += 1;
      shapes = last.layer.shapes;
      clearAnnotationSelection();
      if (pdfChanged) {
        rearmNow = false;
        let timer: ReturnType<typeof setTimeout> | undefined;
        const pagesReady = new Promise<boolean>(resolve => {
          afterPagesInit = () => resolve(true);
          timer = setTimeout(() => resolve(false), PAGES_READY_MS);
        });
        await reloadDocument(ctx, layerDelta(last.layer));
        rearmNow = await pagesReady;
        clearTimeout(timer);
        afterPagesInit = null;
      }
      markChanged();
    } catch (failure) {
      for (const direction of applied.reverse()) {
        if (direction === "undo") timeline.redo();
        else timeline.undo();
      }
      if (applied.length) {
        shapes = before.shapes;
        selectedShapeId = before.selected;
      }
      afterPagesInit = null;
      error(`Failed to step PDF annotations: ${String(failure)}`);
      notice.error(`Couldn't ${directions[0]}`, String(failure));
    } finally {
      switching = false;
      stepping = false;
      syncHistoryButtons();
      if (rearmNow) rearm(tool);
    }
  }

  function showSaved() {
    saveStatus = "saved";
    clearTimeout(savedTimer);
    savedTimer = setTimeout(() => {
      if (saveStatus === "saved") saveStatus = "idle";
    }, SAVED_VISIBLE_MS);
  }

  async function persistOnce(
    ctx: LoadedPdf,
    commit: boolean,
  ): Promise<boolean> {
    const live = () => loaded === ctx && !destroyed;
    if (ctx.readOnly || (live() && viewVersion === "original")) return true;
    if (reloadGate) await reloadGate;
    const started = ctx.changes;
    if (started === ctx.saved && !commit) {
      if (live() && saveStatus === "failed") saveStatus = "idle";
      return true;
    }
    try {
      if (commit) {
        await commitEditorOf(ctx);
        if (live()) {
          activeTool = "none";
          clearAnnotationSelection();
        }
      }
      await ensureVerified(ctx);
      // Undo or redo may have started reloading while the original was checked.
      while (reloadGate) await reloadGate;
      const layer = await capturePdfAnnotationLayer(
        openedFrom(ctx),
        ctx.document,
        ctx.shapes(),
      );
      const key = layerKey(layer);
      const writes = key !== ctx.savedKey;
      const content = writes ? layerContentKey(layer) : ctx.savedContentKey;
      const contentChanged = content !== ctx.savedContentKey;
      if (writes && live()) {
        if (contentChanged) saveStatus = "saving";
        clearTimeout(savedTimer);
      }
      if (writes) {
        ctx.revision = await savePdfAnnotationLayer(
          ctx.target,
          ctx.revision,
          layer,
        );
        ctx.savedKey = key;
        ctx.savedContentKey = content;
        if (live()) hasLayer = layerHasContent(layer);
      }
      ctx.saved = hasUnfinishedFreeText(ctx.viewer?.viewer)
        ? ctx.saved
        : started;
      if (ctx.target.spaceId)
        await invalidate(`vault:memory:${ctx.target.memoryId}`);
      ctx.failure = null;
      ctx.leaveOnNext = false;
      if (!live()) return true;
      isDirty = ctx.changes !== ctx.saved;
      if (contentChanged && !isDirty && openStrokes === 0) showSaved();
      else saveStatus = "idle";
      return true;
    } catch (failure) {
      error(
        `Failed to save PDF annotation layer for ${ctx.target.memoryId}: ${String(failure)}`,
      );
      ctx.failure = String(failure);
      const terminal = isTerminalPdfSaveFailure(ctx.failure);
      notice.error(
        "Couldn't save annotations",
        ctx.holding && (ctx.closing || !terminal)
          ? `${ctx.failure} Leave again to discard the changes.`
          : ctx.failure,
      );
      if (live())
        saveStatus = String(failure).includes("changed elsewhere")
          ? "stale"
          : "failed";
      return false;
    }
  }

  function requestSave(ctx: LoadedPdf, commit = false): Promise<boolean> {
    ctx.commit ||= commit;
    if (ctx.running) {
      ctx.again = true;
      return ctx.running;
    }
    ctx.running = Promise.resolve().then(async () => {
      let saved = true;
      try {
        do {
          ctx.again = false;
          const commitNow = ctx.commit;
          ctx.commit = false;
          saved = await persistOnce(ctx, commitNow);
        } while (ctx.again && saved);
        return saved;
      } finally {
        ctx.running = null;
      }
    });
    return ctx.running;
  }

  function flushNow() {
    const ctx = loaded;
    if (!ctx || ctx.readOnly || viewVersion === "original") return;
    const editing = editorOpen(ctx);
    if (ctx.changes === ctx.saved && !editing) return;
    clearTimeout(autosaveTimer);
    void requestSave(ctx, editing);
  }

  function handleVisibility() {
    const ctx = loaded;
    if (document.visibilityState === "hidden") {
      const mode = editorOpen(ctx) ? ctx!.viewer.annotationEditorMode : null;
      resumeMode =
        mode === AnnotationEditorType.INK && activeTool !== "pen" ? null : mode;
      flushNow();
      return;
    }
    if (resumeMode === null || !ctx || readOnly) return;
    const mode = resumeMode;
    resumeMode = null;
    if (mode === AnnotationEditorType.INK && activeTool === "none") {
      selectTool("pen");
      return;
    }
    ctx.eventBus?.dispatch("switchannotationeditormode", {
      source: ctx.viewer,
      mode,
    });
  }

  function retrySave() {
    if (loaded) void requestSave(loaded);
  }

  function watchStorage(doc: any) {
    (
      doc.annotationStorage as unknown as { onSetModified: (() => void) | null }
    ).onSetModified = function () {
      if (loaded?.document === doc) markChanged();
    };
  }

  function applyEditorAvailability() {
    try {
      viewer.annotationEditorMode = { mode: AnnotationEditorType.NONE };
    } catch (e) {
      warn(`Failed to reset the PDF editor mode: ${String(e)}`);
    }
  }

  async function reloadDocument(ctx: LoadedPdf, delta: Uint8Array) {
    let release = () => {};
    reloadGate = new Promise<void>(resolve => (release = resolve));
    try {
      await loadDelta(ctx, delta);
    } finally {
      reloadGate = null;
      release();
    }
  }

  async function loadDelta(ctx: LoadedPdf, delta: Uint8Array) {
    if (!viewer || loaded !== ctx) return;
    const loadSession = session;
    const opened = await openSource(ctx, delta, reason =>
      showRangeReadFailure(reason, loadSession),
    );
    const task = opened.task;
    let doc: any;
    try {
      const length = opened.originalLength;
      if (length !== null && length !== (ctx.originalLength ??= length))
        throw new Error("The original PDF changed while it was open");
      doc = await task.promise;
    } catch (failure) {
      await task.destroy();
      throw failure;
    }
    if (loadSession !== session || destroyed || loaded !== ctx) {
      await task.destroy();
      return;
    }
    const previous = ctx.document;
    pendingView = {
      fit: viewer.currentScaleValue === "page-width",
      scale: viewer.currentScale,
      left: viewerContainer?.scrollLeft ?? 0,
      top: viewerContainer?.scrollTop ?? 0,
    };
    ctx.document = doc;
    ctx.delta = delta;
    pdfDoc = doc;
    watchStorage(doc);
    totalPages = doc.numPages;
    linkService?.setDocument(doc);
    viewer.setDocument(doc);
    draftShape = null;
    resetThumbnails();
    try {
      await previous.loadingTask.destroy();
    } catch (e) {
      warn(`Failed to destroy old PDF document: ${String(e)}`);
    }
  }

  async function showVersion(next: PdfVersion) {
    const ctx = loaded;
    if (
      !ctx ||
      !viewer ||
      next === viewVersion ||
      switching ||
      pdfLoading ||
      layerLoadFailed
    )
      return;
    switching = true;
    cancelShapeEdit();
    draftShape = null;
    overlayPointers.clear();
    clearTimeout(autosaveTimer);
    clearTimeout(historyTimer);
    historyEpoch += 1;
    const before = viewVersion;
    try {
      if (next === "original") {
        if (!(await requestSave(ctx, true))) return;
        await historyQueue;
        sessionLayer = await capturePdfAnnotationLayer(
          openedFrom(ctx),
          ctx.document,
          ctx.shapes(),
        );
        if (historyDirty) {
          annotationHistory?.record(sessionLayer);
          historyDirty = false;
          syncHistoryButtons();
        }
        viewVersion = "original";
        clearAnnotationSelection();
        await reloadDocument(ctx, new Uint8Array());
      } else {
        viewVersion = "annotated";
        await reloadDocument(ctx, layerDelta(sessionLayer));
        sessionLayer = null;
        if (ctx.changes !== ctx.saved) markChanged();
      }
    } catch (failure) {
      viewVersion = before;
      error(`Failed to switch the PDF version: ${String(failure)}`);
      notice.error("Couldn't switch version", String(failure));
    } finally {
      switching = false;
    }
  }

  function exportName(version: PdfVersion) {
    const base = fileInfo.name.replace(/\.pdf$/i, "") || "Document";
    return version === "annotated" ? `${base} (annotated).pdf` : `${base}.pdf`;
  }

  async function annotatedBytes(
    ctx: LoadedPdf,
    shapesNow: PdfShape[],
  ): Promise<Uint8Array> {
    if (viewVersion === "annotated") {
      await commitAndLeaveTool();
      return exportAnnotatedPdfBytes(ctx.document, shapesNow);
    }
    let readFailure: unknown = null;
    const { task } = await openSource(
      ctx,
      layerDelta(sessionLayer),
      reason => (readFailure = reason),
    );
    let document: any;
    try {
      document = await task.promise;
    } catch (failure) {
      await task.destroy();
      throw readFailure ?? failure;
    }
    try {
      return await exportAnnotatedPdfBytes(document, shapesNow);
    } finally {
      await task.destroy();
    }
  }

  async function exportVersion(version: PdfVersion) {
    const ctx = loaded;
    if (exportResult.phase === "working") return;
    if (version === "annotated" && (!ctx || layerLoadFailed || !hasAnnotations))
      return;
    exportResult = { phase: "working", version };
    try {
      if (reloadGate) await reloadGate;
      let bytes: Uint8Array;
      if (version === "original") {
        bytes = ctx
          ? await originalCopy(ctx)
          : await readOriginalBytes(attachmentUrl(attachmentId!), pdfTarget);
      } else {
        await ensureVerified(ctx!);
        while (reloadGate) await reloadGate;
        if (viewVersion === "annotated") await requestSave(ctx!, true);
        bytes = await annotatedBytes(ctx!, ctx!.shapes());
      }
      const saved = await store.files.saveExport(bytes, exportName(version));
      if (loaded !== ctx) return;
      if (!saved) {
        exportResult = { phase: "idle" };
        return;
      }
      exportResult = {
        phase: "saved",
        version,
        message: saved.name
          ? `${saved.name} · ${formatBytes(saved.bytes)}`
          : formatBytes(saved.bytes),
      };
      if (!store.sealed)
        info(`Exported the ${version} PDF for memory ${memory.id}`);
    } catch (failure) {
      error(
        store.sealed
          ? "Protected PDF export failed"
          : `Failed to export the ${version} PDF for ${memory.id}: ${String(failure)}`,
      );
      if (loaded === ctx)
        exportResult = {
          phase: "failed",
          version,
          message: store.sealed
            ? (protectedCopyFailure(failure) ?? "The copy could not be saved")
            : String(failure),
        };
    }
  }

  function closeExport() {
    exportOpen = false;
    if (exportResult.phase !== "working") exportResult = { phase: "idle" };
  }

  // --- page thumbnails for the navigation sheet ---
  // Only thumbnails near the visible part of the sheet are rendered, one at a
  // time and nearest the current page first; at most THUMBS_KEPT stay.
  const THUMB_WIDTH = 180;
  const THUMBS_KEPT = 120;
  const visibleThumbs = new Set<number>();
  const failedThumbs = new Set<number>();
  const keptThumbs: number[] = [];
  let thumbEpoch = 0;
  let thumbRun: Promise<void> | null = null;
  let thumbWatcher: IntersectionObserver | null = null;
  let thumbRoot: HTMLElement | null = null;

  function resetThumbnails() {
    thumbEpoch += 1;
    thumbnails = {};
    keptThumbs.length = 0;
    failedThumbs.clear();
  }

  function scrollParent(node: HTMLElement): HTMLElement | null {
    for (let at = node.parentElement; at; at = at.parentElement)
      if (/(auto|scroll)/.test(getComputedStyle(at).overflowY)) return at;
    return null;
  }

  function watchThumbs(node: HTMLElement) {
    if (thumbWatcher && thumbRoot?.contains(node)) return thumbWatcher;
    const root = scrollParent(node);
    if (thumbWatcher && thumbRoot === root) return thumbWatcher;
    thumbWatcher?.disconnect();
    thumbRoot = root;
    thumbWatcher = new IntersectionObserver(
      entries => {
        for (const entry of entries) {
          const page = Number((entry.target as HTMLElement).dataset.thumbPage);
          if (entry.isIntersecting) visibleThumbs.add(page);
          else visibleThumbs.delete(page);
        }
        drainThumbnails();
      },
      { root, rootMargin: "400px 0px" },
    );
    return thumbWatcher;
  }

  function lazyThumb(node: HTMLElement, page: number) {
    node.dataset.thumbPage = String(page);
    if (typeof IntersectionObserver === "undefined") {
      visibleThumbs.add(page);
      queueMicrotask(drainThumbnails);
    } else watchThumbs(node).observe(node);
    return {
      update(next: number) {
        visibleThumbs.delete(page);
        page = next;
        node.dataset.thumbPage = String(next);
        thumbWatcher?.unobserve(node);
        thumbWatcher?.observe(node);
      },
      destroy() {
        visibleThumbs.delete(page);
        thumbWatcher?.unobserve(node);
      },
    };
  }

  function nextThumb(): number | null {
    let best: number | null = null;
    for (const page of visibleThumbs) {
      if (page in thumbnails || failedThumbs.has(page)) continue;
      if (
        best === null ||
        Math.abs(page - currentPage) < Math.abs(best - currentPage)
      )
        best = page;
    }
    return best;
  }

  function drainThumbnails() {
    if (thumbRun) return;
    thumbRun = renderVisibleThumbnails().finally(() => (thumbRun = null));
  }

  async function renderVisibleThumbnails() {
    for (let page = nextThumb(); page !== null; page = nextThumb()) {
      if (!pdfDoc || !pageNavOpen) return;
      await renderThumbnail(pdfDoc, page, thumbEpoch);
    }
  }

  function keepThumb(page: number, url: string) {
    thumbnails[page] = url;
    keptThumbs.push(page);
    for (let index = 0; keptThumbs.length > THUMBS_KEPT;) {
      const old = keptThumbs[index];
      if (old === undefined) break;
      if (visibleThumbs.has(old)) {
        index += 1;
        continue;
      }
      keptThumbs.splice(index, 1);
      delete thumbnails[old];
    }
  }

  async function renderThumbnail(doc: any, n: number, epoch: number) {
    const wipes = protectedWipeCount();
    try {
      const page = await doc.getPage(n);
      const base = page.getViewport({ scale: 1 });
      const viewport = page.getViewport({ scale: THUMB_WIDTH / base.width });
      const canvas = document.createElement("canvas");
      canvas.width = Math.ceil(viewport.width);
      canvas.height = Math.ceil(viewport.height);
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("No canvas context");
      await page.render({
        canvasContext: ctx,
        viewport,
        annotationMode: AnnotationMode.ENABLE,
      }).promise;
      const url = canvas.toDataURL("image/png");
      canvas.width = canvas.height = 0;
      if (
        viewer?.getPageView(n - 1)?.renderingState === RenderingStates.INITIAL
      )
        page.cleanup();
      if (
        epoch !== thumbEpoch ||
        doc !== pdfDoc ||
        protectedWipeCount() !== wipes
      )
        return;
      keepThumb(n, url);
    } catch (e) {
      failedThumbs.add(n);
      warn(`Failed to render thumbnail for page ${n}: ${String(e)}`);
    }
  }

  const currentThumbShown = $derived(filteredPages.includes(currentPage));

  function keepCurrentInView(node: HTMLElement) {
    $effect(() => {
      void currentPage;
      if (!currentThumbShown) return;
      node
        .querySelector<HTMLElement>(".thumb-active")
        ?.scrollIntoView({ block: "nearest" });
    });
  }

  function jumpFromSheet(n: number) {
    goToPage(n);
    pageNavOpen = false;
  }

  $effect(() => {
    if (pageNavOpen && pdfDoc && totalPages > 0) untrack(drainThumbnails);
  });

  onMount(() => () => {
    thumbWatcher?.disconnect();
    thumbWatcher = null;
  });

  onMount(() => {
    destroyed = false;
    void loadPdfStyles().then(pushStoredStyleToArmedTool);
    return () => {
      clearTimeout(autosaveTimer);
      clearTimeout(savedTimer);
      clearTimeout(historyTimer);
      enqueueLifecycle(destroyViewer);
    };
  });

  $effect(() => {
    if (!viewerContainer) return;
    const container = viewerContainer;
    function watchEditing(event: Event) {
      if (!editorOpen(loaded)) return;
      if (activeTool === "pen") {
        if (event.type !== "pointerup" || !strokeEnding(container)) return;
        openStrokes += 1;
        undoneStrokes = 0;
      }
      markChanged();
    }
    // pdf.js commits the drawing in its blur handler and focuses the new editor, so the focusout after it has no relatedTarget.
    function watchDrawingEnd(event: FocusEvent) {
      const layer = event.target as Element;
      const next = event.relatedTarget as Node | null;
      if (
        layer.matches?.(".annotationEditorLayer") &&
        next &&
        !layer.contains(next)
      )
        closeStrokes();
    }
    const events = ["input", "keyup", "pointerup"];
    for (const type of events)
      container.addEventListener(type, watchEditing, true);
    container.addEventListener("blur", watchDrawingEnd, true);
    return () => {
      for (const type of events)
        container.removeEventListener(type, watchEditing, true);
      container.removeEventListener("blur", watchDrawingEnd, true);
    };
  });

  $effect(() => {
    if (!viewerContainer) return;
    const container = viewerContainer;
    let frame = 0;
    function remember() {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(rememberReadingAnchor);
    }
    container.addEventListener("scroll", remember, { passive: true });
    const content = new ResizeObserver(() => pinToEnd());
    if (viewerElement) content.observe(viewerElement);
    return () => {
      container.removeEventListener("scroll", remember);
      content.disconnect();
      cancelAnimationFrame(frame);
    };
  });

  $effect(() => {
    if (!viewerContainer) return;
    let frame = 0;
    function refit() {
      if (!viewer) return;
      if (viewer.currentScaleValue === "page-width") fitToWidth(true);
      else holdReadingPoint();
      bumpLayout();
    }
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(refit);
    });
    observer.observe(viewerContainer);
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
    };
  });

  $effect(() => {
    if (!isPdf || !attachmentId || !viewerContainer || !viewerElement) {
      if (!isPdf || !attachmentId) enqueueLifecycle(destroyViewer);
      return;
    }
    const _id = attachmentId;
    void _id;
    restartViewer();
  });

  $effect(() => {
    if (!isPdf) return;
    return registerCloseGuard(
      createPdfCloseGuard<LoadedPdf>({
        context: () => loaded,
        showingOriginal: () => viewVersion === "original",
        editorOpen,
        save: ctx => requestSave(ctx, true),
      }),
    );
  });

  beforeNavigate(navigation => {
    const ctx = loaded;
    if (
      !ctx ||
      leavingAfterSave ||
      navigation.willUnload ||
      ctx.readOnly ||
      ctx.target.spaceId ||
      viewVersion === "original"
    )
      return;
    if (ctx.leaveOnNext) {
      ctx.leaveOnNext = false;
      return;
    }
    if (ctx.changes === ctx.saved && !editorOpen(ctx) && !ctx.running) return;
    navigation.cancel();
    const destination = navigation.to?.url;
    const delta = navigation.type === "popstate" ? navigation.delta : 0;
    ctx.holding = true;
    void requestSave(ctx, true).then(saved => {
      ctx.holding = false;
      if (loaded !== ctx || !destination) return;
      if (!saved && !isTerminalPdfSaveFailure(ctx.failure ?? "")) {
        ctx.leaveOnNext = true;
        return;
      }
      leavingAfterSave = true;
      if (delta) history.go(delta);
      else void goto(destination).finally(() => (leavingAfterSave = false));
    });
  });

  function reopenStale() {
    if (loaded) loaded.readOnly = true;
    restartViewer();
  }

  // --- reading chrome: the dock on the phone, one row on the desktop ---
  const layers = createChromeLayers();
  const compact = $derived(formFactor.compact);
  const chromeUnavailable = $derived(readOnly || pdfLoading);

  $effect(() => {
    if (activeTool !== "none") {
      layers.enter();
      if (activeTool === "shape" || isEditorTool(activeTool))
        pdfChromePrefs.setLastTool(activeTool);
    }
  });

  $effect(() => {
    if (readOnly) layers.leave();
  });

  $effect(() => {
    if (activeTool === "none") layers.clearOptions();
  });

  $effect(() => {
    void loadPdfChromePrefs();
  });

  function armTool(tool: ChromeTool) {
    if (readOnly || switching) return;
    if (tool === "none") {
      leaveToolUntil = performance.now() + LEAVE_TOOL_GUARD_MS;
      if (activeTool !== "none") selectTool(activeTool);
      return;
    }
    if (activeTool !== tool) selectTool(tool);
  }

  function setShapeType(type: ChromeShapeType) {
    shapeType = type;
    selectShape(null);
  }

  const api: PdfChromeApi = {
    get title() {
      return memoryDisplayTitle(memory);
    },
    get backHref() {
      return reader?.backHref ?? "/";
    },
    get hasBack() {
      return !!reader;
    },
    onBack: event => reader?.onBack(event),
    get hasPin() {
      return !!reader;
    },
    get pinned() {
      return reader?.isPinned ?? false;
    },
    get pinning() {
      return reader?.isPinning ?? false;
    },
    onPin: () => reader?.onTogglePin(),
    get hasInfo() {
      return !!reader;
    },
    get infoOpen() {
      return reader?.infoOpen ?? false;
    },
    onInfo: () => reader?.onInfo(),

    get page() {
      return currentPage;
    },
    get pages() {
      return totalPages;
    },
    openPages: () => (pageNavOpen = !pageNavOpen),
    get pagesOpen() {
      return pageNavOpen;
    },
    goToPage,

    get zoomPercent() {
      return relativeZoomPercent;
    },
    get zoomed() {
      return !atFit;
    },
    zoomIn,
    zoomOut,
    zoomFit: fitToWidth,

    get loading() {
      return pdfLoading;
    },
    get readOnly() {
      return readOnly;
    },
    get busy() {
      return switching;
    },

    get tool() {
      return activeTool;
    },
    arm: armTool,
    get shapeType() {
      return shapeType;
    },
    setShapeType,

    get canUndo() {
      return undoReady;
    },
    get canRedo() {
      return redoReady;
    },
    step: direction => void stepHistory(direction),

    get styleKind() {
      return styleKind;
    },
    get shownStyle() {
      return shownStyle;
    },
    get arrowStyle() {
      return (
        styleKind === "stroke" && (pickedShape?.type ?? shapeType) === "arrow"
      );
    },
    applyStyle,
    commitStyle,
    styleOf: tool => pdfStyle.get(tool),

    selection: {
      get kind() {
        if (readOnly || !annotationSelection) return null;
        return annotationSelection.kind === "ink"
          ? "pen"
          : annotationSelection.kind;
      },
      delete: deleteSelected,
      deselect: () => selectAnnotation(null),
    },

    get version() {
      return viewVersion;
    },
    get hasAnnotations() {
      return hasAnnotations && !layerLoadFailed;
    },
    get versionLocked() {
      return pdfLoading || switching;
    },
    showVersion: next => void showVersion(next),
    openExport: () => (exportOpen = true),
    get exportDisabled() {
      return pdfLoading || stillRestoring(attachmentId);
    },
    get exportLabel() {
      return stillRestoring(attachmentId)
        ? `Export PDF. ${STILL_RESTORING}`
        : "Export PDF";
    },

    get status() {
      return statusKind;
    },
    retry: retrySave,
    reopen: reopenStale,
  };

  let infoMarks = $state<{ count: number; pages: number }>();
  const infoOptions = [
    { id: "annotated", label: "Annotated" },
    { id: "original", label: "Original" },
  ];

  $effect(() => {
    if (!viewerLive || !reader) return;
    return claimReaderInfo(
      Symbol("pdf info"),
      infoSection,
      memory.id,
      () => totalPages,
    );
  });

  $effect(() => {
    const ctx = loaded;
    const annotated = viewVersion === "annotated";
    const hasMarks = hasAnnotations;
    if (!reader?.infoOpen || !ctx || switching || layerLoadFailed) return;
    if (!hasMarks) {
      infoMarks = { count: 0, pages: 0 };
      return;
    }
    let current = true;
    const read = async () => {
      const layer = annotated
        ? await capturePdfAnnotationLayer(
            openedFrom(ctx),
            ctx.document,
            ctx.shapes(),
          )
        : sessionLayer;
      const marks = await countPdfMarks(layer, ref =>
        ctx.document.getPageIndex(ref),
      );
      if (current) infoMarks = marks;
    };
    void read().catch(() => {
      if (current) infoMarks = undefined;
    });
    return () => {
      current = false;
    };
  });
</script>

{#snippet handleDot(handle: Point, index: number)}
  <circle
    class="selection-handle"
    data-handle={index}
    cx={handle.x}
    cy={handle.y}
    r="6"
    fill="#fff"
    stroke="rgba(16, 16, 20, 0.85)"
    stroke-width="2"
  />
{/snippet}

{#snippet infoSection()}
  <section class="detail-section" aria-label="About this PDF">
    <h2>About this PDF</h2>
    <dl>
      <FactRow label="Pages" value={totalPages || "—"} />
      <FactRow
        label="Your marks"
        value={infoMarks
          ? infoMarks.count
            ? `${infoMarks.count} on ${infoMarks.pages} ${infoMarks.pages === 1 ? "page" : "pages"}`
            : "0"
          : "—"}
      />
      <FactRow label="File" value={fileFacts(memory.attachments?.[0], "PDF")} />
      <FactRow
        label="Name"
        value={memory.attachments?.[0]?.original_name || fileInfo.name}
      />
      <FactRow label="Added" value={detailDate(memory.created_at)} />
    </dl>
  </section>
  <section class="detail-section" aria-label="Showing">
    <h2>Showing</h2>
    <SegmentedControl
      label="PDF version"
      options={infoOptions}
      value={viewVersion}
      disabled={pdfLoading || switching || layerLoadFailed}
      onchange={value =>
        showVersion(value === "original" ? "original" : "annotated")}
    />
    <p class="detail-note pt-1.5">
      The imported file is never changed. Your marks live in their own layer.
    </p>
    <div class="detail-actions">
      <button
        type="button"
        class="detail-ghost"
        disabled={pdfLoading}
        onclick={() => (exportOpen = true)}
      >
        <Icon icon={download} class="size-4" />Export PDF
      </button>
    </div>
  </section>
{/snippet}

<svelte:window
  onkeydowncapture={event => {
    handleShapeKeys(event);
    handleHistoryKeys(event);
    handleZoomKeys(event);
  }}
  onpagehide={flushNow}
/>
<svelte:document onvisibilitychange={handleVisibility} />

<div
  style="view-transition-name: memory-{memory.id};"
  class="flex h-full w-full flex-col overflow-hidden"
>
  {#if isPdf && attachmentId}
    {#if compact}
      <PdfDock {api} {layers} />
    {:else}
      <PdfRow {api} />
    {/if}

    <div
      bind:this={zoomSurface}
      role="application"
      inert={switching}
      data-pans-when-zoomed={activeTool === "none" ? "" : undefined}
      class="pdf-viewer-wrapper relative flex-1"
      class:with-dock={compact}
      class:cursor-grab={isZoomed && activeTool === "none"}
      class:highlighting={activeTool === "highlight"}
      class:pdf-selecting={!!pdfSelection}
      data-edit-gesture={editGesture || undefined}
      data-selection={annotationSelection
        ? `${annotationSelection.kind}:${annotationSelection.id}`
        : undefined}
    >
      <div
        bind:this={viewerContainer}
        class="pdf-viewer-container absolute inset-0 overflow-x-auto overflow-y-scroll"
        data-first-page-rendered={hasRenderedPage || undefined}
        style:--editorInk-editing-cursor={PENCIL_CURSOR}
        style:--draw-cursor={PENCIL_CURSOR}
      >
        <div bind:this={viewerElement} class="pdfViewer"></div>
        {#if firstPageThumbnail && !hasRenderedPage}
          <canvas
            class="pdf-first-page"
            aria-hidden="true"
            {@attach paintThumbnail(
              firstPageThumbnail,
              () => (firstPagePainted = firstPageThumbnail),
              () => (firstPageDoneFor = attachmentId),
            )}
            class:invisible={firstPagePainted !== firstPageThumbnail}
          ></canvas>
        {/if}

        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <svg
          bind:this={overlayElement}
          class="shape-overlay"
          class:shape-active={activeTool === "shape"}
          role="application"
          aria-label="Shape annotation layer"
          onpointerdown={overlayPointerDown}
          onpointermove={overlayPointerMove}
          onpointerup={overlayPointerUp}
          onpointercancel={overlayPointerCancel}
        >
          <g id={shapeLayerId}>
            {#each renderedShapes as s (s.id)}
              {#if s.type === "rect"}
                <rect
                  data-shape-id={s.id}
                  x={s.left}
                  y={s.top}
                  width={s.w}
                  height={s.h}
                  fill={s.look.fill ?? "none"}
                  fill-opacity={s.look.fillOpacity}
                  stroke={s.look.stroke}
                  stroke-opacity={s.look.strokeOpacity}
                  stroke-width={s.stroke}
                />
              {:else if s.type === "ellipse"}
                <ellipse
                  data-shape-id={s.id}
                  cx={s.left + s.w / 2}
                  cy={s.top + s.h / 2}
                  rx={s.w / 2}
                  ry={s.h / 2}
                  fill={s.look.fill ?? "none"}
                  fill-opacity={s.look.fillOpacity}
                  stroke={s.look.stroke}
                  stroke-opacity={s.look.strokeOpacity}
                  stroke-width={s.stroke}
                />
              {:else if s.outline}
                <polygon
                  data-shape-id={s.id}
                  data-arrowhead
                  points={s.outline
                    .map(point => `${point.x},${point.y}`)
                    .join(" ")}
                  fill={s.look.stroke}
                  fill-opacity={s.look.strokeOpacity}
                />
              {:else}
                <line
                  data-shape-id={s.id}
                  x1={s.ax}
                  y1={s.ay}
                  x2={s.bx}
                  y2={s.by}
                  stroke={s.look.stroke}
                  stroke-opacity={s.look.strokeOpacity}
                  stroke-width={s.stroke}
                />
                {#if s.head}
                  <polygon
                    data-arrowhead
                    points={s.head
                      .map(point => `${point.x},${point.y}`)
                      .join(" ")}
                    fill={s.look.stroke}
                  />
                {/if}
              {/if}
            {/each}
          </g>
          {#if selectedShape && grip}
            <g class="shape-grip" data-shape-edit>
              {#if isStroke(selectedShape.type)}
                <line
                  class="selection-under"
                  x1={selectedShape.ax}
                  y1={selectedShape.ay}
                  x2={selectedShape.bx}
                  y2={selectedShape.by}
                  {...RING_UNDER}
                />
                <line
                  class="selection-ring"
                  x1={selectedShape.ax}
                  y1={selectedShape.ay}
                  x2={selectedShape.bx}
                  y2={selectedShape.by}
                  {...RING}
                />
                <line
                  class="grip-body"
                  x1={selectedShape.ax}
                  y1={selectedShape.ay}
                  x2={selectedShape.bx}
                  y2={selectedShape.by}
                  stroke="transparent"
                  stroke-width={Math.max(
                    gripReach * 2,
                    selectedShape.stroke + gripReach,
                  )}
                  onpointerdown={event => gripPointerDown(event, "move")}
                />
                {#if selectedShape.head}
                  <polygon
                    class="grip-body"
                    points={selectedShape.head
                      .map(point => `${point.x},${point.y}`)
                      .join(" ")}
                    fill="transparent"
                    stroke="transparent"
                    stroke-width={gripReach}
                    onpointerdown={event => gripPointerDown(event, "move")}
                  />
                {/if}
              {:else}
                <rect
                  class="selection-under"
                  x={selectedShape.left - 5}
                  y={selectedShape.top - 5}
                  width={selectedShape.w + 10}
                  height={selectedShape.h + 10}
                  rx="6"
                  {...RING_UNDER}
                />
                <rect
                  class="selection-ring"
                  x={selectedShape.left - 5}
                  y={selectedShape.top - 5}
                  width={selectedShape.w + 10}
                  height={selectedShape.h + 10}
                  rx="6"
                  {...RING}
                />
                {#if selectedShape.type === "ellipse"}
                  <ellipse
                    class="grip-body"
                    cx={selectedShape.left + selectedShape.w / 2}
                    cy={selectedShape.top + selectedShape.h / 2}
                    rx={selectedShape.w / 2}
                    ry={selectedShape.h / 2}
                    fill="transparent"
                    stroke="transparent"
                    stroke-width={Math.max(
                      gripReach * 2,
                      selectedShape.stroke + gripReach,
                    )}
                    onpointerdown={event => gripPointerDown(event, "move")}
                  />
                {:else}
                  <rect
                    class="grip-body"
                    x={selectedShape.left}
                    y={selectedShape.top}
                    width={selectedShape.w}
                    height={selectedShape.h}
                    fill="transparent"
                    stroke="transparent"
                    stroke-width={Math.max(
                      gripReach * 2,
                      selectedShape.stroke + gripReach,
                    )}
                    onpointerdown={event => gripPointerDown(event, "move")}
                  />
                {/if}
              {/if}
              {#each grip as handle, i (i)}
                <rect
                  class="grip-handle"
                  data-shape-handle
                  x={handle.area.left}
                  y={handle.area.top}
                  width={handle.area.width}
                  height={handle.area.height}
                  fill="transparent"
                  style="cursor: {handle.cursor}"
                  onpointerdown={event => gripPointerDown(event, handle.part)}
                />
                {@render handleDot(handle, i)}
              {/each}
            </g>
          {/if}
        </svg>
      </div>

      <PdfLoupe
        bind:this={loupe}
        viewer={viewerElement}
        bounds={viewerContainer}
        layers={[shapeLayerId]}
      />

      {#if pdfLoading && !firstPageThumbnail}
        <div
          class="pointer-events-none absolute inset-0 z-10 flex items-center justify-center bg-zinc-950/80 p-8 text-white/50 backdrop-blur-[1px]"
        >
          <div class="flex flex-col items-center gap-3">
            <div
              class="h-8 w-8 animate-spin rounded-full border-2 border-white/10 border-t-white/40"
            ></div>
            <span class="text-sm">Loading PDF…</span>
          </div>
        </div>
      {/if}

      {#if pdfError}
        <div
          class="absolute inset-0 z-20 flex flex-col items-center justify-center gap-4 bg-zinc-950/90 p-8 text-red-400"
        >
          <span class="text-sm">{pdfError}</span>
          <button type="button" class="chip" onclick={restartViewer}>
            Try again
          </button>
        </div>
      {/if}
    </div>
  {:else}
    <div class="m-auto flex flex-col items-center p-8 text-center">
      {#if sealed}
        <SealedMedia ratio="4 / 3" class="mb-6 max-w-sm" />
      {/if}
      <div
        class="mb-6 flex h-24 w-24 items-center justify-center rounded-2xl bg-(--nk-surface-raised)"
        class:hidden={sealed}
      >
        {#if fileInfo.mimeType?.includes("spreadsheetml") || fileInfo.mimeType?.includes("ms-excel")}
          <Icon icon={fileDocument} class="size-12 text-green-400" />
        {:else if fileInfo.mimeType?.includes("presentationml") || fileInfo.mimeType?.includes("ms-powerpoint")}
          <Icon icon={fileDocument} class="size-12 text-orange-400" />
        {:else}
          <Icon icon={fileDocument} class="size-12 text-blue-400" />
        {/if}
      </div>
      <h2 class="mb-3 text-lg font-semibold text-white">{fileInfo.name}</h2>
      <div class="flex items-center gap-3 text-sm text-white/50">
        {#if fileInfo.size}<span>{formatBytes(fileInfo.size)}</span>{/if}
        {#if fileInfo.size && fileInfo.mimeType}<span
            class="h-1 w-1 rounded-full bg-white/45"
          ></span>{/if}
        {#if fileInfo.mimeType}<span>{fileInfo.mimeType}</span>{/if}
      </div>
      <div
        class="mt-8 w-full rounded-2xl border border-white/5 bg-black/10 p-6 text-center"
      >
        <p class="text-sm font-medium text-white/50">
          {sealed ? "File needs repair" : "No preview for this file yet"}
        </p>
        <p class="mt-1 text-xs text-white/50">
          {sealed
            ? "Unlock the space containing its protected copy once to restore this plain file."
            : "Open it in its own app to see what's inside."}
        </p>
      </div>
    </div>
  {/if}
</div>

<!-- Page navigation bottom sheet -->
<div use:portal class="contents" data-pdf-pages>
  <BottomSheet
    title="Pages"
    open={pageNavOpen}
    variant="archive"
    opaque
    floatingPanelTopInset="var(--pdf-floating-panel-top-inset)"
    onClose={() => (pageNavOpen = false)}
  >
    <div
      class="flex items-center justify-between px-5 pt-1 pb-3 min-[900px]:justify-end"
    >
      <h3 class="text-base font-semibold text-white min-[900px]:hidden">
        Pages
      </h3>
      <span class="text-sm text-white/62">{currentPage} of {totalPages}</span>
    </div>
    <div class="px-5 pb-3">
      <div
        class="flex items-center gap-2 rounded-xl border border-white/8 bg-white/5 px-3 py-2"
      >
        <Icon icon={searchIcon} class="size-4 text-white/62" />
        <input
          type="number"
          min="1"
          max={totalPages}
          placeholder="Go to page…"
          bind:value={pageQuery}
          onkeydown={e => {
            if (e.key === "Enter") {
              const n = parseInt(pageQuery, 10);
              if (!isNaN(n)) jumpFromSheet(n);
            }
          }}
          class="w-full [appearance:textfield] bg-transparent text-sm text-white outline-none placeholder:text-white/50 [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
        />
      </div>
    </div>
    <div class="grid grid-cols-3 gap-3 px-5 pb-8" use:keepCurrentInView>
      {#each filteredPages as page (page)}
        <button
          type="button"
          class="thumb {page === currentPage ? 'thumb-active' : ''}"
          onclick={() => jumpFromSheet(page)}
          use:lazyThumb={page}
        >
          {#if thumbnails[page]}
            <img
              src={thumbnails[page]}
              alt="Page {page}"
              class="w-full rounded-md"
            />
          {:else}
            <div
              class="w-full rounded-md bg-white/6"
              style:aspect-ratio={thumbAspect}
              role="img"
              aria-label="Page {page}"
            ></div>
          {/if}
          <span class="thumb-label">{page}</span>
        </button>
      {/each}
      {#if filteredPages.length === 0}
        <p class="col-span-3 py-6 text-center text-sm text-white/62">
          {totalPages ? "No matching pages" : "Rendering pages…"}
        </p>
      {/if}
    </div>
  </BottomSheet>
</div>

<div use:portal class="contents">
  <BottomSheet
    title="Export PDF"
    open={exportOpen}
    variant="archive"
    opaque
    onClose={closeExport}
  >
    <div class="px-5 pt-1 pb-3">
      <h3 class="text-base font-semibold text-white min-[900px]:hidden">
        Export PDF
      </h3>
      <p class="mt-1 text-sm text-white/62">
        Saves a copy. Your library stays as it is.
      </p>
    </div>
    <div class="flex flex-col gap-2 px-5 pb-6">
      {#each [{ id: "annotated", title: "With annotations", detail: layerLoadFailed ? "Annotations couldn't be opened" : !hasAnnotations ? "No annotations yet" : isDirty ? "Includes changes still being saved" : "Your text, drawings, highlights and shapes" }, { id: "original", title: "Original", detail: "The PDF exactly as you added it" }] as choice (choice.id)}
        <button
          type="button"
          class="export-row"
          disabled={exportResult.phase === "working" ||
            (choice.id === "annotated" && (layerLoadFailed || !hasAnnotations))}
          onclick={() => exportVersion(choice.id as PdfVersion)}
        >
          <span class="flex min-w-0 flex-1 flex-col text-left">
            <span class="text-sm font-medium text-white">{choice.title}</span>
            <span class="text-xs text-white/62">{choice.detail}</span>
          </span>
          {#if exportResult.phase === "working" && exportResult.version === choice.id}
            <span
              class="h-4 w-4 animate-spin rounded-full border-2 border-white/15 border-t-white/60"
            ></span>
          {:else}
            <Icon icon={download} class="size-4 text-white/62" />
          {/if}
        </button>
      {/each}
      <div class="export-result" role="status" aria-live="polite">
        {#if exportResult.phase === "working"}
          <span class="text-white/62">Preparing the file…</span>
        {:else if exportResult.phase === "saved"}
          <span class="text-white/85">Saved {exportResult.message}</span>
        {:else if exportResult.phase === "failed"}
          <span class="text-red-300">
            Couldn't export the PDF. {exportResult.message} Choose a version to try
            again.
          </span>
        {/if}
      </div>
    </div>
  </BottomSheet>
</div>

<style>
  .with-dock :global(.pdfViewer) {
    padding-bottom: calc(var(--app-safe-area-bottom, 0px) + 84px);
  }

  .export-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-height: 3.5rem;
    padding: 0.5rem 1rem;
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 0.75rem;
    background: rgba(255, 255, 255, 0.05);
    transition: background 140ms;
  }
  .export-row:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.09);
  }
  .export-row:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .export-result {
    min-height: 2.5rem;
    padding-top: 0.5rem;
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
  }

  .chip {
    min-height: 2.75rem;
    padding: 0 0.85rem;
    border-radius: 999px;
    font-size: 0.8125rem;
    color: rgba(255, 255, 255, 0.6);
    border: 1px solid rgba(255, 255, 255, 0.1);
  }

  .shape-overlay {
    position: absolute;
    left: 0;
    top: 0;
    width: 0;
    height: 0;
    overflow: visible;
    z-index: 10;
    pointer-events: none;
    touch-action: none;
  }
  .shape-overlay.shape-active {
    pointer-events: auto;
  }
  .shape-overlay :global(.shape-grip) {
    pointer-events: none;
  }
  .shape-overlay :global(:is(.grip-body, .grip-handle)) {
    pointer-events: all;
  }
  .shape-overlay :global(.grip-body) {
    cursor: move;
  }

  .highlighting :global(.pdfViewer .page) {
    touch-action: none;
  }
  .pdf-viewer-container
    :global(
      .annotationEditorLayer.inkEditing > :not(.inkEditor.selectedEditor)
    ),
  .pdf-viewer-container
    :global(
      .annotationEditorLayer.highlightEditing
        > :not(.highlightEditor.selectedEditor)
    ),
  .pdf-viewer-container
    :global(
      .annotationEditorLayer.freetextEditing
        > :not(.freeTextEditor.selectedEditor)
    ),
  .pdf-viewer-container
    :global(
      .annotationEditorLayer:is(
          .inkEditing,
          .highlightEditing,
          .freetextEditing
        )
        > :not(.selectedEditor)
        *
    ) {
    pointer-events: none;
  }
  .pdf-selecting :global(:is(.annotationEditorLayer, .textLayer.highlighting)) {
    touch-action: pan-x pan-y;
  }
  .pdf-selecting :global(.annotationEditorLayer > .selectedEditor) {
    touch-action: none;
  }
  .pdf-viewer-container
    :global(.annotationEditorLayer .inkEditor > .resizers > .resizer) {
    width: 44px;
    height: 44px;
    border: 0;
    border-radius: 0;
    background: none;
    touch-action: none;
  }
  .pdf-viewer-container
    :global(.annotationEditorLayer .inkEditor > .resizers > .resizer::after) {
    content: "";
    position: absolute;
    width: 12px;
    height: 12px;
    margin: -6px 0 0 -6px;
    border-radius: 50%;
    border: 2px solid rgba(16, 16, 20, 0.85);
    background: #fff;
    box-sizing: border-box;
  }
  .pdf-viewer-container
    :global(
      .annotationEditorLayer
        .inkEditor
        > .resizers
        > :is(.topMiddle, .middleRight, .bottomMiddle, .middleLeft)
    ) {
    display: none;
  }
  .pdf-viewer-container
    :global(.annotationEditorLayer .inkEditor > .resizers > .resizer.topLeft) {
    top: -38px;
    left: -38px;
  }
  .pdf-viewer-container
    :global(.annotationEditorLayer .inkEditor > .resizers > .resizer.topRight) {
    top: -38px;
    right: -38px;
  }
  .pdf-viewer-container
    :global(
      .annotationEditorLayer .inkEditor > .resizers > .resizer.bottomRight
    ) {
    bottom: -38px;
    right: -38px;
  }
  .pdf-viewer-container
    :global(
      .annotationEditorLayer .inkEditor > .resizers > .resizer.bottomLeft
    ) {
    bottom: -38px;
    left: -38px;
  }
  .pdf-viewer-container
    :global(
      .annotationEditorLayer
        .inkEditor
        > .resizers
        > :is(.topLeft, .bottomLeft)::after
    ) {
    left: 36px;
  }
  .pdf-viewer-container
    :global(
      .annotationEditorLayer
        .inkEditor
        > .resizers
        > :is(.topRight, .bottomRight)::after
    ) {
    left: 8px;
  }
  .pdf-viewer-container
    :global(
      .annotationEditorLayer
        .inkEditor
        > .resizers
        > :is(.topLeft, .topRight)::after
    ) {
    top: 36px;
  }
  .pdf-viewer-container
    :global(
      .annotationEditorLayer
        .inkEditor
        > .resizers
        > :is(.bottomLeft, .bottomRight)::after
    ) {
    top: 8px;
  }
  .pdf-viewer-container :global(.pdfViewer .page) {
    background: rgba(255, 255, 255, 0.02);
    border: none;
    border-radius: 14px;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.3);
    margin: 16px auto;
    overflow: hidden;
  }
  .pdf-viewer-container :global(.pdfViewer .page .loadingIcon),
  .pdf-viewer-container :global(.pdfViewer .page .loadingIcon::after) {
    display: none !important;
  }
  .pdf-viewer-container :global(.textLayer ::selection) {
    background: rgba(240, 166, 78, 0.3);
  }
  .pdf-viewer-container :global(.textLayer span) {
    color: transparent;
  }
  .pdf-viewer-container :global(.canvasWrapper) {
    border-radius: 14px;
  }
  .pdf-viewer-container :global(.pdfViewer) {
    padding: 8px 0;
  }

  .pdf-viewer-container :global(.pdfViewer) {
    padding-top: calc(8px + var(--pdf-top-inset, 0px));
  }

  .pdf-first-page {
    position: absolute;
    top: calc(24px + var(--pdf-top-inset, 0px));
    left: 0;
    width: 100%;
    height: auto;
    max-width: none;
    border-radius: 14px;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.3);
    pointer-events: none;
  }

  .pdf-viewer-container :global(:is(.popupAnnotation, .annotationLayer .popup)),
  .pdf-viewer-container :global(.annotationEditorLayer .editToolbar) {
    display: none !important;
  }

  .pdf-viewer-container :global(.annotationEditorLayer .selectedEditor) {
    border-color: transparent !important;
    outline: 1.5px dashed #fff !important;
    outline-offset: 3px;
    box-shadow: 0 0 0 5px rgba(16, 16, 20, 0.72);
  }

  .pdf-viewer-container
    :global(.annotationEditorLayer .selectedEditor::before) {
    display: none !important;
  }

  .thumb {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.4rem;
    padding: 0.35rem;
    border-radius: 0.6rem;
    border: 2px solid transparent;
    transition: border-color 140ms;
  }
  .thumb img {
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.4);
  }
  .thumb-active {
    border-color: var(--nk-cyan);
    background: rgb(127 208 240 / 0.1);
  }
  .thumb-active .thumb-label {
    color: var(--nk-cyan-soft);
  }
  .thumb-label {
    font-size: 0.7rem;
    color: rgba(255, 255, 255, 0.5);
  }
</style>
