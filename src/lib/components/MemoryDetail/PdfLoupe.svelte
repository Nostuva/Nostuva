<script lang="ts">
  import { LOUPE_SIZE, LOUPE_ZOOM, placeLoupe } from "$lib/pdf/loupePlacement";
  import type { Point } from "$lib/pdf/shapeEditing";

  let {
    viewer,
    bounds,
    layers,
  }: {
    viewer: HTMLElement | null;
    bounds: HTMLElement | null;
    layers: string[];
  } = $props();

  const RETICLE = "M0 -10V-3M0 3V10M-10 0H-3M3 0H10";

  let lens = $state<HTMLDivElement | null>(null);
  let content = $state<HTMLDivElement | null>(null);
  let marks = $state<HTMLDivElement | null>(null);
  let safeArea = $state<HTMLDivElement | null>(null);
  let page: HTMLElement | null = null;
  let pageClone: HTMLElement | null = null;
  let liveSelection = false;

  function copyCanvases(from: HTMLElement, to: HTMLElement) {
    const sources = from.querySelectorAll("canvas");
    to.querySelectorAll("canvas").forEach((canvas, index) => {
      const source = sources[index];
      if (!source) return;
      canvas.width = source.width;
      canvas.height = source.height;
      canvas.getContext("2d")?.drawImage(source, 0, 0);
    });
  }

  function cloneDrawLayer() {
    if (!page || !pageClone) return;
    const wrapper = pageClone.querySelector(".canvasWrapper");
    if (!wrapper) return;
    wrapper.querySelectorAll(":scope > svg").forEach(svg => svg.remove());
    page
      .querySelectorAll(".canvasWrapper > svg")
      .forEach(svg => wrapper.append(svg.cloneNode(true)));
  }

  function drawSelection() {
    if (!marks || !viewer) return;
    const from = viewer.getBoundingClientRect();
    const selection = document.getSelection();
    const rects =
      selection && selection.rangeCount
        ? [...selection.getRangeAt(0).getClientRects()]
        : [];
    marks.replaceChildren(
      ...rects.map(rect => {
        const mark = document.createElement("div");
        Object.assign(mark.style, {
          left: `${rect.left - from.left}px`,
          top: `${rect.top - from.top}px`,
          width: `${rect.width}px`,
          height: `${rect.height}px`,
        });
        return mark;
      }),
    );
  }

  function buildPage(pageDiv: HTMLElement) {
    if (!content || !viewer) return;
    page = pageDiv;
    for (const name of Array.from(viewer.style)) {
      if (name.startsWith("--"))
        content.style.setProperty(name, viewer.style.getPropertyValue(name));
    }
    pageClone = pageDiv.cloneNode(true) as HTMLElement;
    pageClone.querySelector(".textLayer")?.remove();
    copyCanvases(pageDiv, pageClone);
    const from = viewer.getBoundingClientRect();
    const box = pageDiv.getBoundingClientRect();
    Object.assign(pageClone.style, {
      position: "absolute",
      margin: "0",
      border: "0",
      left: `${box.left - from.left}px`,
      top: `${box.top - from.top}px`,
    });
    content.querySelector(".loupe-page")?.remove();
    pageClone.classList.add("loupe-page");
    content.prepend(pageClone);
  }

  $effect(() => {
    if (!lens || !safeArea) return;
    const nodes = [safeArea, lens];
    document.body.append(...nodes);
    return () => nodes.forEach(node => node.remove());
  });

  export function show(pageDiv: HTMLElement, selection = false) {
    liveSelection = selection;
    if (page !== pageDiv || !pageClone) buildPage(pageDiv);
    lens?.classList.add("on");
  }

  export function move(finger: Point, active: Point) {
    if (!lens || !content || !viewer || !page) return;
    if (liveSelection) {
      cloneDrawLayer();
      drawSelection();
    }
    const spot = placeLoupe(finger, visibleArea());
    lens.style.left = `${spot.left}px`;
    lens.style.top = `${spot.top}px`;
    lens.dataset.side = spot.side;
    const from = viewer.getBoundingClientRect();
    const x = active.x - from.left;
    const y = active.y - from.top;
    content.style.transform = `translate(${LOUPE_SIZE.width / 2}px, ${LOUPE_SIZE.height / 2}px) scale(${LOUPE_ZOOM}) translate(${-x}px, ${-y}px)`;
    lens.dataset.active = `${x},${y}`;
  }

  function visibleArea() {
    const safe = (safeArea ?? document.documentElement).getBoundingClientRect();
    const reader = bounds?.getBoundingClientRect() ?? safe;
    const left = Math.max(safe.left, reader.left);
    const top = Math.max(safe.top, reader.top);
    return {
      left,
      top,
      width: Math.min(safe.right, reader.right) - left,
      height: Math.min(safe.bottom, reader.bottom) - top,
    };
  }

  export function mirrorEditor(editor: HTMLElement, transform: string) {
    const twin = pageClone?.querySelector<HTMLElement>(
      `[id="${CSS.escape(editor.id)}"]`,
    );
    if (!twin) return;
    twin.style.transformOrigin = editor.style.transformOrigin;
    twin.style.transform = transform;
  }

  export function hide() {
    marks?.replaceChildren();
    lens?.classList.remove("on");
    page = null;
    pageClone?.remove();
    pageClone = null;
  }
