<script lang="ts">
  import { fade } from "svelte/transition";
  import { tick } from "svelte";
  import Icon from "$lib/components/Icon.svelte";
  import ToolButton from "./ToolButton.svelte";
  import ChromeStatus from "./ChromeStatus.svelte";
  import ArrowHeadFields from "./ArrowHeadFields.svelte";
  import StyleFields from "./StyleFields.svelte";
  import ColourPicker from "$lib/components/Note/dock/ColourPicker.svelte";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { pdfChromePrefs } from "$lib/pdf/pdfChromePrefs.svelte";
  import type { ChromeLayers } from "$lib/pdf/chromeLayers.svelte";
  import {
    COLOUR_PRESETS,
    HIGHLIGHT_PRESETS,
    type PenStyle,
    type ShapeGroup,
    type StyleOf,
    type TextStyle,
  } from "$lib/pdf/styleModel";
  import {
    annotate,
    annotatePen,
    annotateHighlight,
    annotateText,
    arrowLeft,
    bookmark,
    check,
    chevronDown,
    download,
    eye,
    close,
    info,
    redo,
    shapeArrow,
    shapeEllipse,
    shapeLine,
    shapeRect,
    trash,
    undo,
  } from "$icons";
  import type { ChromeShapeType, PdfChromeApi } from "./types";

  let { api, layers }: { api: PdfChromeApi; layers: ChromeLayers } = $props();

  const shapeIcons: Record<ChromeShapeType, string> = {
    rect: shapeRect,
    ellipse: shapeEllipse,
    arrow: shapeArrow,
    line: shapeLine,
  };
  const shapeLabels: Record<ChromeShapeType, string> = {
    rect: "Square",
    ellipse: "Circle",
    arrow: "Arrow",
    line: "Line",
  };
  const shapeTypes: ChromeShapeType[] = ["rect", "ellipse", "arrow", "line"];
  const DOCK_HIGHLIGHTS = HIGHLIGHT_PRESETS.slice(0, 4);
  const DOCK_FILLS = COLOUR_PRESETS.filter(preset => preset.id !== "ink");

  const reducedMotion =
    typeof matchMedia === "function" &&
    matchMedia("(prefers-reduced-motion: reduce)").matches;
  const FADE_IN = reducedMotion ? 0 : 200;
  const FADE_OUT = reducedMotion ? 0 : 110;

  const BOX_SELECTION_UNDO_MIN = 350;
  let viewportWidth = $state(1000);

  const selecting = $derived(
    api.selection.kind !== null && api.tool === "none",
  );
  const editingHead = $derived(
    api.arrowStyle &&
      (selecting || (api.tool === "shape" && layers.shapeStyle)),
  );
  $effect(() => {
    if (!editingHead) layers.closeArrowHead();
  });

  const layerId = $derived.by(() => {
    if (layers.arrowHead && editingHead) return "arrow-head";
    if (layers.colour) return `colour-${layers.colour}`;
    if (layers.annotating && !selecting) {
      if (layers.options) {
        if (api.tool === "shape")
          return layers.shapeStyle ? "options-shape-style" : "options-shape";
        return `options-${api.tool}`;
      }
      return "tools";
    }
    return selecting ? "selection" : "reading";
  });

  const revealed = $derived(
    !pdfChromePrefs.dockHidden || layerId !== "reading",
  );
  function groupOf(type: ChromeShapeType): ShapeGroup {
    return type === "arrow" || type === "line" ? "stroke" : "box";
  }

  function toolMark(tool: "text" | "pen" | "highlight" | "shape"): string {
    if (tool === "shape")
      return (api.styleOf(groupOf(api.shapeType)) as StyleOf["box"]).stroke;
    return (api.styleOf(tool) as TextStyle).color;
  }

  let width = $state(0);
  let current: HTMLElement | null = null;

  function measure(node: HTMLElement) {
    current = node;
    const read = () => {
      if (current === node) width = node.offsetWidth;
    };
    read();
    const observer = new ResizeObserver(read);
    observer.observe(node);
    return {
      destroy() {
        observer.disconnect();
        if (current === node) current = null;
      },
    };
  }

  function toggleTool(tool: "text" | "pen" | "highlight" | "shape") {
    if (api.tool === tool) layers.openOptions();
    else {
      layers.clearOptions();
      api.arm(tool);
    }
  }

  function enterAnnotate() {
    layers.enter();
    const last = pdfChromePrefs.lastTool;
    if (last) api.arm(last);
  }

  function done() {
    layers.leave();
    api.arm("none");
  }

  function back() {
    if (layers.back()) return;
    if (layerId === "selection") api.selection.deselect();
    else done();
  }

  function setColour(hex: string | null, final = true) {
    const slot = layers.colour;
    if (api.styleKind === "text" || api.styleKind === "pen") {
      if (hex) api.applyStyle({ color: hex }, final);
    } else if (api.styleKind === "highlight") {
      if (hex) api.applyStyle({ color: hex }, final);
    } else if (slot === "fill") api.applyStyle({ fill: hex }, final);
    else if (hex) api.applyStyle({ stroke: hex }, final);
  }

  function currentColour(): string | null {
    const style = api.shownStyle;
    const kind = api.styleKind;
    if (kind === "text" || kind === "pen" || kind === "highlight")
      return (style as TextStyle).color ?? null;
    const shape = style as StyleOf["box"];
    return layers.colour === "fill" ? shape.fill : shape.stroke;
  }

  let colourBefore: string | null = null;

  function pickPreset(hex: string | null) {
    setColour(hex);
    layers.closeColour();
  }

  function beginPicker() {
    colourBefore = currentColour();
    layers.openPicker();
  }

  function cancelPicker() {
    setColour(colourBefore);
    layers.closePicker();
  }

  function finishPicker() {
    api.commitStyle();
    layers.closeColour();
  }

  useLayer(
    "readerTop",
    () => layers.picker,
    () => cancelPicker(),
  );
  useLayer(
    "readerTop",
    () => layers.colour !== null,
    () => layers.closeColour(),
  );
  useLayer(
    "readerTop",
    () => layers.arrowHead || layers.shapeStyle,
    () => layers.back(),
  );
  useLayer(
    "readerTop",
    () => layers.options,
    () => layers.back(),
  );
  useLayer(
    "readerTop",
    () => layers.annotating,
    () => done(),
  );
  useLayer(
    "readerBase",
    () => api.selection.kind !== null,
    () => api.selection.deselect(),
  );

  const statusClearance = $derived(
    api.status === "failed" || api.status === "stale"
      ? 48
      : api.status === "idle"
        ? 0
        : 28,
  );

  $effect(() => {
    const root = document.documentElement.style;
    root.setProperty(
      "--shell-stack-bottom",
      `calc(var(--app-safe-area-bottom, 0px) + ${68 + statusClearance}px)`,
    );
    return () => root.removeProperty("--shell-stack-bottom");
  });

  const lift = $derived(keyboardInset.height);
  let dockElement = $state<HTMLElement>();

  $effect(() => {
    if (!layers.picker) return;
    void tick().then(() =>
      dockElement
        ?.querySelector<HTMLElement>("[data-colour-picker] [role=slider]")
        ?.focus({ preventScroll: true }),
    );
  });
