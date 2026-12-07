<script lang="ts">
  import type { JSONContent } from "@tiptap/core";
  import { writingDefaults } from "$runes";
  import NoteBar from "$lib/components/Note/NoteBar.svelte";
  import NoteDetails from "$lib/components/Note/NoteDetails.svelte";
  import {
    renderNotePreview,
    sizePreviewImages,
  } from "$lib/components/Note/notePreview";
  import { concealVeilsForPreview } from "$lib/components/Note/extensions/veil";
  import {
    defaultStyleCss,
    FULL_LINE_WIDTH,
    NOTE_PAGE_LINE_WIDTH,
    noteDefaultStyleOf,
    resolveDefaultStyle,
    withLineWidthDefault,
  } from "$lib/components/Note/extensions/textStyle";
  import type { Memory } from "$types";

  let {
    memory,
    tags,
    isPinned,
  }: { memory: Memory; tags: string[]; isPinned: boolean } = $props();

  const TEXT_MARGIN_PX = 16;
  const SHOWN_BLOCKS = 40;

  let textWidth = $state(0);
  let pageWidth = $state(0);

  const style = $derived(
    withLineWidthDefault(
      resolveDefaultStyle(
        noteDefaultStyleOf(memory.body),
        writingDefaults.current,
      ),
      NOTE_PAGE_LINE_WIDTH,
    ),
  );
  const styleCss = $derived(defaultStyleCss(style));
  const fullMeasure = $derived(style.lineWidth === FULL_LINE_WIDTH);
  const columnMax = $derived(
    fullMeasure || textWidth <= 0
      ? "100%"
      : `${textWidth + 2 * TEXT_MARGIN_PX}px`,
  );

  const bodyHtml = $derived.by(() => {
    if (!memory.body) return "";
    try {
      const doc = JSON.parse(memory.body) as JSONContent;
      if (doc?.type !== "doc") return "";
      const shown = { ...doc, content: doc.content?.slice(0, SHOWN_BLOCKS) };
      return renderNotePreview(concealVeilsForPreview(shown));
    } catch {
      return "";
    }
  });

  function nothing() {}

  function fitTitle(node: HTMLTextAreaElement) {
    let width = -1;
    const fit = () => {
      if (node.clientWidth === width) return;
      width = node.clientWidth;
      node.style.height = "auto";
      node.style.height = `${node.scrollHeight}px`;
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(node);
    return () => observer.disconnect();
  }
</script>

<div
  class="note-page"
  class:full-measure={fullMeasure}
  style:--note-column-max={columnMax}
  style:--note-full-width="{pageWidth}px"
>
  <div class="note-scroll" bind:clientWidth={pageWidth}>
    <div class="measure-probe" aria-hidden="true">
      <div
        class="rich-text"
        style={styleCss}
        bind:clientWidth={textWidth}
      ></div>
    </div>
    <div class="note-column">
      <div class="note-header">
        <div class="static-row">
          <NoteBar
            variant="row"
            {isPinned}
            isPinning={false}
            backHref="/"
            onBack={nothing}
            onTogglePin={nothing}
            onHideHeader={nothing}
            onOpenPanel={nothing}
          />
        </div>
        <div class="title-field">
          <textarea
            class="note-title"
            rows={1}
            readonly
            tabindex="-1"
            placeholder="Title"
            value={memory.title ?? ""}
            {@attach fitTitle}></textarea>
        </div>
        <NoteDetails
          {memory}
          {tags}
          whenEditor={async () => null}
          refreshKey={0}
          onOpenPanel={nothing}
          onAddTag={nothing}
        />
      </div>
      <div class="note-body">
        <div
          class="rich-text note-detail-editor flex min-h-0 min-w-0 flex-1 flex-col gap-2"
          style={styleCss}
        >
          <div class="editor-surface">
            <!-- prettier-ignore -->
            <div class="tiptap ProseMirror" {@attach sizePreviewImages(bodyHtml)}>{@html bodyHtml}</div>
          </div>
        </div>
      </div>
    </div>
  </div>
</div>

<style>
  .note-page {
    --note-bar-h: max(44px, var(--titlebar-overlay, 0px));
    --note-margin: 16px;
    position: relative;
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    min-height: 0;
    width: 100%;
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
    overflow: hidden;
    scrollbar-gutter: stable;
    container-type: size;
  }

  .measure-probe {
    position: absolute;
    inset: 0 0 auto;
    height: 0;
    padding-inline: var(--note-margin);
    overflow: hidden;
    visibility: hidden;
  }

  .measure-probe > .rich-text {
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

  .note-body {
    display: flex;
    flex-direction: column;
    min-height: 100cqh;
  }

  .static-row {
    height: var(--note-bar-h);
    margin-inline: -10px;
  }

  .title-field {
    position: relative;
    padding-block: 0.25rem;
  }

  .note-title {
    display: block;
    width: 100%;
    margin: 0;
    border: 0;
    padding: 0;
    background: transparent;
    resize: none;
    overflow-y: hidden;
    scrollbar-width: none;
    color: rgb(255 255 255 / 0.92);
    font-family: var(--font-serif);
    font-size: clamp(1.75rem, 1.4rem + 1.2vw, 2.25rem);
    font-weight: 500;
    letter-spacing: -0.01em;
    line-height: 1.2;
    white-space: pre-wrap;
    overflow-wrap: break-word;
  }

  .note-title::placeholder {
    color: rgb(255 255 255 / 0.5);
  }

  .editor-surface {
    position: relative;
    container: note-editor / inline-size;
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1 1 auto;
  }

  .editor-surface > .tiptap {
    width: 100%;
    margin-inline: auto;
    overflow: visible;
    transition: none;
    overflow-wrap: break-word;
  }

  .tiptap :global(li[data-type="taskItem"]) {
    position: relative;
    gap: 0;
    padding-inline: 44px;
  }

  .tiptap :global(li[data-type="taskItem"] > label) {
    position: absolute;
    top: 6px;
    left: 14px;
    width: 16px;
    height: 16px;
  }

  .tiptap :global(li[data-type="taskItem"] > label input) {
    width: 16px;
    height: 16px;
    margin: 0;
  }

  .tiptap :global(li[data-type="taskItem"] > div) {
    flex: 1;
    min-width: 0;
  }

  .tiptap :global(p:empty)::before {
    content: "\200b";
  }
</style>
