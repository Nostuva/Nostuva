<script lang="ts">
  import { tick, type Snippet } from "svelte";
  import { Icon } from "$components";
  import { bookmark, info } from "$icons";
  import CountdownTimeline from "./CountdownTimeline.svelte";
  import { floorGrow, NOTE_MAX_LENGTH, noteText } from "./floorLine";
  import type { TimelineUnit } from "./timeline";

  interface Props {
    title: string | null | undefined;
    titleField?: Snippet;
    line?: boolean;
    dateLine: string;
    unit: TimelineUnit;
    startDate: string;
    targetDate: string | null;
    today?: string;
    registerFlush?: (flush: () => void) => () => void;
    since?: boolean;
    note?: string | null;
    onnote?: (note: string | null) => void;
    away?: boolean;
    isPinned?: boolean;
    isPinning?: boolean;
    infoOpen?: boolean;
    onTogglePin?: () => void;
    onInfo?: () => void;
  }

  let {
    title,
    titleField,
    line = true,
    dateLine,
    unit,
    startDate,
    targetDate,
    today,
    registerFlush,
    since = false,
    note = null,
    onnote,
    away = false,
    isPinned = false,
    isPinning = false,
    infoOpen = false,
    onTogglePin,
    onInfo,
  }: Props = $props();

  let timeline = $state<ReturnType<typeof CountdownTimeline> | null>(null);
  let innerWidth = $state(window.innerWidth);
  let innerHeight = $state(window.innerHeight);
  let editing = $state(false);
  let draft = $state("");
  let saved = $state<string | null | undefined>(undefined);
  let field = $state<HTMLTextAreaElement | null>(null);

  const grow = $derived(floorGrow(innerWidth, innerHeight));
  const shownNote = $derived(noteText(saved === undefined ? note : saved));
  const hasLine = $derived(line && !!targetDate);
  const hasHead = $derived(
    !!title || !!titleField || !!onInfo || !!onTogglePin,
  );
  const filled = $derived(hasHead || !!shownNote || editing || hasLine);

  $effect(() => {
    void note;
    saved = undefined;
  });

  $effect(() => registerFlush?.(commit));

  export function recenter() {
    timeline?.recenter();
  }

  async function edit() {
    draft = shownNote ?? "";
    editing = true;
    await tick();
    field?.focus();
    field?.select();
  }

  function commit() {
    if (!editing) return;
    editing = false;
    const next = noteText(draft);
    if (next === shownNote) return;
    saved = next;
    onnote?.(next);
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      commit();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      editing = false;
    }
  }
</script>

<svelte:window bind:innerWidth bind:innerHeight />

