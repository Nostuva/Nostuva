<script lang="ts">
  import { onMount, tick } from "svelte";
  import { registerComposerStart } from "./Shell/compose";
  import { Editor, Icon } from "$components";
  import { check, close, microphone } from "$icons";
  import { masonry, portalWhile } from "$lib/attachments";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import { virtualMasonryFor } from "$lib/runes/virtualMasonry.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
  import { notice, voiceRecorder } from "$runes";
  import { getMemoryGrid } from "$lib/runes/memoryGrid.svelte";
  import { composerSpansFullRow } from "$lib/utils/memoryLayout";
  import {
    composerHasContent,
    composerLinesFor,
    firstRowReserve,
    rememberComposerLines,
    restingComposerLines,
    type CardBox,
  } from "$lib/utils/composerRoom";

  import { layoutTop } from "$lib/utils/layoutTop";
  import { parseInvokeError } from "$lib/utils/errors";
  import { TemporalDraftController } from "$lib/utils/temporalDraft.svelte";

  import type { Editor as TiptapEditor } from "@tiptap/core";
  import type { JSONContent } from "@tiptap/core";

  interface VirtualKeyboardLike {
    overlaysContent: boolean;
  }

  interface NavigatorWithVirtualKeyboard extends Navigator {
    virtualKeyboard?: VirtualKeyboardLike;
  }

  interface Props {
    centered?: boolean;
    target?: HTMLElement | null;
  }

  let { centered = false, target = null }: Props = $props();

  const masonryAttach = masonry({ rowHeight: 1, gap: 0 });
  const CENTRED_LINES = 5;
  const draft = new TemporalDraftController();
  const grid = getMemoryGrid();
  const columnSpan = $derived(composerSpansFullRow(grid.columns) ? "all" : "2");

  let editorInstance: TiptapEditor | null = $state(null);
  let hasContent = $state(false);
  let composerLines = $state(restingComposerLines());
  let anchorElement: HTMLDivElement | undefined = $state();
  let isImmersive = $state(false);
  let isDraftReady = $state(false);
  let initialContent: JSONContent | null = $state(null);
  let panelElement: HTMLDivElement | undefined = $state();
  let panelHeight = $state(0);
  let committing = false;

  function getCurrentContent(): JSONContent | null {
    if (editorInstance && !editorInstance.isDestroyed) {
      return editorInstance.isEmpty ? null : editorInstance.getJSON();
    }
    return null;
  }

  function focusEditor() {
    requestAnimationFrame(() => {
      if (!editorInstance || editorInstance.isDestroyed) return;
      editorInstance.commands.focus();
    });
  }

  function setImmersive(next: boolean) {
    if (isImmersive !== next) {
      draft.scheduleSave(getCurrentContent());
      isImmersive = next;
    }
    focusEditor();
  }

  useLayer(
    "immersive",
    () => isImmersive,
    () => setImmersive(false),
  );

  async function handleSave() {
    if (
      committing ||
      !editorInstance ||
      editorInstance.isDestroyed ||
      editorInstance.isEmpty
    ) {
      return;
    }

    const editor = editorInstance;
    const content = editor.getJSON();
    if (panelElement?.contains(document.activeElement)) editor.view.focus();
    committing = true;
    const saving = draft.commit(content);
    editor.commands.clearContent();
    try {
      await saving;
      if (isImmersive) {
        const focused = panelElement?.contains(document.activeElement);
        isImmersive = false;
        await tick();
        if (focused && !editor.isDestroyed) editor.view.focus();
      }
      notice.silent("Note saved");
    } catch (error) {
      if (!editor.isDestroyed) {
        if (editor.isEmpty) editor.commands.setContent(content);
        else {
          editor.commands.insertContentAt(0, content.content ?? [], {
            updateSelection: false,
          });
        }
        draft.scheduleSave(getCurrentContent());
      }
      const appError = parseInvokeError(error);
      notice.error("Couldn't save the note", appError.details);
    } finally {
      committing = false;
    }
  }

  $effect(() => {
    if (!panelElement) return;

    const element = panelElement;

    function updatePanelHeight() {
      if (isImmersive) return;
      panelHeight = Math.ceil(element.getBoundingClientRect().height);
    }

    updatePanelHeight();

    const observer = new ResizeObserver(() => updatePanelHeight());
    observer.observe(element);

    return () => observer.disconnect();
  });

  $effect(() => {
    const current = editorInstance;
    if (!current || current.isDestroyed) return;
    const editor: TiptapEditor = current;

    function syncContent() {
      hasContent = composerHasContent(editor.state.doc);
    }
    function saveDraft() {
      draft.scheduleSave(getCurrentContent());
    }

    syncContent();
    editor.on("transaction", syncContent);
    editor.on("update", saveDraft);

    return () => {
      if (!editor.isDestroyed) {
        editor.off("transaction", syncContent);
        editor.off("update", saveDraft);
      }
    };
  });

  function placeInGrid(node: HTMLElement) {
    const virtual = virtualMasonryFor(target) ?? grid?.virtual ?? null;
    const detach = (virtual?.extra ?? masonryAttach)(node);
    return () => {
      if (typeof detach === "function") detach();
      for (const property of [
        "position",
        "left",
        "right",
        "top",
        "grid-column",
        "translate",
      ]) {
        node.style.removeProperty(property);
      }
    };
  }

  function placeComposer(node: HTMLElement) {
    const home = node.parentElement;
    if (!home) return;
    $effect.pre(() => {
      const destination = target ?? home;
      if (node.parentElement === destination) return;
      const focused = node.contains(document.activeElement);
      destination.prepend(node);
      if (focused && editorInstance && !editorInstance.isDestroyed) {
        editorInstance.view.focus();
      }
    });
    return () => node.remove();
  }

  $effect(() => {
    if (
      !isDraftReady ||
      !anchorElement ||
      !panelElement ||
      isImmersive ||
      centered
    ) {
      return;
    }
    const keyboardHeight = keyboardInset.height;
    const compact = formFactor.compact;

    const anchor = anchorElement;
    const panel = panelElement;
    let frame = 0;

    function placedCardsFrom(first: HTMLElement): CardBox[] {
      const cards: CardBox[] = [];
      for (
        let next: Element | null = first;
        next instanceof HTMLElement;
        next = next.nextElementSibling
      ) {
        const { translate } = getComputedStyle(next);
        if (translate === "none") continue;
        cards.push({
          top: layoutTop(next.offsetTop, translate),
          height: next.offsetHeight,
        });
      }
      return cards;
    }

    function measureLines() {
      const body = panel.querySelector<HTMLElement>(".rich-text");
      if (!body) return;

      const dock = document.querySelector<HTMLElement>("[data-dock]");
      const dockReserve = dock
        ? dock.offsetHeight + parseFloat(getComputedStyle(dock).bottom)
        : 0;
      const firstCard = anchor.nextElementSibling as HTMLElement | null;
      let firstRow = 0;
      if (firstCard && composerSpansFullRow(grid.columns)) {
        const placedCards = placedCardsFrom(firstCard);
        if (placedCards.length === 0) return;
        firstRow = firstRowReserve(placedCards);
      } else if (firstCard) {
        firstRow = firstCard.offsetHeight;
      }
      const reserve = firstRow
        ? firstRow + parseFloat(getComputedStyle(anchor).marginBottom)
        : 0;

      composerLines = composerLinesFor({
        fold:
          (window.visualViewport?.height ?? window.innerHeight) -
          keyboardHeight -
          dockReserve,
        top: anchor.getBoundingClientRect().top + window.scrollY,
        chrome: panel.offsetHeight - body.offsetHeight,
        reserve,
        lineHeight: parseFloat(getComputedStyle(body).lineHeight),
        compact,
      });
      if (keyboardHeight === 0) rememberComposerLines(composerLines);
    }

    function scheduleMeasure() {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(measureLines);
    }

    scheduleMeasure();

    const observer = new ResizeObserver(scheduleMeasure);
    observer.observe(document.documentElement);
    if (anchor.parentElement) observer.observe(anchor.parentElement);
    if (anchor.nextElementSibling) observer.observe(anchor.nextElementSibling);
    window.addEventListener("resize", scheduleMeasure);
    window.visualViewport?.addEventListener("resize", scheduleMeasure);

    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      window.removeEventListener("resize", scheduleMeasure);
      window.visualViewport?.removeEventListener("resize", scheduleMeasure);
    };
  });

  $effect(() => {
    if (!isImmersive) return;

    const virtualKeyboard = (navigator as NavigatorWithVirtualKeyboard)
      .virtualKeyboard;
    if (!virtualKeyboard) return;

    const previousOverlaysContent = virtualKeyboard.overlaysContent;
    virtualKeyboard.overlaysContent = true;
    window.dispatchEvent(new Event("resize"));

    return () => {
      virtualKeyboard.overlaysContent = previousOverlaysContent;
      window.dispatchEvent(new Event("resize"));
    };
  });

  onMount(() => {
    const unregisterStart = registerComposerStart(() => setImmersive(true));
    let cancelled = false;
    let removeCloseListener = () => {};

    function handlePageHide() {
      cancelled = true;
      const remove = removeCloseListener;
      removeCloseListener = () => {};
      remove();
    }

    function handleVisibilityChange() {
      if (!document.hidden) return;
      void draft.flushNow();
    }

    document.addEventListener("visibilitychange", handleVisibilityChange);
    window.addEventListener("pagehide", handlePageHide);

    async function setup() {
      try {
        const loaded = await draft.load();
        if (cancelled) return;
        initialContent = loaded;
      } finally {
        if (!cancelled) {
          isDraftReady = true;
        }
      }

      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        if (cancelled) return;

        const currentWindow = getCurrentWindow();
        const remove = await currentWindow.onCloseRequested(async event => {
          event.preventDefault();
          draft.scheduleSave(getCurrentContent());
          await draft.flushNow();
          await currentWindow.destroy();
        });
        if (cancelled) remove();
        else removeCloseListener = remove;
      } catch {
        // no-op
      }
    }

    void setup();

    return () => {
      unregisterStart();
      handlePageHide();
      draft.destroy();
      document.removeEventListener("visibilitychange", handleVisibilityChange);
      window.removeEventListener("pagehide", handlePageHide);
    };
  });
