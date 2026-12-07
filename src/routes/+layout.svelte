<script lang="ts">
  import { refreshMemoryRow } from "$lib/utils/memoryRows.svelte";
  import { refreshListSoon } from "$lib/library/refreshListSoon";
  import { library } from "$lib/library/library.svelte";
  import { linkChanged, linksReceived } from "$lib/links/changes.svelte";
  import { mount, onMount, unmount } from "svelte";
  import { installReminderNavigation } from "$lib/utils/reminderNavigation";
  import { installCloudVideoFrames } from "$lib/cloud/videoFrames";
  import { setLinkCaptureContext } from "$lib/commands/links";
  import ProtectedFileResume from "$lib/components/Protected/ProtectedFileResume.svelte";
  import PendingRemoval from "$lib/components/Protected/PendingRemoval.svelte";
  import DeletedRecovery from "$lib/components/Protected/DeletedRecovery.svelte";
  import { protectedFilePick } from "$lib/runes/protectedFilePick.svelte";
  import {
    androidPickerActive,
    installDocumentPicker,
  } from "$lib/utils/androidDocuments";
  import { invoke } from "@tauri-apps/api/core";
  import {
    afterNavigate,
    goto,
    beforeNavigate,
    onNavigate,
    invalidate,
  } from "$app/navigation";
  import DiagnosticsStatus from "$lib/diagnostics/DiagnosticsStatus.svelte";
  import { createNavigationTimings } from "$lib/diagnostics/navigationTimings";
  import { recordFrontendTiming } from "$lib/commands/tracing";

  const navigationTimings = createNavigationTimings(
    recordFrontendTiming,
    () => performance.now(),
    complete => requestAnimationFrame(() => requestAnimationFrame(complete)),
  );
  beforeNavigate(navigationTimings.before);
  afterNavigate(navigationTimings.after);
  import { attachConsole, error as logError } from "@tauri-apps/plugin-log";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import { onBackButtonPress } from "@tauri-apps/api/app";
  import { navigating, page } from "$app/state";
  import { semanticSearch } from "$lib/runes/semanticSearch.svelte";
  import { uiPreferences } from "$lib/runes/uiPreferences.svelte";
  import { detailPanels } from "$lib/runes/detailPanels.svelte";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
  import { afterFocusChange } from "$lib/utils/focusEvents";
  import { flushProtectedEdits } from "$lib/utils/protectedFlush";
  import { measureKeyboard, parseNativeInsets } from "$lib/utils/keyboardInset";
  import { createEdgeSwipe } from "$lib/utils/edgeSwipe";
  import { createPagerSwipe } from "$lib/utils/pagerSwipe";
  import { pagerRegistry } from "$lib/runes/memoryPaging.svelte";
  import MemoryPeek from "$lib/components/MemoryDetail/MemoryPeek.svelte";
  import type {
    default as MemoryPagePreview,
    PagePreviewData,
  } from "$lib/components/MemoryDetail/MemoryPagePreview.svelte";
  import SceneHost from "$lib/components/MemoryDetail/backgrounds/SceneHost.svelte";
  import { warmGardenMarksFor } from "$lib/scene/warmStill";
  import { goBack } from "$lib/utils/navigationHistory";
  import { focusedTextEntry } from "$lib/utils/focus";
  import { createEscapeKeyHandler, layerStack } from "$lib/utils/layerStack";
  import { listUrlFor } from "$lib/utils/memoryListContext";
  import { parentRoute } from "$lib/utils/parentRoute";
  import { layers } from "$lib/runes/layers.svelte";
  import { lift } from "$lib/components/Field/lift.svelte";
  import { focusedField } from "$lib/runes/focusedField.svelte";
  import { installExternalLinks } from "$lib/utils/externalLinks";
  import { refusePendingFileDrop } from "$lib/utils/fileDrop";
  import {
    createBackOrder,
    editableHoldingKeyboard,
  } from "$lib/utils/backOrder";
  import Opening from "$lib/components/Opening/Opening.svelte";
  import PaletteHost from "$lib/components/Palette/PaletteHost.svelte";
  import ContextMenuHost from "$lib/contextMenu/ContextMenuHost.svelte";
  import SpaceNotice from "$lib/components/Spaces/SpaceNotice.svelte";
  import CaptureHost from "$lib/components/Shell/CaptureHost.svelte";
  import LocationPromptHost from "$lib/components/Privacy/LocationPromptHost.svelte";
  import { captureHost } from "$lib/components/Shell/captureState.svelte";
  import { shellUi } from "$lib/components/Shell/panelState.svelte";

  import {
    createChannel,
    Importance,
    isPermissionGranted,
    requestPermission,
    Visibility,
  } from "@tauri-apps/plugin-notification";
  import { sessionRelockSpace } from "$lib/commands";
  import { applyUnlockedPrivacy } from "$lib/utils/unlockedPrivacy";
  import { createBlurRelock } from "$lib/utils/blurRelock";
  import {
    forgetRetiredSpaces,
    showRetiredMatch,
    type RetiredMatch,
  } from "$lib/utils/retiredSpaces";
  import { installSensitiveClipboard } from "$lib/utils/sensitiveClipboard";
  import {
    sessionSpaces,
    notice,
    sessionSpaceMemoryIds,
    enrichmentStore,
    appStatus,
    modelDownloads,
    networkStore,
    viewTransitionTarget,
  } from "$runes";
  import { Notice, VoiceRecorderView } from "$lib/components";
  import { hasPendingRestore } from "$commands";
  import { forgetBackStack, recordNavigation } from "$lib/utils";
  import { overlayTitlebar } from "$lib/utils/titlebar";
  import { viewportForPlatform } from "$lib/utils/viewport";

  import type { LayoutProps } from "./$types";
  import "../app.css";

  interface VirtualKeyboardLike extends EventTarget {
    boundingRect: DOMRectReadOnly;
    overlaysContent: boolean;
  }

  interface NavigatorWithVirtualKeyboard extends Navigator {
    virtualKeyboard?: VirtualKeyboardLike;
  }

  let { children }: LayoutProps = $props();
  let restorePending = $state(false);
  let refreshingSemantic = $state(false);
  let failedSemanticRevision = -1;

  $effect(() => {
    if (
      !page.data.semanticPending ||
      navigating.to ||
      refreshingSemantic ||
      semanticSearch.revision <= page.data.semanticRevision ||
      failedSemanticRevision === semanticSearch.revision
    )
      return;
    refreshingSemantic = true;
    const revision = semanticSearch.revision;
    void invalidate("memories:list")
      .catch(error => {
        failedSemanticRevision = revision;
        void logError(`Couldn't refresh meaning matches: ${String(error)}`);
      })
      .finally(() => {
        refreshingSemantic = false;
      });
  });

  function flushUiPreferences() {
    if (uiPreferences.ready)
      void uiPreferences.flush().catch(error => {
        void logError(`App preferences remain unsaved: ${String(error)}`);
      });
  }

  function flushHiddenUiPreferences() {
    if (document.visibilityState === "hidden") flushUiPreferences();
  }

  function showRestorePending() {
    restorePending = true;
  }

  function setRootVariable(name: string, value: string) {
    const rootStyle = document.documentElement.style;
    if (rootStyle.getPropertyValue(name) !== value)
      rootStyle.setProperty(name, value);
  }

  function setViewportVariables() {
    const nativeInsets = (
      window as Window & {
        NostuvaInsets?: { getInsets(): string };
      }
    ).NostuvaInsets;
    let nativeImeHeight = 0;
    if (nativeInsets) {
      const { edges, imeHeight } = parseNativeInsets(
        nativeInsets.getInsets(),
        window.devicePixelRatio,
      );
      nativeImeHeight = imeHeight;
      for (const [edge, pixels] of Object.entries(edges)) {
        setRootVariable(`--native-safe-area-${edge}`, `${pixels}px`);
      }
    }
    const visualViewport = window.visualViewport;
    const visualHeight = visualViewport?.height ?? window.innerHeight;
    if (platform === "ios")
      setRootVariable(
        "--ios-viewport-offset-top",
        `${visualViewport?.offsetTop ?? 0}px`,
      );
    const { inset, overlap } = measureKeyboard({
      layoutHeight: window.innerHeight,
      visualHeight,
      visualOffsetTop: visualViewport?.offsetTop ?? 0,
      virtualKeyboardHeight:
        (navigator as NavigatorWithVirtualKeyboard).virtualKeyboard
          ?.boundingRect.height ?? 0,
      nativeImeHeight,
    });

    setRootVariable("--app-usable-viewport-height", `${visualHeight}px`);
    setRootVariable("--app-keyboard-inset-height", `${inset}px`);
    setRootVariable("--app-keyboard-overlap-height", `${overlap}px`);
    setRootVariable("--app-visible-height", `${visualHeight - overlap}px`);
    keyboardInset.set(inset);
  }

  const scheduleViewportVariables = afterFocusChange(setViewportVariables);

  async function setupNotifications() {
    const granted = await isPermissionGranted();
    if (!granted) {
      const permission = await requestPermission();
      if (permission !== "granted") {
        logError("Notification permission was not granted");
        return;
      }
    }

    if (getOsType() !== "android") return;

    await createChannel({
      id: "reminders",
      name: "Reminders",
      description: "Scheduled memory reminders",
      importance: Importance.High,
      visibility: Visibility.Private,
    });
    await createChannel({
      id: "todo-reset",
      name: "Todo resets",
      description: "Scheduled todo reset notifications",
      importance: Importance.High,
      visibility: Visibility.Private,
    });
  }

  async function runStartupTask(
    label: string,
    task: () => Promise<unknown>,
  ): Promise<void> {
    try {
      await task();
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      console.error(`${label} failed:`, e);
      logError(`${label} failed: ${message}`);
    }
  }

  function whenIdle(task: () => void) {
    if ("requestIdleCallback" in window) requestIdleCallback(task);
    else setTimeout(task, 1000);
  }

  async function relockUnlockedSpaces() {
    if (sessionSpaces.size === 0) return;
    const vault = page.url.pathname.match(/^\/vault\/[^/]+/)?.[0];
    if (vault)
      refusePendingFileDrop(() =>
        notice.note("The space locked, so these files weren't added"),
      );
    const ids = [...sessionSpaces.keys()];
    if (!(await flushProtectedEdits(ids))) {
      logError("Protected edits could not be saved before relocking");
      notice.error(
        "Couldn't save every change before locking",
        "Unlock the space again to check them.",
      );
    }
    sessionSpaces.clear();
    sessionSpaceMemoryIds.clear();
    await Promise.allSettled(
      ids.map(id => sessionRelockSpace(id, { alreadyFlushed: true })),
    );
    const path = page.url.pathname;
    if (vault && (path === vault || path.startsWith(`${vault}/`))) {
      await goto("/", { replaceState: true, invalidate: ["spaces:list"] });
    } else {
      await invalidate("spaces:list");
    }
  }

  onMount(() => {
    function updateLinkCaptureContext() {
      void setLinkCaptureContext(navigator.onLine, !document.hidden).catch(
        error => {
          void logError(
            `Couldn't update link capture availability: ${String(error)}`,
          );
        },
      );
    }
    window.addEventListener("online", updateLinkCaptureContext);
    window.addEventListener("offline", updateLinkCaptureContext);
    document.addEventListener("visibilitychange", updateLinkCaptureContext);
    document.addEventListener("visibilitychange", flushHiddenUiPreferences);
    window.addEventListener("pagehide", flushUiPreferences);
    updateLinkCaptureContext();
    const uninstallExternalLinks = installExternalLinks();
    const uninstallDocumentPicker = installDocumentPicker(
      protectedFilePick.remember,
      protectedFilePick.failed,
      spaceId => sessionSpaces.authorization(spaceId),
      platform === "macos",
    );
    const uninstallReminderNavigation = installReminderNavigation(goto);
    const uninstallCloudVideoFrames = installCloudVideoFrames();
    const uninstallSensitiveClipboard = installSensitiveClipboard();
    if (overlayTitlebar) {
      document.documentElement.style.setProperty("--titlebar-overlay", "48px");
    }
    if (import.meta.env.DEV) {
      void import("$lib/dev/agent").then(module => module.startAgent());
    }
    let unlisten: (() => void) | undefined;
    let unlistenFocus: (() => void) | undefined;
    let unlistenSpaces: (() => void) | undefined;
    let unlistenCounters: (() => void) | undefined;
    let unlistenHistoryCleared: (() => void) | undefined;
    let unlistenLinks: (() => void)[] = [];
    const virtualKeyboard = (navigator as NavigatorWithVirtualKeyboard)
      .virtualKeyboard;

    setViewportVariables();
    if (platform === "ios") {
      const viewport = document.querySelector<HTMLMetaElement>(
        'meta[name="viewport"]',
      );
      if (viewport)
        viewport.content = viewportForPlatform(viewport.content, platform);
      edgeSwipe = createEdgeSwipe(routeSurface, backUnderlay, {
        enabled: () => page.url.pathname !== "/",
        blocked: () =>
          layerStack.size > 0 ||
          !!document.querySelector('[aria-modal="true"]'),
        back: () =>
          new Promise<void>((resolve, reject) => {
            finishSwipeBack = resolve;
            void goBack(currentParent() ?? "/").catch(reject);
          }),
      });
    }

    pagerSwipe = createPagerSwipe(routeSurface, pagerLayer, {
      neighbours: () => pagerRegistry.current?.neighbours ?? null,
      blocked: () =>
        layerStack.size > 0 || !!document.querySelector('[aria-modal="true"]'),
      mountPreview: (direction, target) => {
        const neighbours = pagerRegistry.current?.neighbours;
        const id = direction === -1 ? neighbours?.previous : neighbours?.next;
        const vault = id ? pagerRegistry.current?.vaultPeek?.(id) : null;
        const preloaded = id ? pagerRegistry.current?.preloaded?.(id) : null;
        if (!vault && pagePreview && preloaded?.memory) {
          const handle = mount(pagePreview, {
            target,
            props: { data: preloaded as unknown as PagePreviewData },
          });
          return () => void unmount(handle);
        }
        const memory =
          (id ? library.card(id) : undefined) ??
          page.data.memories?.find(candidate => candidate.id === id) ??
          null;
        const handle = mount(MemoryPeek, {
          target,
          props: { memory, vault: vault ?? null },
        });
        return () => void unmount(handle);
      },
      commit: direction =>
        pagerRegistry.current?.move(direction) ?? Promise.resolve(false),
    });

    const untrackFocusedField = focusedField.track();
    window.addEventListener("keydown", handleEscapeKey.observe, true);
    window.addEventListener("keydown", handleEscapeKey);
    window.addEventListener("resize", setViewportVariables);
    window.addEventListener("app:insets", setViewportVariables);
    window.visualViewport?.addEventListener("resize", setViewportVariables);
    window.visualViewport?.addEventListener("scroll", setViewportVariables);
    virtualKeyboard?.addEventListener("geometrychange", setViewportVariables);
    document.addEventListener("focusin", scheduleViewportVariables);
    document.addEventListener("focusout", scheduleViewportVariables);
    window.addEventListener("restore-pending", showRestorePending);

    (async () => {
      await runStartupTask("Network state", () => networkStore.init());
      await runStartupTask("Model download state", () => modelDownloads.init());
      await runStartupTask("Pending restore", async () => {
        restorePending ||= await hasPendingRestore();
      });
      await runStartupTask("Attach console", attachConsole);
      await runStartupTask("Notification channels", setupNotifications);
      await runStartupTask("Enrichment state init", () =>
        enrichmentStore.initFromDB(),
      );
      await runStartupTask("App status", () => appStatus.init());
      whenIdle(
        () =>
          void library.ensure().then(() => warmGardenMarksFor(library.index)),
      );

      await runStartupTask("Enrichment progress listener", async () => {
        unlisten = await listen<{ memory_id: string; status: string }>(
          "enrichment:progress",
          event => {
            if (
              event.payload.status === "completed" ||
              event.payload.status === "pending"
            ) {
              void refreshMemoryRow(event.payload.memory_id);
              if (page.data.memories) refreshListSoon();
              invalidate(`memory:${event.payload.memory_id}`);
            }
          },
        );
      });

      await runStartupTask("Automatic space membership listener", async () => {
        unlistenSpaces = await listen("spaces:membership-changed", () => {
          invalidate("spaces:list");
          refreshListSoon();
        });
      });

      await runStartupTask("Counter conversion listener", async () => {
        unlistenCounters = await listen<string[]>(
          "counters:converted",
          event => {
            for (const id of event.payload) {
              void refreshMemoryRow(id);
              invalidate(`memory:${id}`);
            }
            if (page.data.memories) refreshListSoon();
          },
        );
      });

      await runStartupTask("WebView history listener", async () => {
        unlistenHistoryCleared = await listen(
          "webview-history-cleared",
          forgetBackStack,
        );
      });

      await runStartupTask("Link capture listeners", async () => {
        unlistenLinks = await Promise.all([
          listen<{ memoryId: string }>("links:changed", event => {
            linkChanged(event.payload.memoryId);
            void refreshMemoryRow(event.payload.memoryId);
            if (page.data.memories) refreshListSoon();
            invalidate(`memory:${event.payload.memoryId}`);
          }),
          listen("sync:applied", () => {
            linksReceived();
            refreshListSoon();
          }),
          listen<string[]>("vault:retired", event => {
            void forgetRetiredSpaces(event.payload, page.url.pathname);
          }),
          listen<RetiredMatch>("vault:retired-match", event => {
            showRetiredMatch(event.payload);
            void invalidate("spaces:list");
          }),
          listen("links:imported", () => {
            refreshListSoon();
          }),
        ]);
        if (platform === "android") await invalidate("memories:list");
      });

      await runStartupTask("Window focus listener", async () => {
        async function relock() {
          protectedFilePick.dismiss();
          await relockUnlockedSpaces();
        }
        if (platform === "macos") {
          // A native drag can resign the key window while the app stays active.
          let pending: Promise<void> | undefined;
          unlistenFocus = await listen("native-app:background", () => {
            pending ??= relock().finally(() => (pending = undefined));
          });
          return;
        }
        const win = getCurrentWindow();
        const blurRelock = createBlurRelock(relock, undefined, async () =>
          platform === "linux"
            ? invoke<boolean>("native_picker_active")
            : platform === "android" && androidPickerActive(),
        );
        const relockInBackground = () => void blurRelock.backgrounded();
        const pickerLostFocus = () => void blurRelock.pickerBackgrounded();
        window.addEventListener("app:background", relockInBackground);
        window.addEventListener("app:picker-background", pickerLostFocus);
        const unlistenPicker =
          platform === "linux"
            ? await listen("native-picker:background", pickerLostFocus)
            : undefined;
        const unlistenWindow = await win.onFocusChanged(
          async ({ payload: focused }) => {
            if (focused) {
              blurRelock.focused();
              return;
            }
            if (sessionSpaces.size > 0) await blurRelock.blurred();
            else protectedFilePick.dismiss();
          },
        );
        unlistenFocus = () => {
          window.removeEventListener("app:background", relockInBackground);
          window.removeEventListener("app:picker-background", pickerLostFocus);
          unlistenPicker?.();
          unlistenWindow();
        };
      });
    })();

    return () => {
      uninstallExternalLinks();
      uninstallDocumentPicker();
      uninstallReminderNavigation();
      uninstallCloudVideoFrames();
      uninstallSensitiveClipboard();
      untrackFocusedField();
      window.removeEventListener("keydown", handleEscapeKey.observe, true);
      window.removeEventListener("keydown", handleEscapeKey);
      window.removeEventListener("resize", setViewportVariables);
      window.removeEventListener("app:insets", setViewportVariables);
      window.visualViewport?.removeEventListener(
        "resize",
        setViewportVariables,
      );
      window.visualViewport?.removeEventListener(
        "scroll",
        setViewportVariables,
      );
      virtualKeyboard?.removeEventListener(
        "geometrychange",
        setViewportVariables,
      );
      document.removeEventListener("focusin", scheduleViewportVariables);
      document.removeEventListener("focusout", scheduleViewportVariables);
      window.removeEventListener("restore-pending", showRestorePending);
      unlisten?.();
      unlistenFocus?.();
      unlistenSpaces?.();
      unlistenCounters?.();
      unlistenHistoryCleared?.();
      unlistenLinks.forEach(unlisten => unlisten());
      window.removeEventListener("online", updateLinkCaptureContext);
      window.removeEventListener("offline", updateLinkCaptureContext);
      document.removeEventListener(
        "visibilitychange",
        updateLinkCaptureContext,
      );
      document.removeEventListener(
        "visibilitychange",
        flushHiddenUiPreferences,
      );
      window.removeEventListener("pagehide", flushUiPreferences);
      flushUiPreferences();
      void setLinkCaptureContext(false, false).catch(() => {});
      edgeSwipe?.destroy();
      pagerSwipe?.destroy();
      finishSwipeBack?.();
    };
  });

  function isMemoryDetailPath(pathname: string) {
    return (
      /^\/[^/]+$/.test(pathname) &&
      pathname !== "/settings" &&
      !pathname.startsWith("/spaces")
    );
  }

  $effect(() => {
    applyUnlockedPrivacy(sessionSpaces.size > 0);
  });

  onNavigate(async navigation => {
    // Relock any active session space when navigating away from it.
    const fromPath = navigation.from?.url?.pathname ?? "";
    const toPath = navigation.to?.url?.pathname ?? "";
    if (
      (navigation.type !== "popstate" || (navigation.delta ?? 0) > 0) &&
      fromPath !== toPath
    ) {
      edgeSwipe?.capture(sessionSpaces.size > 0);
    }
    const match = fromPath.match(/^\/spaces\/([^/]+)$/);
    if (match) {
      const fromSlug = match[1];
      for (const [id, slug] of sessionSpaces) {
        if (slug === fromSlug) {
          const toMemoryMatch = toPath.match(/^\/([^/]+)$/);
          const isNavigatingToMember =
            toMemoryMatch !== null &&
            sessionSpaceMemoryIds.get(id)?.has(toMemoryMatch[1]) === true;

          if (!isNavigatingToMember) {
            try {
              await sessionRelockSpace(id);
              await invalidate("spaces:list");
            } catch (e) {
              console.error("Session relock failed:", e);
            } finally {
              sessionSpaces.delete(id);
              sessionSpaceMemoryIds.delete(id);
            }
          }
          break;
        }
      }
    }

    const vaultMatch = fromPath.match(/^\/vault\/([^/]+)/);
    if (
      vaultMatch &&
      sessionSpaces.has(vaultMatch[1]) &&
      toPath !== vaultMatch[0] &&
      !toPath.startsWith(`${vaultMatch[0]}/`)
    ) {
      const spaceId = vaultMatch[1];
      sessionSpaces.delete(spaceId);
      sessionSpaceMemoryIds.delete(spaceId);
      try {
        await sessionRelockSpace(spaceId);
      } catch (e) {
        console.error("Session relock failed:", e);
      }
    }

    // A captured snapshot of a protected page could outlive a relock mid-transition, so protected routes never animate.
    if (
      window.__NOSTUVA_DISABLE_VIEW_TRANSITIONS__ ||
      !document.startViewTransition ||
      fromPath.startsWith("/vault/") ||
      toPath.startsWith("/vault/") ||
      (fromPath.startsWith("/settings") && toPath.startsWith("/settings")) ||
      focusedTextEntry()?.hasAttribute("data-search-input") ||
      isMemoryDetailPath(toPath) ||
      lift.phase === "back" ||
      routeSurface?.classList.contains("edge-swiping")
    )
      return;

    const release = isMemoryDetailPath(fromPath)
      ? viewTransitionTarget.hold(fromPath.slice(1))
      : () => {};

    return new Promise(resolve => {
      document
        .startViewTransition(async () => {
          resolve();
          await navigation.complete;
        })
        .finished.then(release, release);
    });
  });

  let routeSurface: HTMLDivElement;
  let backUnderlay: HTMLDivElement;
  let pagerLayer: HTMLDivElement;
  let edgeSwipe: ReturnType<typeof createEdgeSwipe> | undefined;
  let pagerSwipe: ReturnType<typeof createPagerSwipe> | undefined;
  let finishSwipeBack: (() => void) | undefined;
  let pagePreview: typeof MemoryPagePreview | null = null;
  const platform = getOsType();

  function loadPagePreview() {
    if (pagePreview) return;
    void import("$lib/components/MemoryDetail/MemoryPagePreview.svelte").then(
      module => (pagePreview = module.default),
      error => logError(`Swipe page preview failed to load: ${String(error)}`),
    );
  }

  function currentParent() {
    const pathname = page.url.pathname;
    return parentRoute(pathname, listUrlFor(pathname.slice(1)));
  }

  const handleEscapeKey = createEscapeKeyHandler({
    stack: layerStack,
    focusedEditable: focusedTextEntry,
    inEditor: target =>
      target instanceof Element && !!target.closest(".ProseMirror"),
    pageAction: () => {
      const parent = currentParent();
      return parent ? () => void goBack(parent) : null;
    },
  });

  afterNavigate(navigation => {
    recordNavigation(navigation);
    if (isMemoryDetailPath(page.url.pathname)) loadPagePreview();
    if (navigation.type === "popstate" && (navigation.delta ?? 0) < 0) {
      edgeSwipe?.rewind(-(navigation.delta ?? 1));
    }
    finishSwipeBack?.();
    finishSwipeBack = undefined;
    if (page.url.pathname === "/") edgeSwipe?.clearPreview();
  });

  const backOrder = createBackOrder({
    stack: layerStack,
    focusedEditable: () =>
      editableHoldingKeyboard(focusedTextEntry(), keyboardInset.height > 0),
    page: () => void goBack(currentParent() ?? "/"),
  });

  $effect(() => {
    const atRoot = page.url.pathname === "/";
    if (
      platform !== "android" ||
      (atRoot && !layers.count && !focusedField.active)
    )
      return;
    let disposed = false;
    let remove: (() => void) | undefined;
    void onBackButtonPress(backOrder)
      .then(listener => {
        if (disposed) void listener.unregister();
        else remove = () => void listener.unregister();
      })
      .catch(error => console.error("Back button registration failed:", error));
    return () => {
      disposed = true;
      remove?.();
    };
  });
