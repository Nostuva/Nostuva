<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { untrack } from "svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { overlayTitlebar } from "$lib/utils/titlebar";
  import { shellUi } from "$lib/components/Shell/panelState.svelte";
  import {
    trackFullscreen,
    windowChrome,
  } from "$lib/runes/windowChrome.svelte";
  import ToolButton from "./ToolButton.svelte";
  import StyleFields from "./StyleFields.svelte";
  import ChromeStatus from "./ChromeStatus.svelte";
  import ArrowHeadFields from "./ArrowHeadFields.svelte";
  import RowPopover from "./RowPopover.svelte";
  import { planRow, type OptionsKind } from "$lib/pdf/rowPlan";
  import type { ShapeGroup, StyleOf } from "$lib/pdf/styleModel";
  import {
    annotateHighlight,
    annotatePen,
    annotateText,
    arrowLeft,
    bookmark,
    check,
    close,
    download,
    eye,
    info,
    moreHorizontal,
    plus,
    redo,
    shapeArrow,
    shapeEllipse,
    shapeLine,
    shapeRect,
    trash,
    undo,
  } from "$icons";
  import type { ChromeShapeType, PdfChromeApi } from "./types";

  let { api }: { api: PdfChromeApi } = $props();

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

  useLayer(
    "readerTop",
    () => api.selection.kind !== null,
    () => api.selection.deselect(),
  );
  useLayer(
    "readerBase",
    () => api.tool !== "none",
    () => api.arm("none"),
  );

  $effect(() => {
    if (!overlayTitlebar) return;
    untrack(() => (shellUi.titleRows += 1));
    const stopTracking = trackFullscreen();
    return () => {
      stopTracking();
      untrack(() => (shellUi.titleRows -= 1));
    };
  });

  const lightsInset = $derived(
    overlayTitlebar && !windowChrome.fullscreen ? 70 : 0,
  );

  let width = $state(1280);
  let row = $state<HTMLElement>();

  $effect(() => {
    if (!row) return;
    const node = row;
    const read = () => (width = node.offsetWidth);
    read();
    const observer = new ResizeObserver(read);
    observer.observe(node);
    return () => observer.disconnect();
  });

  const optionsKind = $derived<OptionsKind>(
    api.tool === "none" && !api.selection.kind
      ? "none"
      : api.styleKind === "text" ||
          api.styleKind === "pen" ||
          api.styleKind === "highlight" ||
          api.styleKind === "box" ||
          api.styleKind === "stroke"
        ? api.styleKind
        : "none",
  );
  const selectionActions = $derived(api.selection.kind !== null);
  const wantsChips = $derived(api.tool === "shape");
  const showVersion = $derived(
    api.hasAnnotations || api.version === "original",
  );
  const plan = $derived(
    planRow({
      width: width - lightsInset,
      options: optionsKind,
      typeChips: wantsChips,
      selectionActions,
      hasBack: api.hasBack,
      hasPin: api.hasPin,
      hasInfo: api.hasInfo,
      hasVersion: showVersion,
    }),
  );

  const typeChips = $derived(
    wantsChips &&
      plan.fold === "none" &&
      (!selectionActions || plan.chipsWithSelection),
  );

  type PopoverName = "shape" | "style" | "head" | "more";
  let openName = $state<PopoverName | null>(null);
  const popover = $derived.by<PopoverName | null>(() => {
    if (openName === "more") return plan.more !== "none" ? "more" : null;
    if (optionsKind === "none") return null;
    if (openName === "style") return plan.fold === "style" ? "style" : null;
    if (openName === "shape")
      return wantsChips && plan.fold === "chips" ? "shape" : null;
    if (openName === "head")
      return api.arrowStyle && plan.fold !== "style" ? "head" : null;
    return null;
  });
  $effect(() => {
    if (openName !== null && popover === null) openName = null;
  });

  function togglePopover(name: PopoverName) {
    openName = openName === name ? null : name;
  }

  const disabled = $derived(api.loading || api.readOnly || api.busy);

  function mark(tool: "text" | "pen" | "highlight" | "shape"): string {
    if (tool === "shape") {
      const group: ShapeGroup =
        api.shapeType === "arrow" || api.shapeType === "line"
          ? "stroke"
          : "box";
      return (api.styleOf(group) as StyleOf["box"]).stroke;
    }
    return (api.styleOf(tool) as StyleOf["text"]).color;
  }

  function toggle(tool: "text" | "pen" | "highlight" | "shape") {
    api.arm(api.tool === tool ? "none" : tool);
  }

  function leaveOptions() {
    if (api.tool !== "none") api.arm("none");
    else api.selection.deselect();
  }

  function pageInput(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const next = parseInt(input.value, 10);
    if (Number.isNaN(next) || next < 1 || next > api.pages) {
      input.value = String(api.page);
      return;
    }
    api.goToPage(next);
  }
