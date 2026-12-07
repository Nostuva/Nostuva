<script lang="ts">
  import { sealedText } from "$lib/attachments/sealedText";
  import { onDestroy, tick } from "svelte";
  import { error as logError } from "@tauri-apps/plugin-log";
  import { memoryStore } from "$lib/memoryStore";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
  import { visibleBounds } from "$lib/attachments/keepOnScreen";
  import { noteBoxRoom } from "./noteRoom";
  import {
    dropNoteDraft,
    getNoteDraft,
    keepNoteDraft,
  } from "$lib/utils/counterNoteDrafts";

  interface Props {
    memoryId: string;
    date: string;
    note: string | null;
    textColor: string;
    glowColor: string;
    variant?: "hero" | "sheet";
    placeholder?: string;
  }

  let {
    memoryId,
    date,
    note,
    textColor,
    glowColor,
    variant = "hero",
    placeholder = "add a note for today…",
  }: Props = $props();

  let editing = $state(false);
  let draft = $state("");
  let saving = $state(false);
  let rootEl = $state<HTMLElement | null>(null);
  let boxEl = $state<HTMLElement | null>(null);
  let textareaEl = $state<HTMLTextAreaElement | null>(null);
  let boxRoom = $state(0);

  const hasDraft = $derived(
    draft.trim().length > 0 && draft.trim() !== (note ?? ""),
  );

  $effect(() => {
    const currentDate = date;
    draft = getNoteDraft(memoryId, currentDate) ?? "";
    editing = false;
  });

  function fitBoxToKeyboard() {
    if (!boxEl || keyboardInset.height === 0) {
      boxRoom = 0;
      return;
    }
    boxRoom = noteBoxRoom({
      visibleBottom: visibleBounds().bottom,
      boxTop: boxEl.getBoundingClientRect().top,
    });
  }

  function keepFieldVisible() {
    if (!editing) return;
    requestAnimationFrame(() => {
      boxEl?.scrollIntoView({ block: "start", behavior: "instant" });
      fitBoxToKeyboard();
    });
  }

  $effect(() => {
    if (keyboardInset.height > 0) keepFieldVisible();
    else boxRoom = 0;
  });

  async function openEditor() {
    if (draft.length === 0) draft = note ?? "";
    editing = true;
    await tick();
    textareaEl?.focus();
    textareaEl?.setSelectionRange(draft.length, draft.length);
    keepFieldVisible();
  }

  const store = memoryStore();

  onDestroy(() => {
    if (editing && !saving) closeKeepingDraft();
  });

  function holdDraft(text: string) {
    keepNoteDraft(memoryId, date, text === (note ?? "") ? "" : text);
  }

  function closeKeepingDraft() {
    editing = false;
    holdDraft(draft);
  }

  useLayer("menu", () => editing, closeKeepingDraft);

  async function save() {
    if (saving) return;
    saving = true;
    holdDraft(draft);
    try {
      const trimmed = draft.trim();
      await store.counters.setDayNote(memoryId, date, trimmed || null);
      dropNoteDraft(memoryId, date);
      draft = "";
      await store.refresh(memoryId);
      editing = false;
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      logError(`Counter day note save failed: ${message}`);
    } finally {
      saving = false;
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void save();
  }

  function handleWindowPointerDown(e: PointerEvent) {
    if (!editing || saving) return;
    if (e.target instanceof Node && rootEl?.contains(e.target)) return;
    closeKeepingDraft();
  }
</script>

<svelte:window
  onpointerdown={handleWindowPointerDown}
  onresize={keepFieldVisible}
/>

<div
  bind:this={rootEl}
  class="day-note {variant}"
  style="--text: {textColor}; --glow: {glowColor};"
>
  {#if editing}
    <div bind:this={boxEl} class="note-box">
      <textarea
        spellcheck={store.allows("systemSpelling")}
        {@attach sealedText(store.sealed)}
        bind:this={textareaEl}
        bind:value={draft}
        rows={3}
        style:min-height={boxRoom > 0 ? `${boxRoom}px` : null}
        {placeholder}
        aria-label="Note for {date}"
        onkeydown={handleKeydown}
        disabled={saving}></textarea>
      <button
        type="button"
        class="confirm"
        onclick={save}
        disabled={saving}
        aria-label="Save note"
      >
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.8"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <path d="M5 13l5 5L19 7" />
        </svg>
      </button>
    </div>
    <div
      class="keyboard-room"
      style:height="{keyboardInset.height}px"
      aria-hidden="true"
    ></div>
  {:else if note && variant === "hero"}
    <button
      type="button"
      class="saved-note"
      onclick={openEditor}
      aria-label="Edit note"
    >
      {note}
    </button>
  {:else if note}
    <button
      type="button"
      class="sheet-note"
      onclick={openEditor}
      aria-label="Edit note"
    >
      <span class="note-icon" aria-hidden="true">
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.5"
          stroke-linecap="round"
        >
          <circle cx="12" cy="12" r="9.2" />
          <path d="M8.5 9.5h7M8.5 12h7M8.5 14.5h4.5" />
        </svg>
      </span>
      <span class="sheet-note-text">{note}</span>
    </button>
  {:else}
    <button type="button" class="note-pill hit-44" onclick={openEditor}>
      <svg
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        class="pill-icon"
        aria-hidden="true"
      >
        <path
          d="M16.9 4.4a2 2 0 0 1 2.8 2.8L8.5 18.4 4.6 19.4l1-3.9L16.9 4.4Z"
        />
      </svg>
      {hasDraft ? "Resume note" : "Add note"}
    </button>
  {/if}
</div>

<style>
  .day-note {
    display: flex;
    flex-direction: column;
    align-items: center;
    width: 100%;
  }

  .day-note.sheet {
    align-items: flex-start;
  }

  .keyboard-room {
    flex-shrink: 0;
  }

  .note-pill {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.45rem 1.15rem;
    border-radius: 9999px;
    border: 1px solid color-mix(in srgb, var(--glow) 28%, transparent);
    font-size: 0.66rem;
    font-weight: 500;
    letter-spacing: 0.2em;
    text-transform: uppercase;
    color: color-mix(in srgb, var(--text) 62%, transparent);
    background: color-mix(in srgb, var(--glow) 4%, transparent);
    transition:
      border-color 180ms,
      color 180ms,
      box-shadow 180ms;
  }

  .note-pill:hover {
    border-color: color-mix(in srgb, var(--glow) 65%, transparent);
    color: var(--text);
    box-shadow: 0 0 14px color-mix(in srgb, var(--glow) 22%, transparent);
  }

  .pill-icon {
    width: 0.85rem;
    height: 0.85rem;
  }

  .saved-note {
    max-width: 22rem;
    padding: 0.35rem 0.75rem;
    border-radius: 0.75rem;
    font-size: 0.9rem;
    line-height: 1.5;
    text-align: center;
    color: rgba(255, 255, 255, 0.8);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
    white-space: pre-line;
    transition: background 150ms;
  }

  .saved-note:hover {
    background: rgba(255, 255, 255, 0.05);
  }

  .sheet-note {
    display: flex;
    align-items: flex-start;
    gap: 0.9rem;
    width: 100%;
    padding: 0.2rem 0;
    text-align: left;
  }

  .note-icon {
    flex-shrink: 0;
    width: 1.55rem;
    height: 1.55rem;
    margin-top: 0.1rem;
    color: #4b9bff;
  }

  .sheet-note-text {
    font-size: 0.98rem;
    line-height: 1.55;
    color: rgba(255, 255, 255, 0.9);
    white-space: pre-line;
  }

  .note-box {
    position: relative;
    width: 100%;
    max-width: 24rem;
    scroll-margin-top: 1rem;
    border-radius: 1.15rem;
    border: 1.3px solid color-mix(in srgb, var(--glow) 80%, #ffe8c4);
    background: rgba(14, 10, 5, 0.94);
    box-shadow:
      0 0 10px color-mix(in srgb, var(--glow) 45%, transparent),
      0 0 30px color-mix(in srgb, var(--glow) 20%, transparent),
      inset 0 0 22px color-mix(in srgb, var(--glow) 9%, transparent);
    animation: field-open 340ms cubic-bezier(0.16, 1, 0.3, 1) backwards;
  }

  @keyframes field-open {
    from {
      opacity: 0.2;
      transform: scale(0.82);
      clip-path: inset(34% 22% 34% 22% round 1.5rem);
    }
    to {
      opacity: 1;
      transform: scale(1);
    }
  }

  textarea {
    display: block;
    width: 100%;
    padding: 1rem 3rem 1rem 1.2rem;
    background: transparent;
    border: none;
    resize: none;
    font-size: 1rem;
    line-height: 1.5;
    color: rgba(255, 255, 255, 0.92);
    caret-color: var(--glow);
  }

  textarea:focus {
    outline: none;
  }

  textarea::placeholder {
    font-style: italic;
    color: rgba(255, 255, 255, 0.34);
  }

  textarea::selection {
    background: color-mix(in srgb, var(--glow) 40%, transparent);
  }

  .confirm {
    position: absolute;
    right: 0.425rem;
    bottom: 0.225rem;
    display: grid;
    width: 2.75rem;
    height: 2.75rem;
    place-items: center;
    color: color-mix(in srgb, var(--glow) 60%, #ffe8c4);
    filter: drop-shadow(
      0 0 5px color-mix(in srgb, var(--glow) 75%, transparent)
    );
    transition: transform 150ms;
  }

  .confirm svg {
    width: 1.8rem;
    height: 1.8rem;
  }

  .confirm:hover {
    transform: scale(1.1);
  }

  .confirm:disabled {
    opacity: 0.5;
  }

  @media (prefers-reduced-motion: reduce) {
    .note-box {
      animation: none;
    }
  }
</style>
