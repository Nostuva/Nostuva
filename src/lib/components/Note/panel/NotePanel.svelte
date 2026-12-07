<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import { fly } from "svelte/transition";
  import { MediaQuery } from "svelte/reactivity";
  import type { Editor } from "@tiptap/core";
  import { portal } from "$lib/attachments";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { detailPanels } from "$lib/runes/detailPanels.svelte";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
  import type { Memory } from "$lib/types/memories";
  import type { TodoMeta } from "$lib/db/todos";
  import type { MemoryPersistenceController } from "$lib/utils/memoryPersistence.svelte";
  import { noteChrome } from "../noteChrome.svelte";
  import { icons } from "../dock/icons";
  import { returnFocusToEditor } from "./editorFocus";
  import { rememberedKeyboardHeight } from "./keyboardMemory";
  import { uiPreferences } from "$lib/runes/uiPreferences.svelte";
  import {
    holdAlso,
    holdKeyboardDown,
    releaseKeyboard,
    type KeyboardHold,
  } from "./phoneKeyboard";
  import {
    clampPanelDrag,
    dragEndsExpanded,
    expandedPanelHeight,
    isLifted,
    isTextEntry,
    NOTE_STRIP_PX,
    keyboardHasReplacedPanel,
    KEYBOARD_RETURN_TIMEOUT_MS,
    KEYBOARD_SLIDE_MS,
    PANEL_SECTIONS,
    panelHeightFor,
    placementFor,
    pressKeepsFieldFocus,
    SECTION_LABELS,
    spotInView,
    spotScrollTop,
    swapRuleFor,
    type PanelSection,
  } from "./panelState";
  import PageSection from "./PageSection.svelte";
  import NoteSection from "./NoteSection.svelte";

  interface Props {
    editor: Editor | null;
    memory: Memory;
    todoMeta: TodoMeta | null;
    persistence?: MemoryPersistenceController;
    isPinned: boolean;
    isPinning: boolean;
    onTogglePin: () => void;
  }

  const SLIDE_MS = 200;
  const SPOT_WATCH_MS = 2200;
  const RESERVE_VARIABLE = "--note-panel-height";
  const PANEL_ID = "note-panel";
  const BODY_ID = "note-panel-body";

  let {
    editor,
    memory,
    todoMeta,
    persistence,
    isPinned,
    isPinning,
    onTogglePin,
  }: Props = $props();

  const wide = new MediaQuery("(min-width: 900px)");
  const coarse = new MediaQuery("(pointer: coarse)");
  const reducedMotion = new MediaQuery("(prefers-reduced-motion: reduce)");

  let mounted = $state(false);
  let closing = $state(false);
  let intro = $state(true);
  let outro = $state(true);
  let panelHeight = $state(0);
  let fieldFocused = $state(false);
  let panelElement = $state<HTMLElement>();
  let bodyElement = $state<HTMLElement>();

  let expanded = $state(false);
  let dragHeight = $state<number | null>(null);
  let contentHeight = $state(0);
  let contentElement = $state<HTMLElement>();
  let viewportHeight = $state(
    typeof window === "undefined" ? 0 : window.innerHeight,
  );
  let drag: {
    pointerId: number;
    startY: number;
    startHeight: number;
    startExpanded: boolean;
    lastY: number;
    lastTime: number;
    velocity: number;
    moved: boolean;
  } | null = null;

  let holds: KeyboardHold[] = [];
  let keyboardWasUp = false;
  let editorHadFocus = false;
  let returnTimer: ReturnType<typeof setTimeout> | null = null;

  const placement = $derived(placementFor(wide.current, formFactor.compact));
  const side = $derived(placement === "side");
  const section = $derived(noteChrome.panelSection);
  const lifted = $derived(
    isLifted({
      placement,
      fieldFocused,
      keyboardHeight: keyboardInset.height,
    }),
  );
  const slideMs = $derived(reducedMotion.current ? 0 : SLIDE_MS);
  const expandedHeight = $derived(
    expandedPanelHeight(panelHeight, viewportHeight, contentHeight),
  );
  const shownHeight = $derived(
    dragHeight ?? (expanded ? expandedHeight : panelHeight),
  );
  const canExpand = $derived(!side && expandedHeight > panelHeight);

  function setReserve(px: number) {
    document.documentElement.style.setProperty(RESERVE_VARIABLE, `${px}px`);
  }

  function clearReserve() {
    document.documentElement.style.removeProperty(RESERVE_VARIABLE);
  }

  function clearReturnTimer() {
    if (returnTimer === null) return;
    clearTimeout(returnTimer);
    returnTimer = null;
  }

  function beginBottom() {
    keyboardWasUp = keyboardInset.height > 0;
    panelHeight = panelHeightFor({
      keyboardHeight: keyboardInset.height,
      rememberedKeyboardHeight: uiPreferences.get("keyboardHeight"),
      visibleHeight: window.visualViewport?.height ?? window.innerHeight,
    });
    intro = !keyboardWasUp;
    setReserve(panelHeight);
    mounted = true;
    holds = holdKeyboardDown(editor?.view.dom ?? null);
  }

  function begin() {
    clearReturnTimer();
    closing = false;
    expanded = false;
    dragHeight = null;
    editorHadFocus = editor?.isFocused ?? false;
    if (side) {
      intro = true;
      mounted = true;
      return;
    }
    beginBottom();
  }

  function finishClose(animate: boolean) {
    clearReturnTimer();
    outro = animate;
    clearReserve();
    closing = false;
    mounted = false;
    fieldFocused = false;
    expanded = false;
    dragHeight = null;
  }

  function endBottom() {
    const showAgain = noteChrome.closeRequest.keyboard && keyboardWasUp;
    releaseKeyboard(holds, showAgain);
    holds = [];
    if (!showAgain) {
      finishClose(true);
      return;
    }
    closing = true;
    returnTimer = setTimeout(
      () => finishClose(false),
      KEYBOARD_RETURN_TIMEOUT_MS,
    );
  }

  function end() {
    if (!mounted) return;
    if (side) {
      mounted = false;
      outro = true;
      if (noteChrome.closeRequest.keyboard) {
        returnFocusToEditor(editor, editorHadFocus);
      }
      return;
    }
    endBottom();
  }

  $effect(() => {
    const open = noteChrome.panelOpen;
    untrack(() => (open ? begin() : end()));
  });

  $effect(() => {
    const height = shownHeight;
    if (!mounted || side || closing || dragHeight !== null) return;
    setReserve(height);
  });

  $effect(() => {
    noteChrome.setPanelExpanded(mounted && !side && expanded);
  });

  $effect(() => {
    const panel = panelElement;
    const body = bodyElement;
    const content = contentElement;
    if (!panel || !body || !content) return;
    function measure() {
      const style = getComputedStyle(body!);
      const padding =
        parseFloat(style.paddingTop) + parseFloat(style.paddingBottom);
      const chrome = panel!.offsetHeight - body!.offsetHeight;
      contentHeight = chrome + padding + content!.offsetHeight;
    }
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(content);
    return () => observer.disconnect();
  });

  $effect(() => {
    function measure() {
      viewportHeight = window.innerHeight;
    }
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  });

  $effect(() => {
    if (!closing) return;
    if (!keyboardHasReplacedPanel(keyboardInset.height, panelHeight)) return;
    const timer = setTimeout(() => finishClose(false), KEYBOARD_SLIDE_MS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    void placement;
    untrack(() => {
      if (mounted && noteChrome.panelOpen) {
        noteChrome.closePanel({ keyboard: false });
      }
    });
  });

  $effect(() => {
    const height = rememberedKeyboardHeight(keyboardInset.height);
    if (height !== null) uiPreferences.set("keyboardHeight", height);
  });

  $effect(() => {
    if (!mounted) return;
    const rule = swapRuleFor(placement);
    return untrack(() =>
      detailPanels.register(
        PANEL_ID,
        () => noteChrome.closePanel({ keyboard: rule.returnKeyboard }),
        rule.presentation,
      ),
    );
  });

  useLayer(
    "sheet",
    () => noteChrome.panelOpen,
    () => noteChrome.closePanel({ keyboard: getOsType() !== "android" }),
  );

  $effect(() => {
    if (!mounted || side) return;
    function holdOnFocus(event: FocusEvent) {
      const target = event.target;
      if (
        !(target instanceof HTMLElement) ||
        closing ||
        !detailPanels.isTop(PANEL_ID)
      )
        return;
      if (panelElement?.contains(target)) return;
      if (target.isContentEditable) {
        holds = holdAlso(holds, target);
        return;
      }
      if (isTextEntry(target) && !holds.some(held => held.target === target)) {
        noteChrome.closePanel({ keyboard: false });
      }
    }
    document.addEventListener("focusin", holdOnFocus, true);
    return () => document.removeEventListener("focusin", holdOnFocus, true);
  });

  function trackField(event: FocusEvent) {
    const target = event.target as HTMLElement | null;
    fieldFocused = isTextEntry(target);
  }

  function releaseField() {
    fieldFocused = false;
  }

  function holdFieldFocus(event: MouseEvent) {
    const target = event.target instanceof Element ? event.target : null;
    if (pressKeepsFieldFocus(fieldFocused, target)) event.preventDefault();
  }

  $effect(() => {
    const element = panelElement;
    if (!element) return;
    element.addEventListener("mousedown", holdFieldFocus);
    return () => element.removeEventListener("mousedown", holdFieldFocus);
  });

  function followSpot(body: HTMLElement, spot: string): () => void {
    const find = () =>
      body.querySelector<HTMLElement>(`[data-panel-spot="${spot}"]`);

    function place(force: boolean) {
      const target = find();
      if (!target) return;
      const bodyBox = body.getBoundingClientRect();
      const targetBox = target.getBoundingClientRect();
      if (!force && spotInView(bodyBox.top, bodyBox.bottom, targetBox.top)) {
        return;
      }
      body.scrollTop = spotScrollTop(
        body.scrollTop,
        bodyBox.top,
        targetBox.top,
      );
    }

    place(true);
    const frame = requestAnimationFrame(() => place(true));
    const observer = new ResizeObserver(() => place(false));
    observer.observe(body);
    const viewport = window.visualViewport;
    const onViewport = () => place(false);
    viewport?.addEventListener("resize", onViewport);
    const stop = setTimeout(() => {
      observer.disconnect();
      viewport?.removeEventListener("resize", onViewport);
    }, SPOT_WATCH_MS);
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(stop);
      observer.disconnect();
      viewport?.removeEventListener("resize", onViewport);
    };
  }

  $effect(() => {
    const request = noteChrome.spotRequest;
    const body = bodyElement;
    if (!request || !body || section !== "note") return;
    let cancel = () => {};
    let cancelled = false;
    void tick().then(() => {
      if (!cancelled) cancel = followSpot(body, request.spot);
    });
    return () => {
      cancelled = true;
      cancel();
    };
  });

  function choose(next: PanelSection) {
    noteChrome.showSection(next);
    if (bodyElement) bodyElement.scrollTop = 0;
  }

  function tabKeydown(event: KeyboardEvent, current: PanelSection) {
    const step =
      event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const index = PANEL_SECTIONS.indexOf(current);
    const next =
      PANEL_SECTIONS[
        (index + step + PANEL_SECTIONS.length) % PANEL_SECTIONS.length
      ];
    choose(next);
    queueMicrotask(() =>
      panelElement
        ?.querySelector<HTMLElement>(`[data-panel-tab="${next}"]`)
        ?.focus(),
    );
  }

  function toggleExpanded() {
    if (!canExpand) return;
    expanded = !expanded;
  }

  function grabDown(event: PointerEvent) {
    if (!canExpand || event.button > 0) return;
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    drag = {
      pointerId: event.pointerId,
      startY: event.clientY,
      startHeight: shownHeight,
      startExpanded: expanded,
      lastY: event.clientY,
      lastTime: event.timeStamp,
      velocity: 0,
      moved: false,
    };
  }

  function grabMove(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    const rise = drag.startY - event.clientY;
    if (Math.abs(rise) > 4) drag.moved = true;
    if (!drag.moved) return;
    const elapsed = event.timeStamp - drag.lastTime;
    if (elapsed > 0) {
      const speed = (drag.lastY - event.clientY) / elapsed;
      drag.velocity = drag.velocity * 0.7 + speed * 0.3;
    }
    drag.lastY = event.clientY;
    drag.lastTime = event.timeStamp;
    dragHeight = clampPanelDrag(
      drag.startHeight + rise,
      panelHeight,
      expandedHeight,
    );
  }

  function grabEnd(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    const finished = drag;
    drag = null;
    const handle = event.currentTarget as HTMLElement;
    if (handle.hasPointerCapture(event.pointerId)) {
      handle.releasePointerCapture(event.pointerId);
    }
    if (event.type === "pointercancel") {
      dragHeight = null;
      return;
    }
    if (!finished.moved) {
      dragHeight = null;
      toggleExpanded();
      return;
    }
    expanded = dragEndsExpanded({
      startHeight: finished.startHeight,
      startExpanded: finished.startExpanded,
      height: dragHeight ?? finished.startHeight,
      velocity: finished.velocity,
      collapsedHeight: panelHeight,
      expandedHeight,
    });
    dragHeight = null;
  }

  function grabKey(event: KeyboardEvent) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      toggleExpanded();
    } else if (event.key === "ArrowUp" && canExpand) {
      event.preventDefault();
      expanded = true;
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      expanded = false;
    }
  }

  onDestroy(() => {
    clearReturnTimer();
    clearReserve();
    releaseKeyboard(holds, false);
    holds = [];
    noteChrome.closePanel({ keyboard: false });
  });