</script>

{#snippet history()}
  <div class="group">
    <ToolButton
      icon={undo}
      label="Undo"
      disabled={api.loading || api.readOnly || api.busy || !api.canUndo}
      onclick={() => api.step("undo")}
      keepFocus={api.tool === "pen"}
    />
    <ToolButton
      icon={redo}
      label="Redo"
      disabled={api.loading || api.readOnly || api.busy || !api.canRedo}
      onclick={() => api.step("redo")}
      keepFocus={api.tool === "pen"}
    />
  </div>
{/snippet}

{#snippet shapeChips(closeAfter = false)}
  {#each shapeTypes as type (type)}
    <ToolButton
      icon={shapeIcons[type]}
      label={shapeLabels[type]}
      pressed={api.shapeType === type}
      onclick={() => {
        api.setShapeType(type);
        if (closeAfter) openName = null;
      }}
    />
  {/each}
{/snippet}

{#snippet options()}
  <div class="group options" data-row-options>
    {#if plan.fold === "style"}
      <ToolButton
        text="Style"
        label="Style"
        anchor="style"
        expanded={popover === "style"}
        disabled={api.busy || api.readOnly}
        onclick={() => togglePopover("style")}
      />
    {:else}
      {#if typeChips}
        {@render shapeChips()}
      {:else if wantsChips && plan.fold === "chips"}
        <ToolButton
          icon={shapeIcons[api.shapeType]}
          label="Shape type"
          anchor="shape"
          menu
          expanded={popover === "shape"}
          onclick={() => togglePopover("shape")}
        />
      {/if}
      <StyleFields
        kind={api.styleKind}
        style={api.shownStyle}
        head={api.arrowStyle}
        headOpen={popover === "head"}
        disabled={api.busy || api.readOnly}
        inline
        onHead={() => togglePopover("head")}
        onChange={api.applyStyle}
        onCommit={api.commitStyle}
      />
    {/if}
    {#if selectionActions}
      {#if plan.more !== "all"}
        <ToolButton
          icon={close}
          label="Deselect"
          onclick={api.selection.deselect}
        />
      {/if}
      <ToolButton
        icon={trash}
        label="Delete"
        disabled={api.busy || api.readOnly}
        onclick={api.selection.delete}
      />
    {/if}
  </div>
{/snippet}

{#snippet tools()}
  <div class="group tools" role="group" aria-label="Annotation tools">
    <ToolButton
      icon={annotateText}
      label="Text"
      pressed={api.tool === "text"}
      mark={api.tool === "text" ? mark("text") : null}
      {disabled}
      onclick={() => toggle("text")}
    />
    <ToolButton
      icon={annotatePen}
      label="Draw"
      pressed={api.tool === "pen"}
      mark={api.tool === "pen" ? mark("pen") : null}
      {disabled}
      onclick={() => toggle("pen")}
    />
    <ToolButton
      icon={annotateHighlight}
      label="Highlight"
      pressed={api.tool === "highlight"}
      mark={api.tool === "highlight" ? mark("highlight") : null}
      {disabled}
      onclick={() => toggle("highlight")}
    />
    <ToolButton
      icon={shapeIcons[api.shapeType]}
      label="Shapes"
      pressed={api.tool === "shape"}
      mark={api.tool === "shape" ? mark("shape") : null}
      {disabled}
      onclick={() => toggle("shape")}
    />
  </div>
{/snippet}

{#snippet version()}
  {#if showVersion && plan.more !== "all"}
    {#if plan.version === "segmented"}
      <div class="group version" role="group" aria-label="PDF version">
        <button
          type="button"
          class="segment"
          aria-pressed={api.version === "annotated"}
          disabled={api.loading || api.versionLocked}
          onclick={() => api.showVersion("annotated")}>Annotated</button
        >
        <button
          type="button"
          class="segment"
          aria-pressed={api.version === "original"}
          disabled={api.loading || api.versionLocked}
          onclick={() => api.showVersion("original")}>Original</button
        >
      </div>
    {:else}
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
  {/if}
{/snippet}

{#snippet menuItem(
  icon: string,
  label: string,
  text: string,
  run: () => void,
  options: { pressed?: boolean; pin?: boolean; disabled?: boolean } = {},
)}
  <button
    type="button"
    class="menu-item"
    class:pin={options.pin}
    aria-label={label}
    aria-pressed={options.pressed}
    disabled={options.disabled}
    onclick={() => {
      openName = null;
      run();
    }}
  >
    <Icon {icon} class="size-5" />
    <span>{text}</span>
  </button>
{/snippet}

{#snippet ending()}
  {#if plan.more !== "none"}
    <ToolButton
      icon={moreHorizontal}
      label="More"
      anchor="more"
      expanded={popover === "more"}
      onclick={() => togglePopover("more")}
    />
  {:else}
    <ToolButton
      icon={download}
      label={api.exportLabel}
      disabled={api.loading || api.exportDisabled}
      onclick={api.openExport}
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
    {#if api.hasInfo}
      <ToolButton
        icon={info}
        label="Memory info"
        expanded={api.infoOpen}
        onclick={api.onInfo}
      />
    {/if}
  {/if}
{/snippet}

<div
  class="row-wrap"
  data-shape-ui
  data-pdf-chrome="row"
  data-tool={api.tool}
  data-can-undo={api.canUndo && !api.loading && !api.readOnly && !api.busy}
  data-can-redo={api.canRedo && !api.loading && !api.readOnly && !api.busy}
>
  <div
    class="row"
    class:mac={overlayTitlebar && !windowChrome.fullscreen}
    data-tauri-drag-region={overlayTitlebar ? "" : undefined}
    class:anchored={plan.anchored}
    bind:this={row}
    role="toolbar"
    aria-label="PDF controls"
  >
    {#if plan.options === "whole"}
      <ToolButton
        icon={arrowLeft}
        label="Back to tools"
        onclick={leaveOptions}
      />
      {@render options()}
      {@render history()}
    {:else}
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
      <div
        class="group page"
        style:width={plan.page === "field" ? "116px" : "64px"}
      >
        {#if plan.page === "field"}
          <input
            type="number"
            min="1"
            max={api.pages}
            class="page-input"
            aria-label="Page"
            value={api.page}
            disabled={api.loading}
            onchange={pageInput}
          />
          <button
            type="button"
            class="of pages-button"
            aria-label={`Page ${api.page} of ${api.pages}. Open pages`}
            aria-expanded={api.pagesOpen}
            title="Open pages"
            disabled={api.loading || api.pages === 0}
            onclick={api.openPages}>/ {api.pages}</button
          >
        {:else}
          <ToolButton
            text={api.pages ? `${api.page} / ${api.pages}` : "–"}
            label={`Page ${api.page} of ${api.pages}. Open pages`}
            expanded={api.pagesOpen}
            disabled={api.loading || api.pages === 0}
            onclick={api.openPages}
          />
        {/if}
      </div>
      <div class="group zoom">
        {#if plan.zoom === "full"}
          <ToolButton
            text="−"
            label="Zoom out"
            disabled={api.loading}
            onclick={api.zoomOut}
          />
        {/if}
        <button
          type="button"
          class="percent"
          aria-label="Fit page to width"
          title="Fit page to width (0)"
          disabled={api.loading || !api.zoomed}
          onclick={api.zoomFit}
        >
          {api.zoomed ? `${api.zoomPercent}%` : "Fit"}
        </button>
        {#if plan.zoom === "full"}
          <ToolButton
            icon={plus}
            label="Zoom in"
            disabled={api.loading}
            onclick={api.zoomIn}
          />
        {/if}
      </div>
      {#if plan.anchored}
        {@render tools()}
        <div class="slot" data-row-slot>
          {#if optionsKind !== "none"}
            {@render options()}
          {:else}
            <span
              class="title"
              title={api.title}
              data-tauri-drag-region={overlayTitlebar ? "" : undefined}
              >{api.title}</span
            >
          {/if}
        </div>
        <div class="group end" data-row-end>
          {@render version()}
          {@render history()}
          {@render ending()}
        </div>
      {:else}
        {#if plan.options === "swapped" && optionsKind !== "none"}
          <div class="group">
            <ToolButton
              icon={arrowLeft}
              label="Back to tools"
              onclick={leaveOptions}
            />
            {@render options()}
          </div>
        {:else}
          {@render tools()}
          {#if plan.options === "inline" && optionsKind !== "none"}
            {@render options()}
          {/if}
        {/if}
        {@render history()}
        {@render version()}
        {@render ending()}
      {/if}
    {/if}
  </div>

  {#if popover}
    <RowPopover
      label={popover === "head"
        ? "Arrowhead dimensions"
        : popover === "shape"
          ? "Shape type"
          : popover === "more"
            ? "More"
            : "Style"}
      anchor={popover}
      list={popover === "more"}
      onClose={() => (openName = null)}
    >
      {#if popover === "more"}
        {#if showVersion && plan.more === "all"}
          {@render menuItem(
            eye,
            api.version === "original"
              ? "Showing the original. Show annotations"
              : "Show the original",
            api.version === "original"
              ? "Show annotations"
              : "Show the original",
            () =>
              api.showVersion(
                api.version === "original" ? "annotated" : "original",
              ),
            {
              pressed: api.version === "original",
              disabled: api.loading || api.versionLocked,
            },
          )}
        {/if}
        {@render menuItem(
          download,
          api.exportLabel,
          api.exportLabel,
          api.openExport,
          { disabled: api.loading || api.exportDisabled },
        )}
        {#if api.hasPin}
          {@render menuItem(
            bookmark,
            api.pinned ? "Unpin" : "Pin",
            api.pinned ? "Unpin" : "Pin",
            api.onPin,
            { pressed: api.pinned, pin: true, disabled: api.pinning },
          )}
        {/if}
        {#if api.hasInfo}
          {@render menuItem(info, "Memory info", "Memory info", api.onInfo, {
            pressed: api.infoOpen,
          })}
        {/if}
      {:else if popover === "head"}
        <ArrowHeadFields
          shape={api.shownStyle as StyleOf["stroke"]}
          onChange={api.applyStyle}
          onCommit={api.commitStyle}
        />
      {:else}
        {#if wantsChips}{@render shapeChips(popover === "shape")}{/if}
        {#if popover === "style"}
          <StyleFields
            kind={api.styleKind}
            style={api.shownStyle}
            head={api.arrowStyle}
            disabled={api.busy || api.readOnly}
            inline
            onChange={api.applyStyle}
            onCommit={api.commitStyle}
          />
          {#if selectionActions && plan.more === "all"}
            <ToolButton
              icon={close}
              label="Deselect"
              onclick={() => {
                openName = null;
                api.selection.deselect();
              }}
            />
          {/if}
        {/if}
      {/if}
    </RowPopover>
  {/if}

  <div class="status">
    <ChromeStatus
      status={api.status}
      onRetry={api.retry}
      onReopen={api.reopen}
    />
  </div>
</div>

<style>
  .row-wrap {
    position: relative;
    z-index: 30;
    flex: none;
  }

  .row {
    --target: 36px;
    display: flex;
    align-items: center;
    flex-wrap: nowrap;
    gap: 4px;
    box-sizing: border-box;
    width: 100%;
    height: var(--pdf-row-height);
    padding: 0 12px;
    overflow: hidden;
    color: rgb(255 255 255 / 0.85);
    font-size: 0.8125rem;
  }

  .row.mac {
    padding-left: 82px;
  }

  .group {
    display: flex;
    flex: none;
    align-items: center;
  }

  .slot {
    display: flex;
    flex: 1 1 0;
    align-items: center;
    min-width: 0;
    container-type: inline-size;
  }

  @container (max-width: 95px) {
    .title {
      display: none;
    }
  }

  .group.end {
    gap: 4px;
  }

  .title {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    color: rgb(255 255 255 / 0.62);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .back-link {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 9999px;
    color: rgb(255 255 255 / 0.85);
  }

  .back-link:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  @media (hover: hover) {
    .back-link:hover {
      background: rgb(255 255 255 / 0.08);
    }
  }

  .page {
    gap: 4px;
  }

  .page-input {
    width: 44px;
    height: 32px;
    border-radius: 8px;
    background: rgb(255 255 255 / 0.06);
    color: rgb(255 255 255 / 0.92);
    text-align: center;
    font-variant-numeric: tabular-nums;
    appearance: textfield;
  }

  .page-input::-webkit-inner-spin-button,
  .page-input::-webkit-outer-spin-button {
    appearance: none;
  }

  .page-input:focus-visible {
    outline: 2px solid var(--nk-cyan);
  }

  .of {
    color: rgb(255 255 255 / 0.5);
    font-variant-numeric: tabular-nums;
  }

  .pages-button {
    height: 32px;
    padding: 0 8px;
    border-radius: 8px;
  }

  .pages-button[aria-expanded="true"] {
    background: rgb(127 208 240 / 0.16);
    color: var(--nk-cyan-soft);
  }

  .pages-button:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  @media (hover: hover) {
    .pages-button:hover:not(:disabled):not([aria-expanded="true"]) {
      background: rgb(255 255 255 / 0.08);
      color: rgb(255 255 255 / 0.85);
    }
  }

  .percent {
    min-width: 60px;
    height: 36px;
    border-radius: 9999px;
    color: rgb(255 255 255 / 0.7);
    font-variant-numeric: tabular-nums;
  }

  .percent:disabled {
    color: rgb(255 255 255 / 0.5);
  }

  .percent:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .options {
    gap: 4px;
  }

  .version {
    width: 164px;
    gap: 2px;
    padding: 2px;
    border-radius: 9999px;
    background: rgb(255 255 255 / 0.05);
  }

  .segment {
    flex: 1;
    height: 30px;
    padding: 0 10px;
    border-radius: 9999px;
    color: rgb(255 255 255 / 0.55);
    font-size: 0.75rem;
  }

  .segment[aria-pressed="true"] {
    background: rgb(127 208 240 / 0.16);
    color: var(--nk-cyan-soft);
  }

  .segment:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .segment:disabled {
    opacity: 0.4;
  }

  .menu-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 40px;
    padding: 0 12px 0 10px;
    border-radius: 12px;
    color: rgb(255 255 255 / 0.85);
    text-align: left;
    white-space: nowrap;
  }

  .menu-item[aria-pressed="true"] {
    background: rgb(127 208 240 / 0.16);
    color: var(--nk-cyan-soft);
  }

  .menu-item.pin[aria-pressed="true"] {
    background: none;
    color: var(--nk-amber);
  }

  .menu-item:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .menu-item:disabled {
    opacity: 0.35;
  }

  @media (hover: hover) {
    .menu-item:hover:not(:disabled):not([aria-pressed="true"]) {
      background: rgb(255 255 255 / 0.08);
    }
  }

  .status {
    position: absolute;
    top: 100%;
    right: 16px;
    display: flex;
    align-items: center;
    min-height: 28px;
  }
</style>