{#if filled}
  <div
    class="dock"
    class:typing={editing}
    class:away
    inert={away}
    data-strip-away={away}
    data-memory-bottom-bar
    style="--grow: {grow};"
  >
    {#if hasHead}
      <div class="head">
        <div class="who">
          {#if titleField}
            <div class="title-field">{@render titleField()}</div>
          {:else if title}
            <h1 data-copy="title">{title}</h1>
          {/if}
          <p>{dateLine}</p>
        </div>
        {#if onInfo}
          <button
            type="button"
            class="act"
            aria-expanded={infoOpen}
            aria-label="Details"
            onclick={onInfo}
          >
            <Icon icon={info} class="size-5" />
          </button>
        {/if}
        {#if onTogglePin}
          <button
            type="button"
            class="act"
            class:on={isPinned}
            disabled={isPinning}
            aria-pressed={isPinned}
            aria-label={isPinned ? "Unpin" : "Pin"}
            onclick={onTogglePin}
          >
            <Icon icon={bookmark} class="size-5" />
          </button>
        {/if}
      </div>
    {/if}

    {#if editing}
      <textarea
        bind:this={field}
        bind:value={draft}
        class="note note-field"
        rows="2"
        maxlength={NOTE_MAX_LENGTH}
        aria-label="Note"
        onblur={commit}
        onkeydown={handleKeydown}></textarea>
    {:else if shownNote && onnote}
      <button
        type="button"
        class="note"
        aria-label="Note: {shownNote}. Edit note"
        onclick={edit}>“{shownNote}”</button
      >
    {:else if shownNote}
      <p class="note">“{shownNote}”</p>
    {/if}

    {#if line && targetDate}
      <div class="line">
        {#key unit}
          <CountdownTimeline
            bind:this={timeline}
            {unit}
            {startDate}
            {targetDate}
            {since}
            {grow}
            {today}
          />
        {/key}
      </div>
    {/if}
  </div>
{/if}

<style>
  .dock {
    --cream: rgb(244 230 205 / 0.94);
    --cream-soft: rgb(244 230 205 / 0.6);
    --cream-past: rgb(244 230 205 / 0.72);
    --cream-out: rgb(244 230 205 / 0.66);
    --strip-fade: 36px;
    position: relative;
    pointer-events: auto;
    width: min(100%, calc(34rem * var(--grow)));
    margin: 0 auto calc(0.75rem * var(--grow));
    padding: calc(0.8rem * var(--grow)) 1rem calc(0.7rem * var(--grow));
    border-radius: 1.75rem;
    background: rgb(20 26 21 / 0.92);
    box-shadow:
      inset 0 0 0 1px rgb(244 230 205 / 0.14),
      inset 0 1px 0 rgb(255 255 255 / 0.06),
      0 22px 44px -14px rgb(0 0 0 / 0.6);
    overflow: hidden;
    transition: opacity 600ms ease-in-out;
  }

  .dock.typing {
    margin-bottom: calc(
      0.75rem * var(--grow) + var(--app-keyboard-inset-height, 0px)
    );
  }

  .dock.away {
    opacity: 0;
    pointer-events: none;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }

  .who {
    flex: 1;
    min-width: 0;
    padding-left: 0.35rem;
  }

  .title-field {
    --rule-align: start;
    font-family: var(--font-serif);
    font-size: calc(1.2rem * var(--grow));
    font-weight: 500;
    line-height: 1.2;
    color: #f6ecd5;
  }

  .who h1 {
    display: -webkit-box;
    margin: 0;
    overflow: hidden;
    font-family: var(--font-serif);
    font-size: calc(1.2rem * var(--grow));
    font-weight: 500;
    line-height: 1.2;
    color: #f6ecd5;
    overflow-wrap: anywhere;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  .who p {
    margin: 0.15rem 0 0;
    font-size: calc(0.625rem * var(--grow));
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--cream-soft);
  }

  .act {
    display: grid;
    flex: none;
    place-items: center;
    width: 2.75rem;
    height: 2.75rem;
    border: 0;
    border-radius: 999px;
    background: rgb(244 230 205 / 0.07);
    color: var(--cream);
    cursor: pointer;
    transition:
      background 160ms ease-out,
      color 160ms ease-out;
  }

  .act:hover {
    background: rgb(244 230 205 / 0.16);
  }

  .act:focus-visible {
    outline: 2px solid rgb(244 230 205 / 0.9);
    outline-offset: 2px;
  }

  .act:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .act.on {
    background: rgb(240 166 78 / 0.18);
    color: var(--nk-amber);
  }

  .note {
    display: -webkit-box;
    width: calc(100% - 0.7rem);
    margin: 0.5rem 0.35rem 0;
    padding: 0;
    border: 0;
    background: none;
    overflow: hidden;
    font-family: var(--font-serif);
    font-style: italic;
    font-size: calc(0.95rem * var(--grow));
    line-height: 1.35;
    text-align: left;
    color: var(--cream);
    overflow-wrap: anywhere;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  button.note {
    cursor: text;
  }

  button.note:focus-visible,
  .note-field:focus-visible {
    outline: 1px solid var(--cream-soft);
    outline-offset: 4px;
    border-radius: 0.25rem;
  }

  .note-field {
    display: block;
    resize: none;
    caret-color: var(--nk-amber);
  }

  .note-field::selection {
    background: rgb(240 166 78 / 0.35);
  }

  .line {
    margin-top: 0.35rem;
    border-top: 1px solid rgb(244 230 205 / 0.1);
    padding-top: 0.1rem;
  }

  @media (max-height: 479px) {
    .dock {
      display: grid;
      grid-template-columns: minmax(0, 9rem) minmax(0, 1fr) auto auto;
      align-items: center;
      column-gap: 0.25rem;
      width: min(100%, 44rem);
      padding: 0.4rem 1rem 0.3rem;
    }

    .head {
      display: contents;
    }

    .who {
      grid-column: 1;
      grid-row: 1;
      padding-left: 0.35rem;
    }

    .who h1 {
      font-size: 1.05rem;
      -webkit-line-clamp: 1;
      line-clamp: 1;
    }

    .act {
      grid-row: 1;
    }

    .line {
      grid-column: 2;
      grid-row: 1;
      min-width: 0;
      margin-top: 0;
      border-top: 0;
      padding-top: 0;
    }

    .dock:not(:has(.head)) .line {
      grid-column: 1 / -1;
    }

    .line :global(.strip) {
      margin-inline: 0;
    }

    button.note,
    p.note {
      display: none;
    }

    .note-field {
      grid-column: 1 / -1;
      grid-row: 2;
      width: auto;
      margin-top: 0.3rem;
    }

    .dock:not(:has(.line)) button.note,
    .dock:not(:has(.line)) p.note {
      display: -webkit-box;
      grid-column: 2;
      grid-row: 1;
      width: auto;
      margin: 0;
    }

    .dock:not(:has(.line)) .note-field {
      grid-column: 2;
      grid-row: 1;
      margin: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .dock {
      transition: none;
    }
  }
</style>