</script>

{#if mounted}
  <aside
    bind:this={panelElement}
    id={PANEL_ID}
    class="note-panel"
    class:side
    class:bottom={!side}
    class:docked={side && detailPanels.placement === "docked"}
    class:lifted
    class:dragging={dragHeight !== null}
    class:expanded
    aria-label="Note panel"
    inert={closing}
    use:portal
    style:--panel-control={coarse.current ? "44px" : "36px"}
    style:--panel-height="{shownHeight}px"
    style:--panel-strip={expanded ? `${NOTE_STRIP_PX}px` : undefined}
    onfocusin={trackField}
    onfocusout={releaseField}
    in:fly={side
      ? { x: 32, duration: intro ? slideMs : 0 }
      : { y: panelHeight, duration: intro ? slideMs : 0 }}
    out:fly={side
      ? { x: 32, duration: outro ? slideMs : 0 }
      : { y: panelHeight, duration: outro ? slideMs : 0 }}
  >
    {#if canExpand}
      <div
        class="grab"
        role="button"
        tabindex="0"
        aria-label={expanded ? "Collapse panel" : "Expand panel"}
        aria-expanded={expanded}
        data-panel-action="grab"
        onpointerdown={grabDown}
        onpointermove={grabMove}
        onpointerup={grabEnd}
        onpointercancel={grabEnd}
        onkeydown={grabKey}
      >
        <span class="grab-bar"></span>
      </div>
    {/if}
    <div class="head">
      <div class="tabs" role="tablist" aria-label="Note panel sections">
        {#each PANEL_SECTIONS as id (id)}
          <button
            type="button"
            role="tab"
            class="tab"
            class:active={section === id}
            id="note-panel-tab-{id}"
            aria-selected={section === id}
            aria-controls={BODY_ID}
            tabindex={section === id ? 0 : -1}
            data-panel-tab={id}
            onmousedown={event => event.preventDefault()}
            onclick={() => choose(id)}
            onkeydown={event => tabKeydown(event, id)}
          >
            {SECTION_LABELS[id]}
          </button>
        {/each}
      </div>
      <div class="head-actions">
        {#if side}
          <button
            type="button"
            class="head-button"
            data-panel-action="placement"
            aria-label={detailPanels.placement === "docked"
              ? "Float panel over content"
              : "Dock panel beside content"}
            aria-pressed={detailPanels.placement === "docked"}
            onmousedown={event => event.preventDefault()}
            onclick={() => detailPanels.togglePlacement()}
          >
            <svg
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="1.5"
              aria-hidden="true"
            >
              <rect x="3.5" y="4.5" width="17" height="15" rx="2"></rect>
              <path d="M14.5 5v14"></path>
              <path
                d={detailPanels.placement === "docked"
                  ? "m9 9-3 3 3 3"
                  : "m7 9 3 3-3 3"}
              ></path>
            </svg>
          </button>
          <button
            type="button"
            class="head-button"
            data-panel-action="close"
            aria-label="Close panel"
            onmousedown={event => event.preventDefault()}
            onclick={() => noteChrome.closePanel()}
          >
            <span class="glyph">{@html icons.close}</span>
          </button>
        {:else}
          {#if canExpand}
            <button
              type="button"
              class="head-button"
              data-panel-action="expand"
              aria-label={expanded ? "Collapse panel" : "Expand panel"}
              aria-pressed={expanded}
              onmousedown={event => event.preventDefault()}
              onclick={toggleExpanded}
            >
              <span class="glyph"
                >{@html expanded
                  ? icons.panelCollapse
                  : icons.panelExpand}</span
              >
            </button>
          {/if}
          <button
            type="button"
            class="done"
            data-panel-action="close"
            onmousedown={event => event.preventDefault()}
            onclick={() => noteChrome.closePanel()}
          >
            Done
          </button>
        {/if}
      </div>
    </div>

    <div
      bind:this={bodyElement}
      class="body"
      id={BODY_ID}
      role="tabpanel"
      aria-labelledby="note-panel-tab-{section}"
      data-panel-section={section}
    >
      <div bind:this={contentElement} class="body-content">
        {#if section === "note"}
          {#key memory.id}
            <NoteSection
              {memory}
              {todoMeta}
              {persistence}
              {editor}
              {isPinned}
              {isPinning}
              {onTogglePin}
            />
          {/key}
        {:else if editor}
          {#key editor}
            <PageSection {editor} />
          {/key}
        {:else}
          <p class="loading" role="status">The editor is still loading.</p>
        {/if}
      </div>
    </div>
  </aside>
{/if}

<style>
  .note-panel {
    position: fixed;
    z-index: 45;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    overflow: hidden;
    background: rgb(6 8 12);
    color: rgb(255 255 255 / 0.74);
    font-family: var(--font-sans);
    font-size: 0.8125rem;
  }

  .note-panel.bottom {
    right: 0;
    bottom: 0;
    left: 0;
    height: var(--panel-height);
    padding-bottom: var(--app-safe-area-bottom, 0px);
    border-top: 1px solid var(--nk-hairline);
    transition: height 200ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .note-panel.bottom.dragging {
    transition: none;
  }

  .grab {
    display: grid;
    flex: none;
    place-items: center;
    height: 22px;
    cursor: grab;
    touch-action: none;
    -webkit-tap-highlight-color: transparent;
  }

  .grab:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .grab-bar {
    width: 36px;
    height: 4px;
    border-radius: 2px;
    background: rgb(255 255 255 / 0.3);
  }

  .note-panel.bottom.lifted {
    height: min(
      var(--panel-height),
      calc(
        var(--app-usable-viewport-height, 100dvh) -
          var(--app-keyboard-overlap-height, 0px) -
          var(--app-safe-area-top, 0px) - var(--panel-strip, 24px)
      )
    );
    transform: translateY(calc(-1 * var(--app-keyboard-overlap-height, 0px)));
  }

  .note-panel.side {
    top: var(--app-safe-area-top, 0px);
    right: 0.75rem;
    bottom: 0.75rem;
    width: calc(var(--detail-panel-width, 400px) - 1.5rem);
    border: 1px solid var(--nk-hairline);
    border-radius: 14px;
  }

  .note-panel.side.docked {
    right: 0;
    bottom: var(--app-safe-area-bottom, 0px);
    width: var(--detail-panel-width, 400px);
    border: 0;
    border-left: 1px solid var(--nk-hairline);
    border-radius: 0;
  }

  .head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 2px 12px 0 16px;
  }

  .tabs {
    display: flex;
    gap: 4px;
  }

  .tab {
    position: relative;
    min-height: var(--panel-control, 36px);
    padding: 0 10px;
    border-radius: 9px;
    color: rgb(255 255 255 / 0.5);
    font-family: var(--font-serif);
    font-size: 1.125rem;
    font-weight: 500;
    letter-spacing: -0.01em;
    -webkit-tap-highlight-color: transparent;
    transition: color 150ms ease;
  }

  .tab::after {
    content: "";
    position: absolute;
    right: 10px;
    bottom: 4px;
    left: 10px;
    height: 2px;
    background: var(--nk-cyan);
    opacity: 0;
    transform: scaleX(0.4);
    transform-origin: left;
    transition:
      opacity 200ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 200ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .tab.active {
    color: rgb(255 255 255 / 0.92);
  }

  .tab.active::after {
    opacity: 1;
    transform: scaleX(1);
  }

  @media (hover: hover) {
    .tab:hover {
      color: rgb(255 255 255 / 0.9);
    }
  }

  .tab:focus-visible,
  .head-button:focus-visible,
  .done:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .head-actions {
    display: flex;
    align-items: center;
  }

  .head-button,
  .done {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: var(--panel-control, 36px);
    min-height: var(--panel-control, 36px);
    border-radius: 9px;
    color: rgb(255 255 255 / 0.62);
    -webkit-tap-highlight-color: transparent;
  }

  .done {
    padding: 0 12px;
    color: var(--nk-cyan-soft);
    font-size: 0.9375rem;
  }

  .head-button svg,
  .glyph,
  .glyph :global(svg) {
    width: 18px;
    height: 18px;
  }

  @media (hover: hover) {
    .head-button:hover {
      background: rgb(255 255 255 / 0.08);
      color: rgb(255 255 255 / 0.95);
    }
  }

  .body {
    flex: 1 1 auto;
    min-height: 0;
    padding: 4px 16px 16px;
    overflow-y: auto;
    overscroll-behavior: contain;
    touch-action: pan-y;
  }

  .body-content {
    display: flow-root;
  }

  .loading {
    margin: 12px 2px;
    color: rgb(255 255 255 / 0.5);
  }

  @media (prefers-reduced-motion: reduce) {
    .note-panel.bottom {
      transition: none;
    }
    .tab,
    .tab::after {
      transition: none;
    }
  }
</style>