</script>

<div bind:this={safeArea} class="loupe-safe" aria-hidden="true"></div>
<div
  bind:this={lens}
  class="loupe"
  aria-hidden="true"
  inert
  style="width: {LOUPE_SIZE.width}px; height: {LOUPE_SIZE.height}px;"
>
  <div bind:this={content} class="loupe-content pdfViewer">
    <div bind:this={marks} class="loupe-marks"></div>
    <svg class="loupe-layers">
      {#each layers as layer (layer)}
        <use href="#{layer}" />
      {/each}
    </svg>
  </div>
  <svg
    class="loupe-reticle"
    width={LOUPE_SIZE.width}
    height={LOUPE_SIZE.height}
    viewBox="0 0 {LOUPE_SIZE.width} {LOUPE_SIZE.height}"
  >
    {#each ["rgba(255, 255, 255, 0.9)", "rgba(16, 16, 20, 0.9)"] as stroke, i (i)}
      <path
        d={RETICLE}
        fill="none"
        {stroke}
        stroke-width={i ? 1 : 3}
        stroke-linecap="round"
        transform="translate({LOUPE_SIZE.width / 2} {LOUPE_SIZE.height / 2})"
      />
    {/each}
  </svg>
</div>

<style>
  .loupe-safe {
    position: fixed;
    inset: env(safe-area-inset-top) env(safe-area-inset-right)
      env(safe-area-inset-bottom) env(safe-area-inset-left);
    visibility: hidden;
    pointer-events: none;
  }
  .loupe {
    position: fixed;
    left: 0;
    top: 0;
    z-index: 60;
    overflow: hidden;
    pointer-events: none;
    border-radius: 14px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: #07090d;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.4);
    opacity: 0;
    transform: scale(0.92);
    transition:
      opacity 90ms ease-in,
      transform 90ms ease-in;
  }
  .loupe:global(.on) {
    opacity: 1;
    transform: none;
    transition:
      opacity 120ms ease-out,
      transform 120ms ease-out;
  }
  .loupe :global(*) {
    pointer-events: none !important;
  }
  .loupe-content {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
  }
  .loupe-marks :global(div) {
    position: absolute;
    background: rgba(240, 166, 78, 0.3);
  }
  .loupe-reticle {
    position: absolute;
    left: 0;
    top: 0;
  }
  .loupe-layers {
    position: absolute;
    left: 0;
    top: 0;
    width: 1px;
    height: 1px;
    overflow: visible;
  }
  @media (prefers-reduced-motion: reduce) {
    .loupe,
    .loupe:global(.on) {
      transform: none;
      transition: none;
    }
  }
</style>
