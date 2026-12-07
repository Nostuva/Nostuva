<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { Editor } from "@tiptap/core";
  import { writingDefaults } from "$runes";
  import {
    FONTS,
    getNoteDefaultStyle,
    FULL_LINE_WIDTH,
    NOTE_PAGE_LINE_WIDTH,
    STYLE_LIMITS,
    resolveDefaultStyle,
    TODAYS_LOOK,
    type DefaultStyle,
    type DefaultStylePatch,
  } from "../extensions/textStyle";
  import { WRITING_OPTIONS } from "../extensions/textStyle/writingOptions";
  import { icons } from "../dock/icons";
  import { writingSpace } from "../writingSpace.svelte";
  import NumberField from "../NumberField.svelte";
  import PanelButton from "./PanelButton.svelte";
  import PanelGroup from "./PanelGroup.svelte";
  import { sceneControls } from "../../MemoryDetail/backgrounds/scene/controlsState.svelte";

  interface Props {
    editor: Editor;
  }

  const BASE_FONT_SIZE_PX = 16;

  let { editor }: Props = $props();

  let noteStyle = $state<DefaultStyle>(
    untrack(() => getNoteDefaultStyle(editor)),
  );
  let usedForNewNotes = $state(false);

  const resolved = $derived(
    resolveDefaultStyle(noteStyle, writingDefaults.current),
  );
  const fontSize = $derived(resolved.fontSize ?? BASE_FONT_SIZE_PX);
  const lineHeight = $derived(resolved.lineHeight ?? TODAYS_LOOK.lineHeight);
  const paragraphSpacing = $derived(
    resolved.paragraphSpacing ?? TODAYS_LOOK.paragraphSpacing,
  );
  const lineWidth = $derived(resolved.lineWidth ?? NOTE_PAGE_LINE_WIDTH);
  const fullWidth = $derived(lineWidth === FULL_LINE_WIDTH);
  const fontId = $derived(resolved.fontFamily ?? "");

  function refreshStyle() {
    const next = getNoteDefaultStyle(editor);
    if (JSON.stringify(next) !== JSON.stringify(noteStyle)) noteStyle = next;
  }

  function setStyle(patch: DefaultStylePatch) {
    usedForNewNotes = false;
    editor
      .chain()
      .setNoteDefaultStyle(patch)
      .setMeta("addToHistory", false)
      .run();
  }

  function resetStyle() {
    usedForNewNotes = false;
    editor.chain().clearNoteDefaultStyle().setMeta("addToHistory", false).run();
  }

  async function useForNewNotes() {
    await writingDefaults.update({
      fontFamily: resolved.fontFamily ?? null,
      fontSize: resolved.fontSize ?? null,
      lineHeight: resolved.lineHeight ?? null,
      paragraphSpacing: resolved.paragraphSpacing ?? null,
      lineWidth: resolved.lineWidth ?? null,
    });
    usedForNewNotes = true;
  }

  onMount(() => {
    editor.on("transaction", refreshStyle);
    return () => editor.off("transaction", refreshStyle);
  });
</script>