</script>

<DiagnosticsStatus />
<div class="relative h-screen overflow-x-clip bg-zinc-950">
  {#if overlayTitlebar && shellUi.titleRows === 0}
    <div class="titlebar-drag" data-tauri-drag-region></div>
  {/if}
  <div
    class="back-underlay"
    bind:this={backUnderlay}
    hidden
    inert
    aria-hidden="true"
  >
    <div class="back-underlay-base"></div>
  </div>
  <div
    class="route-surface"
    data-route-surface
    class:panel-docked={uiPreferences.ready &&
      detailPanels.hasPanel &&
      detailPanels.placement === "docked"}
    bind:this={routeSurface}
  >
    {#if uiPreferences.ready}
      <SceneHost />
      {@render children()}
    {:else if uiPreferences.error}
      <div class="flex h-full items-center justify-center p-6" role="alert">
        <div class="max-w-sm text-center">
          <p>{uiPreferences.error}</p>
          <button
            class="mt-4 rounded-lg border border-current/20 px-4 py-2"
            onclick={() => invalidate("memories:list")}>Retry</button
          >
        </div>
      </div>
    {/if}
  </div>
  <div class="pager-layer" bind:this={pagerLayer} aria-hidden="true"></div>
</div>

{#if uiPreferences.ready}
  <PaletteHost />
  <ContextMenuHost />

  <CaptureHost
    bind:this={captureHost.instance}
    onIngested={added => captureHost.ingested(added)}
  />

  <VoiceRecorderView />

  <LocationPromptHost />
  <PendingRemoval />
  <DeletedRecovery />
  {#if protectedFilePick.pending && protectedFilePick.pending.epoch === undefined}
    {#key protectedFilePick.pending.files}
      <ProtectedFileResume />
    {/key}
  {/if}
{/if}
<Notice />
<SpaceNotice />
<Opening />

{#if restorePending}
  <div
    class="fixed inset-0 z-[1000] flex items-center justify-center bg-black/90 p-6"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="restore-pending-title"
  >
    <div
      class="max-w-md rounded-2xl border border-white/20 bg-zinc-950 p-7 text-white shadow-xl"
    >
      <h2 id="restore-pending-title" class="text-xl font-semibold">
        Restore is ready
      </h2>
      <p class="mt-3 text-sm text-white/70">
        Quit the app completely, then reopen it to restore your backup. Don't
        change anything before then; it would be replaced. On Android,
        force-stop the app if closing it leaves it running.
      </p>
      <p class="mt-3 text-sm text-white/70">
        Check your memories, attachments and locked spaces before you delete the
        old installation.
      </p>
    </div>
  </div>
{/if}

<style>
  :global(:root) {
    --detail-panel-width: 400px;
  }

  .route-surface {
    position: relative;
    z-index: 1;
    height: 100%;
    width: 100%;
  }

  .back-underlay {
    position: fixed;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    background: var(--nk-base, #09090b);
  }

  .back-underlay::after {
    content: "";
    position: absolute;
    z-index: 2;
    inset: 0;
    background: rgb(0 0 0 / var(--back-dim, 0.35));
  }

  .back-underlay-base {
    position: absolute;
    inset: 0;
    background: var(--nk-base, #09090b);
  }

  .back-underlay-base:not(:only-child) {
    display: none;
  }

  .pager-layer {
    position: fixed;
    inset: 0;
    z-index: 2;
    overflow: hidden;
    pointer-events: none;
  }

  .pager-layer :global(.pager-preview) {
    position: absolute;
    inset: 0;
    will-change: transform;
  }

  :global(.pager-swiping) {
    will-change: transform;
  }

  :global(.edge-swiping) {
    background: var(--nk-base, #09090b);
    box-shadow: -8px 0 24px rgb(0 0 0 / 0.3);
    will-change: transform;
  }

  @media (min-width: 900px) {
    .route-surface.panel-docked {
      width: calc(100% - var(--detail-panel-width));
      --scene-inset-right: var(--detail-panel-width);
    }
  }
</style>
