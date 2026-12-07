<script lang="ts">
  import type { Snippet } from "svelte";
  import {
    advanceScrub,
    arrowStep,
    clampNumber,
    COARSE_FACTOR,
    committedValue,
    distanceFromBand,
    FINE_FACTOR,
    formatNumber,
    liveValue,
    roundTo,
    scrubZones,
    zoneIndexFor,
    type NumberLimits,
  } from "./numberEntry";

  interface Props {
    label: string;
    unit: string;
    value: number | null;
    limits: NumberLimits;
    decimals?: number;
    step?: number;
    width?: number;
    placeholder?: string;
    allowEmpty?: boolean;
    emptyAt?: number;
    live?: boolean;
    onPreview?: (value: number | null) => void;
    compact?: boolean;
    caption?: Snippet;
    action?: string;
    onChange: (value: number | null) => void;
    onEnter?: () => void;
    onFinish?: () => void;
  }

  let {
    label,
    unit,
    value,
    limits,
    decimals = 0,
    step = 1,
    width = 4,
    placeholder = "",
    allowEmpty = false,
    emptyAt,
    live = true,
    onPreview,
    compact = false,
    caption,
    action,
    onChange,
    onEnter,
    onFinish,
  }: Props = $props();

  const MOUSE_SLOP_PX = 3;
  const TOUCH_SLOP_PX = 6;
  const BUBBLE_GAP_PX = 10;

  interface Press {
    pointerId: number;
    touch: boolean;
    startX: number;
    startY: number;
    lastX: number;
    startValue: number | null;
    exact: number;
    lastEmitted: number;
    scrubbing: boolean;
    cancelled: boolean;
  }

  let entry = $state<HTMLElement>();
  let input = $state<HTMLInputElement>();
  let bubble = $state<HTMLElement>();
  let draft = $state<string | null>(null);
  let scrubbing = $state(false);
  let previewed = $state<number | null>(null);
  let zoneLabel = $state("");
  let entryValue: number | null = null;
  let press: Press | null = null;
  let swallowClick = false;
  let previewBase: number | null = null;
  let pending: number | null = null;

  const shownValue = $derived(previewed ?? value);
  const shown = $derived(
    draft ?? (shownValue === null ? "" : formatNumber(shownValue, decimals)),
  );
  const zones = $derived(scrubZones(limits, decimals, step));
  const restingValue = $derived(value ?? emptyAt ?? limits.min);

  function onInput(event: Event) {
    draft = (event.currentTarget as HTMLInputElement).value;
    if (!live) return;
    const next = liveValue(draft, limits, decimals);
    if (next !== null) onChange(next);
  }

  function setPreviewed(next: number | null) {
    pending = next;
    previewed = next;
  }

  function settlePreview() {
    if (pending === null) return;
    const settled = pending;
    setPreviewed(null);
    onPreview?.(null);
    if (settled !== previewBase) onChange(settled);
  }

  export function settle() {
    settlePreview();
  }

  function showPreview(next: number) {
    if (pending === null) previewBase = value;
    setPreviewed(next);
    onPreview?.(next);
  }

  function dropPreview() {
    if (pending === null) return;
    setPreviewed(null);
    onPreview?.(null);
  }

  function commit() {
    settlePreview();
    if (draft === null) return;
    const text = draft;
    draft = null;
    if (text.trim() === "") {
      if (allowEmpty) onChange(null);
      onFinish?.();
      return;
    }
    const next = committedValue(text, limits, decimals);
    if (next !== null) onChange(next);
    onFinish?.();
  }

  function bump(direction: -1 | 1, event: KeyboardEvent) {
    const size = arrowStep(step, decimals, {
      shift: event.shiftKey,
      alt: event.altKey,
    });
    draft = null;
    const from = pending ?? restingValue;
    const next = roundTo(
      clampNumber(from + direction * size, limits),
      decimals,
    );
    if (onPreview) showPreview(next);
    else {
      onChange(next);
      onFinish?.();
    }
  }

  function restoreEntryValue() {
    draft = null;
    if (pending !== null) dropPreview();
    else if (entryValue !== value) onChange(entryValue);
  }

  function onKeydown(event: KeyboardEvent) {
    const target = event.currentTarget as HTMLInputElement;
    if (event.key === "Enter") {
      event.preventDefault();
      commit();
      target.blur();
      onEnter?.();
    } else if (
      event.key === "Escape" &&
      (draft !== null || pending !== null || entryValue !== value)
    ) {
      event.stopPropagation();
      restoreEntryValue();
      target.blur();
      onFinish?.();
    } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      bump(event.key === "ArrowUp" ? 1 : -1, event);
    }
  }

  function onFocus(event: FocusEvent) {
    entryValue = value;
    (event.currentTarget as HTMLInputElement).select();
  }

  function placeBubble() {
    if (!entry || !bubble) return;
    const box = entry.getBoundingClientRect();
    const own = bubble.getBoundingClientRect();
    const left = Math.min(
      Math.max(8, box.left),
      window.innerWidth - own.width - 8,
    );
    bubble.style.left = `${left}px`;
    bubble.style.top = `${Math.max(8, box.top - own.height - BUBBLE_GAP_PX)}px`;
  }

  function showBubble() {
    if (!bubble || typeof bubble.showPopover !== "function") return;
    bubble.showPopover();
    placeBubble();
  }

  function hideBubble() {
    if (bubble?.matches(":popover-open")) bubble.hidePopover();
  }

  function pressStart(event: PointerEvent) {
    if (event.pointerType === "mouse" && event.button !== 0) return;
    if (!entry || !input || press) return;
    if (event.target === input && document.activeElement === input) return;
    if (event.pointerType === "mouse") event.preventDefault();
    entry.setPointerCapture(event.pointerId);
    press = {
      pointerId: event.pointerId,
      touch: event.pointerType !== "mouse",
      startX: event.clientX,
      startY: event.clientY,
      lastX: event.clientX,
      startValue: value,
      exact: restingValue,
      lastEmitted: restingValue,
      scrubbing: false,
      cancelled: false,
    };
  }

  function beginScrub() {
    if (!press) return;
    press.scrubbing = true;
    draft = null;
    scrubbing = true;
    window.addEventListener("keydown", cancelScrubOnEscape, true);
    showBubble();
  }

  function pressMove(event: PointerEvent) {
    if (!press || !entry || event.pointerId !== press.pointerId) return;
    if (press.cancelled) return;
    if (!press.scrubbing) {
      const slop = press.touch ? TOUCH_SLOP_PX : MOUSE_SLOP_PX;
      const across = Math.abs(event.clientX - press.startX);
      if (across < slop) return;
      if (press.touch && across < Math.abs(event.clientY - press.startY))
        return;
      beginScrub();
    }
    const factor = event.shiftKey
      ? COARSE_FACTOR
      : event.altKey
        ? FINE_FACTOR
        : 1;
    const zoneIndex = zoneIndexFor(
      distanceFromBand(event.clientY, entry.getBoundingClientRect()),
      zones.length,
    );
    const zone = zones[zoneIndex];
    const modifier = factor === 1 ? "" : factor > 1 ? " ×10" : " ÷10";
    zoneLabel = `${zone.label}${modifier}`;
    press.exact = advanceScrub(
      press.exact,
      event.clientX - press.lastX,
      zone.perPixel * factor,
      limits,
    );
    press.lastX = event.clientX;
    const next = roundTo(press.exact, decimals);
    if (next !== press.lastEmitted) {
      press.lastEmitted = next;
      if (onPreview) showPreview(next);
      else onChange(next);
    }
  }

  function endScrub() {
    window.removeEventListener("keydown", cancelScrubOnEscape, true);
    scrubbing = false;
    hideBubble();
  }

  function abandonScrub() {
    if (!press?.scrubbing) return;
    press.cancelled = true;
    if (onPreview) dropPreview();
    else onChange(press.startValue);
    endScrub();
    onFinish?.();
  }

  function cancelScrubOnEscape(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    abandonScrub();
  }

  function pressCancel(event: PointerEvent) {
    if (!press || event.pointerId !== press.pointerId) return;
    abandonScrub();
    press = null;
  }

  function pressEnd(event: PointerEvent) {
    if (!press || event.pointerId !== press.pointerId) return;
    const { scrubbing: wasScrubbing, cancelled } = press;
    press = null;
    if (!wasScrubbing) return;
    if (!cancelled) {
      settlePreview();
      onFinish?.();
    }
    endScrub();
    swallowClick = true;
    setTimeout(() => (swallowClick = false), 0);
  }

  function onEntryClick() {
    if (swallowClick || !input || document.activeElement === input) return;
    input.focus();
  }

  $effect(() => () => {
    settlePreview();
    endScrub();
  });