<div class="page-section">
  <button
    type="button"
    class="header-switch"
    data-panel-action="header"
    role="switch"
    aria-checked={writingSpace.headerShown}
    onmousedown={event => event.preventDefault()}
    onclick={() => writingSpace.toggleHeader()}
  >
    <span class="header-label"
      ><span class="glyph" aria-hidden="true"
        >{@html writingSpace.headerShown
          ? icons.headerShown
          : icons.headerHidden}</span
      >Header</span
    >
    <span class="header-value"
      >{writingSpace.headerShown ? "Shown" : "Hidden"}</span
    >
  </button>

  <PanelGroup label="Font">
    <PanelButton
      action="font-system"
      label="System font"
      text="System"
      pressed={fontId === ""}
      onclick={() => setStyle({ fontFamily: null })}
    />
    {#each FONTS as font (font.id)}
      <PanelButton
        action="font-{font.id}"
        label="{font.label} font"
        text={font.label}
        face={font.stack}
        pressed={fontId === font.id}
        onclick={() => setStyle({ fontFamily: font.id })}
      />
    {/each}
  </PanelGroup>

  <div class="values">
    <NumberField
      label="Size"
      unit="px"
      value={fontSize}
      limits={STYLE_LIMITS.fontSize}
      decimals={0}
      width={3}
      action="size"
      onChange={value => value !== null && setStyle({ fontSize: value })}
    />
    <NumberField
      label="Line spacing"
      unit="×"
      value={lineHeight}
      limits={STYLE_LIMITS.lineHeight}
      decimals={2}
      step={0.05}
      width={4}
      action="line-spacing"
      onChange={value => value !== null && setStyle({ lineHeight: value })}
    />
    <NumberField
      label="Paragraph spacing"
      unit="em"
      value={paragraphSpacing}
      limits={STYLE_LIMITS.paragraphSpacing}
      decimals={2}
      step={0.05}
      width={4}
      action="paragraph-spacing"
      onChange={value =>
        value !== null && setStyle({ paragraphSpacing: value })}
    />
  </div>

  <div class="width-row">
    <NumberField
      label="Line width"
      unit="characters"
      value={fullWidth ? null : lineWidth}
      limits={STYLE_LIMITS.lineWidth}
      emptyAt={NOTE_PAGE_LINE_WIDTH}
      decimals={0}
      width={3}
      placeholder="Full"
      allowEmpty
      action="line-width"
      onChange={value => setStyle({ lineWidth: value ?? FULL_LINE_WIDTH })}
    />
    <div class="presets">
      {#each WRITING_OPTIONS.lineWidth as option (option.id)}
        <PanelButton
          action="line-width-{option.id}"
          label="{option.label} line width"
          text={option.label}
          pressed={lineWidth === option.value}
          onclick={() =>
            setStyle({ lineWidth: option.value ?? FULL_LINE_WIDTH })}
        />
      {/each}
    </div>
  </div>

  <div class="actions">
    <PanelButton
      action="new-notes"
      label="Use this style for new notes"
      text={usedForNewNotes ? "Saved for new notes" : "Use for new notes"}
      pressed={usedForNewNotes}
      onclick={useForNewNotes}
    />
    <PanelButton
      action="reset-style"
      label="Reset this note's style"
      text="Reset"
      onclick={resetStyle}
    />
  </div>
  {#if import.meta.env.DEV}
    <button
      type="button"
      class="header-switch"
      role="switch"
      aria-checked={sceneControls.open}
      onclick={() => (sceneControls.open = !sceneControls.open)}
    >
      <span class="header-label">Scene controls</span>
      <span class="header-value">{sceneControls.open ? "Shown" : "Hidden"}</span
      >
    </button>
  {/if}
  <p class="hint" role="status">
    {usedForNewNotes
      ? "New notes will start with this style."
      : "Drag a number sideways, or tap it to type. Changes apply to this note now."}
  </p>
</div>

<style>
  .page-section {
    padding-bottom: 8px;
  }

  .header-switch {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: var(--panel-control, 36px);
    padding-inline: 2px;
    border-radius: 9px;
    color: rgb(255 255 255 / 0.86);
    font-size: 0.9375rem;
    text-align: left;
    -webkit-tap-highlight-color: transparent;
  }

  .header-label {
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }

  .glyph {
    display: inline-flex;
    width: 18px;
    height: 18px;
  }

  .glyph :global(svg) {
    width: 100%;
    height: 100%;
  }

  .header-value {
    color: rgb(255 255 255 / 0.5);
    font-size: 0.8125rem;
  }

  .header-switch[aria-checked="true"] .header-value {
    color: var(--nk-cyan-soft);
  }

  @media (hover: hover) {
    .header-switch:hover {
      background: rgb(255 255 255 / 0.06);
    }
  }

  .header-switch:active {
    background: rgb(255 255 255 / 0.1);
  }

  .header-switch:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .values {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0 4px;
    margin-top: 14px;
  }

  .width-row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 0 12px;
    margin-top: 6px;
  }

  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    margin-right: -4px;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    margin: 14px -4px 0;
  }

  .hint {
    margin: 2px 0 0;
    padding-inline: 2px;
    color: rgb(255 255 255 / 0.5);
    font-size: 0.75rem;
    line-height: 1.4;
  }
</style>