</script>

{#snippet back_button(label = "Back")}
  <ToolButton icon={arrowLeft} {label} onclick={back} />
{/snippet}

{#snippet undo_button()}
  <ToolButton
    icon={undo}
    label="Undo"
    disabled={api.loading || api.readOnly || api.busy || !api.canUndo}
    onclick={() => api.step("undo")}
    keepFocus={api.tool === "pen"}
  />
{/snippet}

{#snippet redo_button()}
  <ToolButton
    icon={redo}
    label="Redo"
    disabled={api.loading || api.readOnly || api.busy || !api.canRedo}
    onclick={() => api.step("redo")}
    keepFocus={api.tool === "pen"}
  />
{/snippet}

{#snippet swatch_row(
  presets: readonly { id: string; label: string; hex: string }[],
  selected: string | null,
  pick: (hex: string | null) => void,
  clear: boolean,
)}
  {#if clear}
    <button
      type="button"
      class="preset"
      class:on={selected === null}
      aria-label="No fill"
      aria-pressed={selected === null}
      onclick={() => pick(null)}
    >
      <span class="chip none"></span>
    </button>
  {/if}
  {#each presets as preset (preset.id)}
    <button
      type="button"
      class="preset"
      class:on={selected?.toLowerCase() === preset.hex}
      aria-label={preset.label}
      aria-pressed={selected?.toLowerCase() === preset.hex}
      onclick={() => pick(preset.hex)}
    >
      <span class="chip" style:background={preset.hex}></span>
    </button>
  {/each}
  <button
    type="button"
    class="preset"
    aria-label="Pick a colour"
    data-colour-choice="picker"
    onclick={beginPicker}
  >
    <span class="chip wheel"></span>
  </button>
{/snippet}

<svelte:window bind:innerWidth={viewportWidth} />

{#if revealed}
  <div
    bind:this={dockElement}
    class="dock"
    data-shape-ui
    data-pdf-chrome="dock"
    data-layer={layerId}
    data-tool={api.tool}
    data-can-undo={api.canUndo && !api.loading && !api.readOnly && !api.busy}
    data-can-redo={api.canRedo && !api.loading && !api.readOnly && !api.busy}
    style:--lift="{lift}px"
    style:width={width ? `${width + 2}px` : undefined}
    role="toolbar"
    aria-label="PDF controls"
  >
    {#key layerId}
      <div
        class="layer"
        use:measure
        in:fade={{ duration: FADE_IN, delay: FADE_OUT }}
        out:fade={{ duration: FADE_OUT }}
      >
        {#if layerId === "reading"}
          {#if api.hasBack}
            <a
              class="back-link"
              href={api.backHref}
              data-back-control
              aria-label="Back"
              onclick={api.onBack}
            >
              <Icon icon={arrowLeft} class="size-5" />
            </a>
          {/if}
          <ToolButton
            text={api.pages ? `${api.page} / ${api.pages}` : "–"}
            label={`Page ${api.page} of ${api.pages}. Open pages`}
            expanded={api.pagesOpen}
            disabled={api.loading || api.pages === 0}
            onclick={api.openPages}
          />
          <ToolButton
            icon={annotate}
            label="Annotate"
            disabled={api.loading || api.readOnly}
            onclick={enterAnnotate}
          />
          {#if api.hasPin}
            <ToolButton
              icon={bookmark}
              label={api.pinned ? "Unpin" : "Pin"}
              pressed={api.pinned}
              pin
              disabled={api.pinning}
              onclick={api.onPin}
            />
          {/if}
          {#if !api.hasInfo}
            {#if api.hasAnnotations || api.version === "original"}
              <ToolButton
                icon={eye}
                label={api.version === "original"
                  ? "Showing the original. Show annotations"
                  : "Show the original"}
                pressed={api.version === "original"}
                disabled={api.loading || api.versionLocked}
                onclick={() =>
                  api.showVersion(
                    api.version === "original" ? "annotated" : "original",
                  )}
              />
            {/if}
            <ToolButton
              icon={download}
              label={api.exportLabel}
              disabled={api.loading || api.exportDisabled}
              onclick={api.openExport}
            />
          {/if}
          {#if api.hasInfo}
            <ToolButton
              icon={info}
              label="Memory info"
              expanded={api.infoOpen}
              onclick={api.onInfo}
            />
          {/if}
          <ToolButton
            icon={chevronDown}
            label="Hide controls"
            onclick={() => pdfChromePrefs.setDockHidden(true)}
          />
        {:else if layerId === "arrow-head"}
          {@render back_button()}
          <ArrowHeadFields
            shape={api.shownStyle as StyleOf["stroke"]}
            onChange={api.applyStyle}
            onCommit={api.commitStyle}
          />
          {@render undo_button()}
        {:else if layerId === "selection"}
          {@render back_button("Deselect")}
          <StyleFields
            kind={api.styleKind}
            style={api.shownStyle}
            head={api.arrowStyle}
            onHead={layers.openArrowHead}
            disabled={api.busy || api.readOnly}
            onChange={api.applyStyle}
            onCommit={api.commitStyle}
            onColour={layers.openColour}
          />
          <ToolButton
            icon={trash}
            label="Delete"
            disabled={api.busy || api.readOnly}
            onclick={api.selection.delete}
          />
          {#if !(api.styleKind === "box" && viewportWidth < BOX_SELECTION_UNDO_MIN)}
            {@render undo_button()}
          {/if}
        {:else if layerId === "tools"}
          <ToolButton icon={check} label="Done" onclick={done} />
          <ToolButton
            icon={annotateText}
            label="Text"
            pressed={api.tool === "text"}
            mark={api.tool === "text" ? toolMark("text") : null}
            disabled={api.busy}
            onclick={() => toggleTool("text")}
          />
          <ToolButton
            icon={annotatePen}
            label="Draw"
            pressed={api.tool === "pen"}
            mark={api.tool === "pen" ? toolMark("pen") : null}
            disabled={api.busy}
            onclick={() => toggleTool("pen")}
          />
          <ToolButton
            icon={annotateHighlight}
            label="Highlight"
            pressed={api.tool === "highlight"}
            mark={api.tool === "highlight" ? toolMark("highlight") : null}
            disabled={api.busy}
            onclick={() => toggleTool("highlight")}
          />
          <ToolButton
            icon={shapeIcons[api.shapeType]}
            label="Shapes"
            pressed={api.tool === "shape"}
            mark={api.tool === "shape" ? toolMark("shape") : null}
            disabled={api.busy}
            onclick={() => toggleTool("shape")}
          />
          {@render undo_button()}
          {@render redo_button()}
        {:else if layerId === "options-text" || layerId === "options-pen"}
          {@render back_button()}
          <StyleFields
            kind={api.styleKind}
            style={api.shownStyle}
            head={api.arrowStyle}
            onHead={layers.openArrowHead}
            disabled={api.busy}
            onChange={api.applyStyle}
            onCommit={api.commitStyle}
            onColour={layers.openColour}
          />
          {@render undo_button()}
        {:else if layerId === "options-highlight"}
          {@render back_button()}
          {@render swatch_row(
            DOCK_HIGHLIGHTS,
            (api.shownStyle as StyleOf["highlight"]).color,
            hex => hex && api.applyStyle({ color: hex }),
            false,
          )}
          {@render undo_button()}
        {:else if layerId === "options-shape"}
          {@render back_button()}
          {#each shapeTypes as type (type)}
            <ToolButton
              icon={shapeIcons[type]}
              label={shapeLabels[type]}
              pressed={api.shapeType === type}
              onclick={() => api.setShapeType(type)}
            />
          {/each}
          <button
            type="button"
            class="preset"
            aria-label="Shape style"
            data-shape-style
            onclick={layers.openShapeStyle}
          >
            <span
              class="chip"
              style:background={(api.shownStyle as StyleOf["box"]).fill ??
                "transparent"}
              style:border-color={(api.shownStyle as StyleOf["box"]).stroke}
              style:border-width="3px"
            ></span>
          </button>
          {@render undo_button()}
        {:else if layerId === "options-shape-style"}
          {@render back_button()}
          <StyleFields
            kind={api.styleKind}
            style={api.shownStyle}
            head={api.arrowStyle}
            onHead={layers.openArrowHead}
            disabled={api.busy}
            onChange={api.applyStyle}
            onCommit={api.commitStyle}
            onColour={layers.openColour}
          />
          {@render undo_button()}
        {:else if layerId.startsWith("colour-")}
          {@render back_button()}
          {@render swatch_row(
            layers.colour === "fill"
              ? DOCK_FILLS
              : api.styleKind === "highlight"
                ? DOCK_HIGHLIGHTS
                : COLOUR_PRESETS,
            currentColour(),
            pickPreset,
            layers.colour === "fill",
          )}
        {/if}
      </div>
    {/key}

    {#if layers.picker}
      <div class="sheet" data-colour-sheet>
        <ColourPicker
          value={currentColour() ?? "#f0a64e"}
          kind="highlight"
          onApply={hex => setColour(hex, false)}
          onDone={finishPicker}
          onCancel={() => {
            cancelPicker();
            layers.closeColour();
          }}
        />
      </div>
    {/if}
  </div>
{:else}
  <button
    type="button"
    class="chip-return"
    data-shape-ui
    data-pdf-chrome="chip"
    aria-label={`Show controls. Page ${api.page} of ${api.pages}`}
    onclick={() => pdfChromePrefs.setDockHidden(false)}
  >
    <span class="now">{api.page}</span>
    <span class="of">/ {api.pages}</span>
  </button>
{/if}

<div class="dock-status" data-shape-ui style:--lift="{lift}px">
  <ChromeStatus status={api.status} onRetry={api.retry} onReopen={api.reopen} />
</div>

<style>
  .dock-status {
    position: absolute;
    z-index: 29;
    right: max(12px, var(--app-safe-area-right, 0px));
    bottom: calc(var(--app-safe-area-bottom, 0px) + 66px);
    transform: translateY(
      calc(max(0px, var(--lift, 0px) - var(--app-safe-area-bottom, 0px)) * -1)
    );
    transition: transform 260ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .dock {
    --ease: cubic-bezier(0.2, 0.8, 0.2, 1);
    --target: 44px;
    position: absolute;
    z-index: 30;
    left: 50%;
    bottom: calc(var(--app-safe-area-bottom, 0px) + 8px);
    box-sizing: border-box;
    height: 52px;
    max-width: calc(100% - 8px);
    border: 1px solid var(--nk-hairline);
    border-radius: 26px;
    background-color: #0b0f16;
    background-image: linear-gradient(var(--nk-surface), var(--nk-surface));
    box-shadow: 0 14px 32px -10px rgb(0 0 0 / 0.85);
    transform: translate(
      -50%,
      calc(max(0px, var(--lift, 0px) - var(--app-safe-area-bottom, 0px)) * -1)
    );
    transition:
      width 200ms var(--ease),
      transform 260ms var(--ease);
    touch-action: manipulation;
    color: rgb(255 255 255 / 0.85);
  }

  .layer {
    position: absolute;
    top: 0;
    left: 0;
    display: flex;
    align-items: center;
    width: max-content;
    height: 100%;
    padding: 0 1px;
  }

  .back-link {
    display: grid;
    flex: none;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 9999px;
    color: rgb(255 255 255 / 0.85);
  }

  .back-link:active {
    background: rgb(255 255 255 / 0.12);
  }

  .back-link:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .preset {
    display: grid;
    flex: none;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 9999px;
    -webkit-tap-highlight-color: transparent;
  }

  .preset:active {
    background: rgb(255 255 255 / 0.1);
  }

  .preset:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .chip {
    display: block;
    width: 26px;
    height: 26px;
    border: 1px solid rgb(255 255 255 / 0.3);
    border-radius: 9999px;
  }

  .preset.on .chip {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  .chip.none {
    background: linear-gradient(
      135deg,
      transparent calc(50% - 1px),
      rgb(255 255 255 / 0.55) calc(50% - 1px) calc(50% + 1px),
      transparent calc(50% + 1px)
    );
  }

  .chip.wheel {
    background: conic-gradient(#f66, #fd6, #6f6, #6ff, #66f, #f6f, #f66);
  }

  .sheet {
    position: absolute;
    bottom: calc(100% + 10px);
    left: 50%;
    z-index: 2;
    width: min(21rem, calc(100vw - 16px));
    border: 1px solid var(--nk-hairline);
    border-radius: 18px;
    background: #0b0f16;
    box-shadow: 0 14px 32px -10px rgb(0 0 0 / 0.85);
    max-height: calc(100dvh - var(--app-safe-area-bottom, 0px) - 96px);
    overflow-y: auto;
    transform: translateX(-50%);
  }

  .sheet :global(.square) {
    height: min(9.5rem, 26vh);
  }

  .chip-return {
    position: absolute;
    z-index: 30;
    right: max(12px, var(--app-safe-area-right, 0px));
    bottom: calc(var(--app-safe-area-bottom, 0px) + 8px);
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 44px;
    height: 44px;
    padding: 0 14px;
    border: 1px solid var(--nk-hairline);
    border-radius: 22px;
    background: rgb(14 19 27 / 0.82);
    color: rgb(255 255 255 / 0.62);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
    -webkit-tap-highlight-color: transparent;
  }

  .chip-return .now {
    color: rgb(255 255 255 / 0.9);
  }

  .chip-return:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .dock {
      transition: none;
    }
  }
</style>
