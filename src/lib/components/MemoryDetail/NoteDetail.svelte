<script lang="ts">
  import { sealedText } from "$lib/attachments/sealedText";
  import { memoryStore } from "$lib/memoryStore";
  import { onDestroy, onMount, untrack } from "svelte";
  import { error, info, warn } from "@tauri-apps/plugin-log";

  import { taskSelection, writingDefaults } from "$runes";
  import {
    keyboardInset,
    holdWindowStill,
  } from "$lib/runes/keyboardInset.svelte";
  import { notice } from "$lib/runes/activity.svelte";
  import TaskSelectionBar from "$lib/components/Note/TaskSelectionBar.svelte";
  import NoteBar from "$lib/components/Note/NoteBar.svelte";
  import NoteDetails from "$lib/components/Note/NoteDetails.svelte";
  import NotePanel from "$lib/components/Note/panel/NotePanel.svelte";
  import {
    requestForControl,
    type NoteSpot,
  } from "$lib/components/Note/panel/panelState";
  import EditorDock from "$lib/components/Note/dock/EditorDock.svelte";
  import { noteChrome } from "$lib/components/Note/noteChrome.svelte";
  import { writingSpace } from "$lib/components/Note/writingSpace.svelte";
  import { shortcutsStore } from "$lib/runes/shortcuts.svelte";
  import {
    createNoteScroll,
    type NoteScroll,
  } from "$lib/components/Note/noteScroll";
  import { saveStateOf } from "$lib/components/Note/dock/status";
  import { shellUi } from "$lib/components/Shell/panelState.svelte";
  import { overlayTitlebar } from "$lib/utils/titlebar";
  import { chipStoredText } from "$lib/components/Note/menus/chipText";
  import { maskVeilsInJson } from "$lib/components/Note/extensions/veil";

  import type { MemoryDetailProps } from "$types";
  import type { Editor, JSONContent } from "@tiptap/core";
  import {
    defaultStyleCss,
    FULL_LINE_WIDTH,
    getNoteDefaultStyle,
    NOTE_PAGE_LINE_WIDTH,
    noteDefaultStyleOf,
    resolveDefaultStyle,
    sameDefaultStyle,
    withLineWidthDefault,
    type DefaultStyle,
  } from "$lib/components/Note/extensions/textStyle";

  interface VirtualKeyboardLike {
    overlaysContent: boolean;
  }

  interface NavigatorWithVirtualKeyboard extends Navigator {
    virtualKeyboard?: VirtualKeyboardLike;
  }

  interface NotePageProps {
    isPinned: boolean;
    isPinning: boolean;
    backHref: string;
    onBack: (event: MouseEvent) => void;
    onTogglePin: () => void;
    eagerEditor?: boolean;
  }

  let {
    memory,
    tags,
    todoMeta,
    persistence,
    isPinned,
    isPinning,
    backHref,
    onBack,
    onTogglePin,
    eagerEditor = false,
  }: MemoryDetailProps & NotePageProps = $props();
  const store = memoryStore();

  writingSpace.enterNote();
  const releaseWindow = holdWindowStill();
  onDestroy(() => {
    writingSpace.enterNote();
    releaseWindow();
  });

  const headerShown = $derived(writingSpace.headerShown);

  let root = $state<HTMLElement>();
  let scroller = $state<HTMLElement>();
  let scrollerWidth = $state(0);
  const TEXT_MARGIN_PX = 16;

  let liveNoteStyle = $state<DefaultStyle | null>(null);
  let textWidth = $state(0);
  let column = $state<HTMLElement>();
  let barSlot = $state<HTMLElement>();
  let scroll = $state.raw<NoteScroll | null>(null);
  let barShown = $state(false);
  let titleInView = $state(true);
  let titleElement = $state<HTMLTextAreaElement | undefined>(undefined);
  let noteEditor = $state<Editor | null>(null);
  let titleContainerWidth = $state(0);
  let editorComponent = $state<Promise<
    typeof import("$lib/components/Note/Editor.svelte")
  > | null>(null);
  let editorLoadAnimationFrameId: number | null = null;
  let editorLoadIdleCallbackId: number | null = null;
  let editorLoadTimeoutId: ReturnType<typeof setTimeout> | null = null;
  let isMounted = false;

  let title = $state(untrack(() => memory.title || ""));
  let bodyDraft = $state(untrack(() => extractPlainText(memory.body)));
  let bodyDraftDirty = $state(false);
  let editorInitialContent = $derived(
    bodyDraftDirty ? createPlainTextDocument(bodyDraft) : memory.body,
  );

  function saveMemory(content: JSONContent) {
    persistence?.schedulePatch({ body: JSON.stringify(content) });
  }

  function createPlainTextDocument(text: string): JSONContent {
    const paragraphs = text.split(/\n{2,}/).map(paragraph => {
      const content = paragraph
        .split("\n")
        .flatMap<JSONContent>((line, index) => [
          ...(index > 0 ? [{ type: "hardBreak" }] : []),
          ...(line ? [{ type: "text", text: line }] : []),
        ]);

      return content.length > 0
        ? { type: "paragraph", content }
        : { type: "paragraph" };
    });

    return {
      type: "doc",
      content: paragraphs.length > 0 ? paragraphs : [{ type: "paragraph" }],
    };
  }

  function extractPlainText(value: string | JSONContent | undefined): string {
    const content =
      typeof value === "string" ? parseEditorJson(value) : (value ?? null);
    if (!content) return "";

    return collectText(maskVeilsInJson(content)).trim();
  }

  function parseEditorJson(raw: string): JSONContent | null {
    try {
      return JSON.parse(raw) as JSONContent;
    } catch {
      return null;
    }
  }

  function collectText(node: JSONContent): string {
    if (typeof node.text === "string") return node.text;
    const chipText = chipStoredText(node);
    if (chipText !== null) return chipText;
    if (!node.content?.length) return "";

    const separator =
      node.type === "doc" || node.type === "paragraph" ? "\n" : "";

    return node.content
      .map(child => collectText(child))
      .filter(Boolean)
      .join(separator);
  }

  function handleDraftInput() {
    bodyDraftDirty = true;
    persistence?.schedulePatch({
      body: JSON.stringify(createPlainTextDocument(bodyDraft)),
    });
  }

  function updateTitleHeight() {
    if (!titleElement) return;
    titleElement.style.height = "auto";
    titleElement.style.height = `${titleElement.scrollHeight}px`;
  }

  function startEditorImport() {
    if (!isMounted || editorComponent !== null) return;

    editorComponent = import("$lib/components/Note/Editor.svelte");
  }

  function scheduleEditorLoad(immediate = false) {
    if (
      !isMounted ||
      editorComponent !== null ||
      editorLoadAnimationFrameId !== null ||
      editorLoadIdleCallbackId !== null ||
      editorLoadTimeoutId !== null
    ) {
      return;
    }

    if (immediate) {
      startEditorImport();
      return;
    }

    editorLoadAnimationFrameId = window.requestAnimationFrame(() => {
      editorLoadAnimationFrameId = null;
      const requestIdleCallback = (
        window as {
          requestIdleCallback?: typeof window.requestIdleCallback;
        }
      ).requestIdleCallback;

      if (requestIdleCallback) {
        editorLoadIdleCallbackId = requestIdleCallback.call(
          window,
          function handleEditorIdleLoad() {
            editorLoadIdleCallbackId = null;
            startEditorImport();
          },
          { timeout: 5000 },
        );
        return;
      }

      editorLoadTimeoutId = globalThis.setTimeout(() => {
        editorLoadTimeoutId = null;
        startEditorImport();
      }, 250);
    });
  }

  function focusBodyFromTitle(event: KeyboardEvent) {
    if (event.key !== "Enter" || event.isComposing) return;
    event.preventDefault();
    if (noteEditor) {
      noteEditor.chain().focus("start").run();
      return;
    }
    scheduleEditorLoad(true);
    document.querySelector<HTMLTextAreaElement>(".note-editor-draft")?.focus();
  }

  function handleEditorError(loadError: unknown) {
    const details =
      loadError instanceof Error ? loadError.message : String(loadError);
    void warn(
      `Note editor failed to load for memory [${memory.id}]: ${details}`,
    );
  }

  onMount(() => {
    isMounted = true;
    scheduleEditorLoad(eagerEditor);

    return () => {
      isMounted = false;
      if (editorLoadAnimationFrameId !== null) {
        window.cancelAnimationFrame(editorLoadAnimationFrameId);
      }
      const cancelIdleCallback = (
        window as {
          cancelIdleCallback?: typeof window.cancelIdleCallback;
        }
      ).cancelIdleCallback;
      if (editorLoadIdleCallbackId !== null && cancelIdleCallback) {
        cancelIdleCallback.call(window, editorLoadIdleCallbackId);
      }
      if (editorLoadTimeoutId !== null) {
        globalThis.clearTimeout(editorLoadTimeoutId);
      }
    };
  });

  $effect(() => {
    const memoryId = memory.id;
    const nextTitle = memory.title || "";
    untrack(() => {
      title = nextTitle;
      bodyDraft = extractPlainText(memory.body);
      bodyDraftDirty = false;
    });
    void memoryId;
  });

  $effect(() => {
    title;
    untrack(() => {
      persistence?.schedulePatch({ title });
    });
  });

  $effect(() => {
    titleContainerWidth;
    title;
    titleElement;
    updateTitleHeight();
  });

  $effect(() => {
    const fonts = document.fonts;
    if (!fonts) return;
    void fonts.ready.then(updateTitleHeight);
    fonts.addEventListener("loadingdone", updateTitleHeight);
    return () => fonts.removeEventListener("loadingdone", updateTitleHeight);
  });

  $effect(() => {
    if (!noteEditor) return;
    return noteChrome.attach(noteEditor);
  });

  $effect(() => {
    const editor = noteEditor;
    if (!editor) return;
    function read() {
      const next = getNoteDefaultStyle(editor!);
      if (!liveNoteStyle || !sameDefaultStyle(liveNoteStyle, next)) {
        liveNoteStyle = next;
      }
    }
    read();
    editor.on("transaction", read);
    return () => editor.off("transaction", read);
  });

  const resolvedNoteStyle = $derived(
    withLineWidthDefault(
      resolveDefaultStyle(
        liveNoteStyle ?? noteDefaultStyleOf(memory.body),
        writingDefaults.current,
      ),
      NOTE_PAGE_LINE_WIDTH,
    ),
  );
  const noteStyleCss = $derived(defaultStyleCss(resolvedNoteStyle));
  const fullMeasure = $derived(resolvedNoteStyle.lineWidth === FULL_LINE_WIDTH);
  const columnMax = $derived(
    fullMeasure || textWidth <= 0
      ? "100%"
      : `${textWidth + 2 * TEXT_MARGIN_PX}px`,
  );

  function watchMeasure(node: HTMLElement) {
    const observer = new ResizeObserver(entries => {
      textWidth = entries[0]?.contentRect.width ?? 0;
    });
    observer.observe(node);
    return () => observer.disconnect();
  }

  $effect(() => {
    if (noteChrome.panelOpen) untrack(() => scheduleEditorLoad(true));
  });

  let saveWasFailing = false;

  $effect(() => {
    const state = persistence
      ? saveStateOf(persistence, noteChrome.awaitingSave)
      : ("saved" as const);
    untrack(() => {
      writingSpace.setSaveState(state);
      const failing = state === "failed";
      if (failing && !saveWasFailing) {
        notice.error(
          "Couldn't save this note",
          "Your changes are kept and will be saved on the next try.",
        );
      }
      saveWasFailing = failing;
    });
  });

  $effect(() => {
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
  async function showTitle() {
    if (!scroll) return;
    await scroll.revealTop();
    titleElement?.focus({ preventScroll: true });
  }

  function onHideHeader() {
    const byKeyboard = !!document.activeElement?.closest(".hide-header");
    writingSpace.toggleHeader();
    if (byKeyboard) noteEditor?.chain().focus().run();
  }

  function openPanelAt(spot: NoteSpot) {
    noteChrome.openPanel(requestForControl(spot));
  }

  let editorWaiters: ((editor: Editor | null) => void)[] = [];

  function whenEditor(): Promise<Editor | null> {
    if (noteEditor) return Promise.resolve(noteEditor);
    scheduleEditorLoad(true);
    return new Promise(resolve => {
      editorWaiters.push(resolve);
      setTimeout(() => {
        editorWaiters = editorWaiters.filter(waiter => waiter !== resolve);
        resolve(noteEditor);
      }, 8000);
    });
  }

  function closePanelForTag() {
    noteChrome.closePanel({ keyboard: true });
  }

  function matchesShortcut(event: KeyboardEvent, shortcut: string): boolean {
    const parts = shortcut.split("-");
    const key = parts[parts.length - 1].toLowerCase();
    const wantsMod = parts.includes("Mod");
    const wantsShift = parts.includes("Shift");
    const hasMod = event.ctrlKey || event.metaKey;
    return (
      event.key.toLowerCase() === key &&
      hasMod === wantsMod &&
      event.shiftKey === wantsShift &&
      !event.altKey
    );
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing) return;
    if (!matchesShortcut(event, shortcutsStore.getShortcut("header"))) return;
    event.preventDefault();
    writingSpace.toggleHeader();
  }

  $effect(() => {
    if (!root || !scroller || !column || !barSlot) return;
    const controller = untrack(() =>
      createNoteScroll({
        root: root!,
        scroller: scroller!,
        column: column!,
        barSlot: barSlot!,
        shown: () => writingSpace.headerShown,
        editor: () => noteEditor,
        keyboardUp: () => keyboardInset.height > 0,
        onBar: visible => (barShown = visible),
      }),
    );
    scroll = controller;
    const unregister = writingSpace.registerHeaderChange(commit =>
      controller.holdAnchor(commit),
    );
    return () => {
      unregister();
      controller.destroy();
      scroll = null;
    };
  });

  const memoryId = $derived(memory.id);

  $effect(() => {
    void memoryId;
    untrack(() => {
      writingSpace.enterNote();
      scroll?.reset();
    });
  });

  $effect(() => {
    const editor = noteEditor;
    const controller = scroll;
    if (!editor || !controller) return;
    function changed() {
      controller?.onEditorChange();
    }
    editor.on("update", changed);
    editor.on("selectionUpdate", changed);
    return () => {
      editor.off("update", changed);
      editor.off("selectionUpdate", changed);
    };
  });

  $effect(() => {
    const editor = noteEditor;
    if (!editor || editorWaiters.length === 0) return;
    const waiters = editorWaiters;
    editorWaiters = [];
    for (const resolve of waiters) resolve(editor);
  });

  $effect(() => {
    if (!overlayTitlebar) return;
    untrack(() => (shellUi.titleRows += 1));
    return () => untrack(() => (shellUi.titleRows -= 1));
  });

  $effect(() => {
    const element = titleElement;
    const area = scroller;
    if (!element || !area) {
      titleInView = false;
      return;
    }
    const observer = new IntersectionObserver(
      entries => {
        titleInView = entries.some(entry => entry.isIntersecting);
      },
      { root: area, rootMargin: "-48px 0px 0px 0px" },
    );
    observer.observe(element);
    return () => observer.disconnect();
  });
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<div
  bind:this={root}
  class="note-page"
  class:keyboard-up={keyboardInset.height > 0}
  class:bar-up={barShown}
  class:header-hidden={!headerShown}
  class:full-measure={fullMeasure}
  style:--note-column-max={columnMax}
  style:--note-full-width="{scrollerWidth}px"
>
  {#if overlayTitlebar}
    <div class="drag-strip" data-tauri-drag-region></div>
  {/if}
  <div
    bind:this={scroller}
    bind:clientWidth={scrollerWidth}
    class="note-scroll"
    style:--note-scroll-width="{fullMeasure ? 0 : scrollerWidth}px"
  >
    <div class="measure-probe" aria-hidden="true">
      <div class="rich-text" style={noteStyleCss} {@attach watchMeasure}></div>
    </div>
    <div
      bind:this={column}
      class="note-column"
      bind:clientWidth={titleContainerWidth}
    >
      {#if headerShown}
        <div class="note-header">
          <div class="static-row">
            <NoteBar
              variant="row"
              {isPinned}
              {isPinning}
              {backHref}
              {onBack}
              {onTogglePin}
              {onHideHeader}
              panelOpen={noteChrome.panelOpen}
              onOpenPanel={() => noteChrome.togglePanel()}
            />
          </div>
          <div class="title-field">
            <textarea
              spellcheck={store.allows("systemSpelling")}
              {@attach sealedText(store.sealed)}
              bind:this={titleElement}
              id="title"
              placeholder="Title"
              bind:value={title}
              rows={1}
              maxlength={124}
              class="note-title"
              oninput={updateTitleHeight}
              onkeydown={focusBodyFromTitle}
              onfocus={() => scheduleEditorLoad(true)}></textarea>
          </div>
          <NoteDetails
            {memory}
            {tags}
            refreshKey={noteChrome.spacesVersion}
            {whenEditor}
            onOpenPanel={openPanelAt}
            onAddTag={closePanelForTag}
          />
        </div>
      {/if}

      {#if taskSelection.active && taskSelection.memoryId === memory.id}
        <TaskSelectionBar memoryId={memory.id} />
      {/if}

      <div class="note-body">
        <svelte:boundary onerror={handleEditorError}>
          {#if editorComponent}
            {#await editorComponent}
              <textarea
                spellcheck={store.allows("systemSpelling")}
                {@attach sealedText(store.sealed)}
                class="note-editor-loading note-editor-draft"
                bind:value={bodyDraft}
                oninput={handleDraftInput}
                onfocus={() => scheduleEditorLoad(true)}
                placeholder="Start writing…"></textarea>
            {:then { default: Editor }}
              <Editor
                autosave={true}
                className="note-detail-editor flex-1"
                lineWidthDefault={NOTE_PAGE_LINE_WIDTH}
                content={editorInitialContent}
                memoryId={memory.id}
                onSave={saveMemory}
                onSaveSettled={() => noteChrome.handedToPersistence()}
                onImmersive={() => writingSpace.toggleFocusMode()}
                onHeader={() => writingSpace.toggleHeader()}
                onToolbar={() => writingSpace.toggleDock()}
                onEditorReady={editor => {
                  noteEditor = editor;
                }}
                registerFlush={flush => persistence?.addFlushSource(flush)}
                scrollMode="page"
                showToolbar={false}
                placeholder="Start writing…"
              />
            {:catch}
              <div class="note-editor-loading note-editor-loading-error">
                The editor didn't load. Close this note and open it again.
              </div>
            {/await}
          {:else}
            <textarea
              spellcheck={store.allows("systemSpelling")}
              {@attach sealedText(store.sealed)}
              class="note-editor-loading note-editor-draft"
              bind:value={bodyDraft}
              oninput={handleDraftInput}
              placeholder="Start writing…"
              onclick={() => scheduleEditorLoad(true)}
              onpointerdown={() => scheduleEditorLoad(true)}
              onfocusin={() => scheduleEditorLoad(true)}></textarea>
          {/if}

          {#snippet failed()}
            <div class="note-editor-loading note-editor-loading-error">
              The editor didn't load. Close this note and open it again.
            </div>
          {/snippet}
        </svelte:boundary>
      </div>
    </div>
  </div>

  <div
    bind:this={barSlot}
    class="bar-slot"
    class:shown={barShown}
    inert={!barShown}
    data-tauri-drag-region={overlayTitlebar ? true : undefined}
  >
    <div class="bar-surface"></div>
    <NoteBar
      variant="bar"
      {title}
      titleVisible={!titleInView}
      {isPinned}
      {isPinning}
      {backHref}
      {onBack}
      {onTogglePin}
      {onHideHeader}
      panelOpen={noteChrome.panelOpen}
      onOpenPanel={() => noteChrome.togglePanel()}
      onTitle={showTitle}
    />
  </div>

  {#if noteEditor}
    <div class="dock-slot" class:covered={noteChrome.panelExpanded}>
      <EditorDock
        editor={noteEditor}
        panelOpen={noteChrome.panelOpen}
        onOpenPanel={() => noteChrome.togglePanel()}
      />
    </div>
  {/if}
</div>

<NotePanel
  editor={noteEditor}
  {memory}
  {todoMeta}
  {persistence}
  {isPinned}
  {isPinning}
  {onTogglePin}
/>

<style>
  .note-page {
    --note-bar-h: max(44px, var(--titlebar-overlay, 0px));
    --note-bar-top: calc(-1 * var(--titlebar-overlay, 0px));
    --note-bar-lead: calc(var(--titlebar-overlay, 0px) * 1.6);
    --note-gutter: 6px;
    position: relative;
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-height: 0;
    width: 100%;
  }

  .note-page {
    --note-margin: 16px;
  }

  @media (min-width: 900px) and (hover: hover) and (pointer: fine) {
    .note-page.full-measure {
      --note-margin: clamp(16px, calc(var(--note-full-width) * 0.035), 56px);
    }
  }

  .note-scroll {
    position: relative;
    flex: 1 1 0;
    min-height: 0;
    overflow-x: hidden;
    overflow-y: scroll;
    overscroll-behavior-y: contain;
    scrollbar-gutter: stable;
    scroll-padding-bottom: 36px;
    container-type: size;
  }

  .measure-probe {
    position: absolute;
    inset: 0 0 auto;
    height: 0;
    padding-inline: var(--note-margin);
    overflow: hidden;
    visibility: hidden;
    pointer-events: none;
  }

  .measure-probe > :global(.rich-text) {
    width: 100%;
    max-width: var(--ns-line-width, none);
    height: 0;
  }

  .note-column {
    box-sizing: border-box;
    width: 100%;
    max-width: var(--note-column-max, 100%);
    margin-inline: auto;
    padding-inline: var(--note-margin);
  }

  .note-page.header-hidden .note-column {
    padding-top: calc(12px + var(--hold-gap, 0px));
  }

  .note-page.header-hidden .note-body {
    min-height: calc(100cqh - 12px);
  }

  .note-body {
    display: flex;
    flex-direction: column;
    min-height: 100cqh;
  }

  .static-row {
    height: var(--note-bar-h);
    margin-inline: -10px;
  }

  .bar-up .static-row {
    visibility: hidden;
  }

  .dock-slot {
    box-sizing: border-box;
    width: 100%;
    max-width: 884px;
    margin-inline: auto;
    padding-inline: 22px;
  }

  .dock-slot.covered {
    display: none;
  }

  .drag-strip {
    position: absolute;
    z-index: 4;
    top: var(--note-bar-top);
    right: 0;
    left: 0;
    height: var(--titlebar-overlay, 0px);
  }

  .bar-slot {
    position: absolute;
    z-index: 5;
    top: var(--note-bar-top);
    right: 0;
    left: 0;
    height: var(--note-bar-h);
    padding-left: var(--note-bar-lead);
    padding-right: var(--note-scrollbar, 0px);
    visibility: hidden;
    transform: translateY(var(--bar-shift, -100%));
    touch-action: none;
  }

  .bar-slot.shown {
    visibility: visible;
  }

  .bar-slot:global([data-settling]) {
    transition:
      transform 180ms cubic-bezier(0.16, 1, 0.3, 1),
      visibility 0s linear 180ms;
  }

  .bar-slot:global([data-settling]).shown {
    transition: transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .bar-surface {
    position: absolute;
    inset: 0;
    border-bottom: 1px solid var(--nk-hairline);
    background: rgb(9 9 11);
    opacity: var(--bar-surface, 1);
    pointer-events: none;
  }

  .bar-slot > :global(.note-bar) {
    position: relative;
    max-width: calc(
      var(--note-column-max, 100%) - 2 * var(--note-margin) + 20px
    );
    margin-inline: auto;
  }

  @media (prefers-reduced-motion: reduce) {
    .bar-slot:global([data-settling]),
    .bar-slot:global([data-settling]).shown {
      transition: none;
    }
  }

  .title-field {
    position: relative;
    padding-block: 0.25rem;
  }
  .title-field::after {
    content: "";
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    height: 2px;
    background: var(--nk-cyan);
    opacity: 0;
    transform: scaleX(0.4);
    transform-origin: left;
    transition:
      opacity 200ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 200ms cubic-bezier(0.16, 1, 0.3, 1);
  }
  .title-field:focus-within::after {
    opacity: 1;
    transform: scaleX(1);
  }
  @media (prefers-reduced-motion: reduce) {
    .title-field::after {
      transition: none;
    }
  }
  .note-title {
    display: block;
    width: 100%;
    border: 0;
    border-radius: 0;
    background: transparent;
    padding: 0;
    box-shadow: none;
    color: rgb(255 255 255 / 0.92);
    caret-color: var(--nk-cyan);
    font-family: var(--font-serif);
    font-size: clamp(1.75rem, 1.4rem + 1.2vw, 2.25rem);
    font-weight: 500;
    letter-spacing: -0.01em;
    line-height: 1.2;
    resize: none;
    overflow-y: hidden;
    scrollbar-width: none;
    outline: none;
  }
  .note-title::-webkit-scrollbar {
    display: none;
  }
  .note-title::placeholder {
    color: rgb(255 255 255 / 0.5);
  }
  .note-editor-loading {
    display: flex;
    min-height: 0;
    flex: 1 1 auto;
    align-items: flex-start;
    border: 0;
    background: transparent;
    padding: 0;
    color: rgba(255, 255, 255, 0.86);
    font-family: var(--font-serif);
    font-size: 1.05rem;
  }

  .note-editor-loading-error {
    align-items: center;
    justify-content: center;
    color: rgba(252, 165, 165, 0.78);
  }

  .note-editor-draft {
    width: 100%;
    resize: none;
    outline: none;
  }

  .note-editor-draft::placeholder {
    color: rgba(255, 255, 255, 0.5);
  }

  .note-body :global(.tiptap) {
    overflow: visible;
    transition: none;
  }

  :global(.note-detail-editor .tiptap) {
    caret-color: var(--nk-cyan);
    padding-bottom: clamp(6rem, 25svh, 16rem);
  }

  .keyboard-up :global(.note-detail-editor .editor-surface) {
    min-height: 6rem;
  }

  .keyboard-up :global(.note-detail-editor .tiptap) {
    padding-bottom: 2rem;
  }
</style>