</script>

<div class="number-field" class:compact class:scrubbing>
  {#if !compact}
    <span class="caption">
      {#if caption}{@render caption()}{:else}{label}{/if}
    </span>
  {/if}
  <div
    class="entry"
    role="presentation"
    data-owns-swipe
    bind:this={entry}
    onpointerdown={pressStart}
    onpointermove={pressMove}
    onpointerup={pressEnd}
    onpointercancel={pressCancel}
    onclick={onEntryClick}
  >
    <input
      class="value"
      type="text"
      role="spinbutton"
      inputmode="decimal"
      enterkeyhint="done"
      autocomplete="off"
      autocapitalize="off"
      spellcheck="false"
      data-panel-action={action}
      aria-label="{label} in {unit}"
      aria-valuemin={limits.min}
      aria-valuemax={limits.max}
      aria-valuenow={value ?? undefined}
      {placeholder}
      bind:this={input}
      value={shown}
      style:width="{width}ch"
      oninput={onInput}
      onblur={commit}
      onkeydown={onKeydown}
      onfocus={onFocus}
    />
    <span class="unit">{unit}</span>
  </div>
  <div class="bubble" popover="manual" bind:this={bubble} aria-hidden="true">
    <span class="bubble-value"
      >{shown}<span class="bubble-unit">{unit}</span></span
    >
    <span class="bubble-zone">{zoneLabel}</span>
  </div>
</div>

<style>
  .number-field {
    --value-size: 1.375rem;
    display: flex;
    flex-direction: column;
    gap: 0;
    min-width: 0;
  }

  .caption {
    padding-inline: 2px;
    color: rgb(255 255 255 / 0.5);
    font-size: 0.75rem;
    font-weight: 500;
    letter-spacing: 0.02em;
  }

  .compact .entry {
    gap: 3px;
  }

  .compact .value {
    width: auto !important;
    min-width: 2ch;
    field-sizing: content;
  }

  @supports not (field-sizing: content) {
    .compact .value {
      width: 4ch !important;
    }
  }

  .compact .caption {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .entry {
    display: flex;
    align-items: baseline;
    gap: 6px;
    margin-inline: -6px;
    padding: calc((var(--panel-control, 44px) - var(--value-size) * 1.3) / 2)
      8px;
    border-radius: 9px;
    cursor: ew-resize;
    touch-action: pan-y;
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
    -webkit-tap-highlight-color: transparent;
    transition: background-color 150ms ease;
  }

  @media (hover: hover) {
    .entry:hover {
      background: rgb(255 255 255 / 0.06);
    }
  }

  .entry:has(.value:focus),
  .scrubbing .entry {
    background: rgb(127 208 240 / 0.14);
  }

  .entry:has(.value:focus) {
    cursor: text;
  }

  .value {
    flex: none;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: rgb(255 255 255 / 0.94);
    font: inherit;
    font-size: var(--value-size);
    line-height: 1.3;
    font-variant-numeric: tabular-nums;
    outline: none;
    cursor: inherit;
  }

  .compact {
    --value-size: 1.125rem;
  }

  .value:not(:focus) {
    user-select: none;
    -webkit-user-select: none;
  }

  .value:focus {
    user-select: text;
    -webkit-user-select: text;
  }

  .scrubbing .value {
    color: var(--nk-cyan-soft);
  }

  .value::placeholder {
    color: rgb(255 255 255 / 0.5);
  }

  .unit {
    align-self: center;
    color: rgb(255 255 255 / 0.5);
    font-size: 0.8125rem;
  }

  .bubble {
    position: fixed;
    inset: auto;
    margin: 0;
    padding: 6px 12px 7px;
    border: 1px solid var(--nk-hairline);
    border-radius: var(--nk-radius-inner, 9px);
    background: var(--nk-surface-raised, #1b222c);
    color: #fff;
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.45);
    pointer-events: none;
    white-space: nowrap;
    overflow: visible;
  }

  .bubble-value {
    display: block;
    font-size: 1.5rem;
    font-variant-numeric: tabular-nums;
    line-height: 1.2;
  }

  .bubble-unit {
    margin-left: 5px;
    color: rgb(255 255 255 / 0.55);
    font-size: 0.8125rem;
  }

  .bubble-zone {
    display: block;
    color: var(--nk-cyan-soft);
    font-size: 0.75rem;
    letter-spacing: 0.02em;
  }
</style>
