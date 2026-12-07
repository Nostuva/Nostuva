<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { page } from "$app/state";
  import { sessionSpaces, writingDefaults } from "$runes";
  import {
    defaultStyleCss,
    FULL_LINE_WIDTH,
    NOTE_PAGE_LINE_WIDTH,
  } from "$lib/components/Note/extensions/textStyle/defaultStyle";
  import { defaultOpenPage } from "./source";
  import { readOpenPage } from "./read";
  import { OpenPageSession } from "./session";

  const WIDEST_MEASURE_CH = 96;

  function measureCh(lineWidth: number | undefined): number {
    if (lineWidth === undefined) return NOTE_PAGE_LINE_WIDTH;
    return lineWidth === FULL_LINE_WIDTH ? WIDEST_MEASURE_CH : lineWidth;
  }

  let selection = $state(defaultOpenPage());
  let mounted = false;
  let lastLoadedAt: unknown;
  let lastSpaceCount = -1;
  const session = new OpenPageSession(
    previous => readOpenPage(previous),
    next => (selection = next),
  );

  const style = $derived(defaultStyleCss(writingDefaults.current));
  const measure = $derived(
    Math.min(
      100,
      Math.round(
        (measureCh(writingDefaults.current.lineWidth) / WIDEST_MEASURE_CH) *
          100,
      ),
    ),
  );

  $effect(() => {
    const loadedAt = page.data.memoriesLoadedAt;
    const spaceCount = sessionSpaces.size;
    if (loadedAt === lastLoadedAt && spaceCount === lastSpaceCount) return;
    lastLoadedAt = loadedAt;
    lastSpaceCount = spaceCount;
    if (mounted && !document.hidden) session.refresh();
  });

  onMount(() => {
    lastLoadedAt = page.data.memoriesLoadedAt;
    lastSpaceCount = sessionSpaces.size;
    mounted = true;
    session.start();
    function visibilityChanged() {
      if (document.hidden) session.stop();
      else session.start();
    }
    document.addEventListener("visibilitychange", visibilityChanged);
    const syncListener = listen("sync:applied", () => {
      if (!document.hidden) session.refresh();
    });
    return () => {
      mounted = false;
      document.removeEventListener("visibilitychange", visibilityChanged);
      void syncListener.then(stopListening => stopListening());
      session.stop();
    };
  });
</script>

<section
  class="open-page"
  aria-label="Open page preview"
  data-writing-open-page
  data-source-count={selection.sources.length}
  data-query-count={selection.queries}
  data-read-ms={selection.readMs.toFixed(3)}
  {style}
>
  <h2>Open page</h2>
  <div class="open-page__measure" style:max-width="{measure}%">
    {#each selection.paragraphs as paragraph, index (`${index}:${paragraph.length}`)}
      <p>{paragraph}</p>
    {/each}
  </div>
</section>

<style>
  .open-page {
    position: absolute;
    inset: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: max(2.5rem, calc(var(--app-safe-area-top) + var(--app-top-gap)))
      1.5rem 3rem;
    background: #09090b;
    color: rgb(255 255 255 / 0.82);
    font-family: var(--ns-font-family, var(--font-sans));
    font-size: var(--ns-font-size, 1rem);
    line-height: var(--ns-line-height, 1.75);
  }

  h2 {
    align-self: flex-start;
    flex: none;
    margin: 0 0 2.5rem;
    color: rgb(255 255 255 / 0.62);
    font-family: var(--font-sans);
    font-size: 0.6875rem;
    font-weight: 400;
    letter-spacing: 0.08em;
    line-height: 1.4;
  }

  .open-page__measure {
    width: 100%;
  }

  p {
    margin: var(--ns-paragraph-spacing, 0.15em) 0;
    overflow-wrap: anywhere;
    white-space: pre-line;
  }

  @media (max-width: 1023.98px) {
    .open-page {
      padding: max(1.25rem, calc(var(--app-safe-area-top) + var(--app-top-gap)))
        1.25rem 1.5rem;
    }

    h2 {
      margin-bottom: 1.5rem;
    }
  }
</style>