</script>

<!-- The anchor keeps the masonry cell (and its height) while the panel is
     lifted out of flow in immersive mode. -->
<div
  bind:this={anchorElement}
  class="anchor"
  class:centered
  style:--composer-lines={centered ? CENTRED_LINES : composerLines}
  style:height={isImmersive && panelHeight > 0 ? `${panelHeight}px` : null}
  data-masonry-columns={centered ? undefined : columnSpan}
  {@attach placeComposer}
  {@attach centered ? undefined : target && placeInGrid}
>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    bind:this={panelElement}
    data-composer
    class="panel"
    class:immersive={isImmersive}
    class:keyboard-up={isImmersive && keyboardInset.height > 0}
    {@attach portalWhile(() => isImmersive)}
    role={isImmersive ? "dialog" : undefined}
    aria-modal={isImmersive ? "true" : undefined}
    aria-label={isImmersive ? "Immersive writing editor" : undefined}
    onclick={e => {
      if (isImmersive && e.target === e.currentTarget) setImmersive(false);
    }}
  >
    {#if isDraftReady}
      <Editor
        autosave={false}
        content={initialContent ?? undefined}
        onEditorReady={editor => {
          editorInstance = editor;
          if (isImmersive) focusEditor();
        }}
        onManualSave={handleSave}
        onImmersive={() => setImmersive(true)}
        showToolbar={isImmersive}
        placeholder="Start writing…"
      />

      <button
        onclick={() => setImmersive(!isImmersive)}
        class="corner-btn"
        title={isImmersive ? "Close immersive mode" : "Immersive writing mode"}
        aria-label={isImmersive
          ? "Close immersive mode"
          : "Immersive writing mode"}
      >
        {#if isImmersive}
          <Icon icon={close} class="size-3.5" />
        {:else}
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
          >
            <polyline points="15 3 21 3 21 9" />
            <polyline points="9 21 3 21 3 15" />
            <line x1="21" y1="3" x2="14" y2="10" />
            <line x1="3" y1="21" x2="10" y2="14" />
          </svg>
        {/if}
      </button>

      {#if isImmersive && formFactor.compact}
        <button
          onclick={handleSave}
          onmousedown={event => event.preventDefault()}
          class="corner-btn save-btn immersive-save"
          class:slot-hidden={!hasContent}
          inert={!hasContent}
          title="Save note"
          aria-label="Save note"
        >
          <Icon icon={check} class="size-4" />
        </button>
      {/if}

      {#if !isImmersive}
        <button
          onclick={() => voiceRecorder.begin()}
          class="corner-btn slot-btn"
          class:slot-hidden={hasContent || centered}
          inert={hasContent || centered}
          title="Record a voice note"
          aria-label="Record a voice note"
        >
          <Icon icon={microphone} class="size-4" />
        </button>

        <button
          onclick={handleSave}
          onmousedown={event => {
            if (editorInstance?.isFocused) event.preventDefault();
          }}
          class="corner-btn slot-btn save-btn"
          class:slot-hidden={!hasContent}
          inert={!hasContent}
          title="Save note"
          aria-label="Save note"
        >
          <Icon icon={check} class="size-4" />
        </button>
      {/if}
    {:else}
      <div class="rich-text" aria-hidden="true"></div>
    {/if}
  </div>
</div>

<style>
  .anchor {
    position: relative;
    margin-bottom: 0.5rem;
  }

  .anchor.centered {
    width: 100%;
    margin: 0;
  }

  .anchor.centered .panel:not(.immersive) {
    border-radius: 1rem;
    padding: 1.25rem 1.5rem;
  }

  .anchor.centered .panel:not(.immersive) > :global(.rich-text) {
    font-size: 1.1rem;
  }

  .panel {
    display: flex;
    position: relative;
    flex-direction: column;
    min-width: 0;
    border: 1px solid rgba(255, 255, 255, 0.07);
    border-radius: 0.75rem;
    background: var(--nk-surface);
    padding: 0.75rem 1rem;
    overflow: hidden;
  }

  .panel.immersive {
    position: fixed;
    inset: 0;
    z-index: 60;
    align-items: center;
    height: var(--app-usable-viewport-height, 100dvh);
    border: none;
    border-radius: 0;
    background: rgba(6, 8, 12, 0.8);
    backdrop-filter: blur(6px) saturate(0.5);
    padding: calc(clamp(4rem, 10dvh, 5rem) + var(--app-safe-area-top))
      clamp(1rem, 5dvw, 2.5rem)
      calc(
        1rem +
          max(
            var(--app-safe-area-bottom),
            var(--app-keyboard-overlap-height, env(keyboard-inset-height, 0px))
          )
      );
    animation: immersive-in 400ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .panel.immersive.keyboard-up {
    padding-top: calc(3.75rem + var(--app-safe-area-top));
  }

  @keyframes immersive-in {
    from {
      opacity: 0;
      background: rgba(6, 8, 12, 0);
      backdrop-filter: blur(0px) saturate(1);
    }
  }

  .panel > :global(.rich-text) {
    height: calc(var(--ns-line-height, 1.85) * 1em * var(--composer-lines, 3));
    transition: height 200ms cubic-bezier(0.16, 1, 0.3, 1);
    padding-right: 4rem;
    color: rgba(255, 255, 255, 0.82);
    font-size: var(--ns-font-size, 0.95rem);
    font-family: var(--ns-font-family, var(--font-serif));
    line-height: var(--ns-line-height, 1.85);
    letter-spacing: 0.01em;
  }

  .panel.immersive > :global(.rich-text) {
    flex: 1 1 auto;
    width: min(100%, 42.5rem);
    height: auto;
    min-height: 0;
    padding-right: 0;
    color: rgba(255, 255, 255, 0.85);
    font-size: 1.15rem;
    line-height: 2;
  }

  /* VS Code-style scroll buffer at the bottom */
  .panel.immersive :global(.tiptap) {
    padding-bottom: clamp(4rem, 20svh, 10rem);
  }

  .panel :global(p.is-editor-empty:first-child::before) {
    font-style: italic;
  }

  .corner-btn {
    display: flex;
    position: absolute;
    top: 0.75rem;
    right: 0.75rem;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    border-radius: 0.5rem;
    color: rgba(255, 255, 255, 0.28);
    transition:
      color 300ms,
      background 300ms;
  }

  .panel.immersive .corner-btn {
    top: calc(1.5rem + var(--app-safe-area-top));
    right: calc(1.5rem + var(--app-safe-area-right));
    width: 2.25rem;
    height: 2.25rem;
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.04);
  }

  .corner-btn svg {
    width: 1rem;
    height: 1rem;
  }

  .corner-btn::after {
    content: "";
    position: absolute;
    inset: -0.5rem;
  }

  .slot-btn {
    top: auto;
    bottom: 0.75rem;
    transition:
      color 300ms,
      background 300ms,
      opacity 200ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 200ms cubic-bezier(0.16, 1, 0.3, 1),
      visibility 0s;
  }

  .slot-btn.slot-hidden {
    transform: scale(0.7);
    visibility: hidden;
    opacity: 0;
    transition:
      color 300ms,
      background 300ms,
      opacity 150ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 150ms cubic-bezier(0.16, 1, 0.3, 1),
      visibility 0s linear 150ms;
    pointer-events: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .slot-btn,
    .slot-btn.slot-hidden,
    .panel > :global(.rich-text) {
      transition: none;
    }
  }

  .corner-btn:hover {
    background: rgba(255, 255, 255, 0.06);
    color: rgba(255, 255, 255, 0.6);
  }

  .save-btn {
    border: 1px solid color-mix(in srgb, var(--nk-cyan) 28%, transparent);
    background: color-mix(in srgb, var(--nk-cyan) 8%, transparent);
    color: var(--nk-cyan-soft);
  }

  .panel.immersive .immersive-save {
    right: calc(1.5rem + var(--app-safe-area-right) + 2.25rem + 0.75rem);
  }

  .panel.immersive .immersive-save.slot-hidden {
    visibility: hidden;
    opacity: 0;
  }

  .save-btn::after {
    inset: calc(-0.5rem - 1px);
  }

  .save-btn:hover {
    border-color: color-mix(in srgb, var(--nk-cyan) 50%, transparent);
    background: color-mix(in srgb, var(--nk-cyan) 16%, transparent);
    color: var(--nk-cyan-soft);
  }

  .corner-btn:focus-visible {
    outline: none;
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--nk-cyan) 70%, transparent);
  }
</style>
