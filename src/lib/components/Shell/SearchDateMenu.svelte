<script lang="ts">
  import { untrack } from "svelte";
  import { parseSearchText } from "$lib/commands/search";
  import { warn } from "@tauri-apps/plugin-log";
  import type { DateReading } from "$lib/types";
  import { toIso } from "$lib/utils/counterDays";
  import MonthCalendar from "../MonthCalendar.svelte";
  import {
    adjacentMonthText,
    buildDateMenu,
    choiceAt,
    menuSections,
    moveMenuCursor,
    plainDateFormatter,
    type DateFormatter,
    type MenuChoice,
    type MenuCursor,
    type MenuSection,
  } from "./dateMenuModel";

  interface Props {
    typed: string;
    todayIso?: string;
    keysFrom?: HTMLElement | null;
    formatDate?: DateFormatter;
    onRefine?: (text: string) => void;
    onCommit?: (text: string) => void;
    onEscape?: () => void;
  }

  let {
    typed,
    todayIso = toIso(new Date()),
    keysFrom = null,
    formatDate,
    onRefine,
    onCommit,
    onEscape,
  }: Props = $props();

  let cursor = $state<MenuCursor | null>(null);
  let resolved = $state<{ typed: string; reading: DateReading } | null>(null);

  const dateText = $derived(
    formatDate ?? plainDateFormatter(Number(todayIso.slice(0, 4))),
  );
  const menu = $derived.by(() => {
    const numeric = buildDateMenu(typed, todayIso, dateText);
    if (resolved?.typed !== typed || !["none", "hint"].includes(numeric.level))
      return numeric;
    const reading = resolved.reading;
    const day = toIso(new Date(reading.from_ms));
    const canonical = reading.granularity === "month" ? day.slice(0, 7) : day;
    return buildDateMenu(canonical, todayIso, dateText);
  });
  const sections = $derived(menuSections(menu));

  $effect(() => {
    const value = typed;
    let current = true;
    void parseSearchText(`@${value}`)
      .then(parsed => {
        if (!current) return;
        const reading =
          parsed.blocks.length === 1 ? parsed.blocks[0].reading : null;
        resolved =
          reading && typeof reading === "object"
            ? { typed: value, reading }
            : null;
      })
      .catch(() => {
        if (current) resolved = null;
        void warn("Failed to read the date menu");
      });
    return () => {
      current = false;
    };
  });

  $effect(() => {
    void typed;
    untrack(() => (cursor = null));
  });

  $effect(() => {
    if (sections.length === 0) return;
    window.addEventListener("keydown", ownKeys, true);
    return () => window.removeEventListener("keydown", ownKeys, true);
  });

  function choose(section: MenuSection, choice: MenuChoice) {
    if (!choice.open) return;
    if (section.id === "words") onCommit?.(choice.text);
    else onRefine?.(choice.text);
  }

  function stepMonth(step: -1 | 1) {
    if (menu.level !== "day") return;
    const text = adjacentMonthText(menu.year, menu.month, step);
    if (text !== null) onRefine?.(text);
  }

  function isCursor(sectionIndex: number, index: number): boolean {
    return cursor?.section === sectionIndex && cursor.index === index;
  }

  function targetsMenu(event: KeyboardEvent): boolean {
    if (!(event.target instanceof HTMLElement)) return true;
    if (keysFrom?.contains(event.target)) return true;
    return !event.target.closest("textarea, input, select");
  }

  function ownKeys(event: KeyboardEvent) {
    if (event.key === "Escape") {
      if (!onEscape) return;
      event.preventDefault();
      event.stopPropagation();
      onEscape();
      return;
    }
    if (!targetsMenu(event)) return;
    if (event.key === "Enter") {
      pickCursorChoice(event);
      return;
    }
    const moved = moveMenuCursor(sections, cursor, event.key);
    if (moved === null) return;
    event.preventDefault();
    event.stopPropagation();
    cursor = moved;
  }

  function pickCursorChoice(event: KeyboardEvent) {
    const choice = choiceAt(sections, cursor);
    if (choice === null || cursor === null) return;
    event.preventDefault();
    event.stopPropagation();
    choose(sections[cursor.section], choice);
  }
</script>

{#snippet choiceButton(
  section: MenuSection,
  sectionIndex: number,
  choice: MenuChoice,
  index: number,
)}
  <button
    type="button"
    class="choice"
    class:cursor={isCursor(sectionIndex, index)}
    class:closed={!choice.open}
    class:wide={section.columns === 1}
    aria-disabled={!choice.open}
    aria-label={choice.hint ? `${choice.label}, ${choice.hint}` : choice.label}
    tabindex="-1"
    onmousedown={event => event.preventDefault()}
    onclick={() => choose(section, choice)}
  >
    <span class="label">{choice.label}</span>
    {#if choice.hint}<span class="hint">{choice.hint}</span>{/if}
  </button>
{/snippet}

{#snippet wholeButton(whole: MenuChoice)}
  <button
    type="button"
    class="whole"
    aria-label={`All of ${whole.label}`}
    tabindex="-1"
    onmousedown={event => event.preventDefault()}
    onclick={() => onCommit?.(whole.text)}
  >
    All of {whole.label}
  </button>
{/snippet}

<div class="date-menu" role="group" aria-label="Pick a date">
  {#if menu.level === "day"}
    {#key typed}
      <MonthCalendar
        value={menu.picked}
        anchor={menu.anchor}
        {todayIso}
        accepts={menu.accepts}
        min="1000-01-01"
        max="9999-12-31"
        onStepMonth={stepMonth}
        {keysFrom}
        formatDate={dateText}
        onSelect={onCommit}
        {onEscape}
      >
        {#snippet footer()}
          {@render wholeButton(menu.whole)}
        {/snippet}
      </MonthCalendar>
    {/key}
  {:else if menu.level === "hint"}
    <p class="none">{menu.message}</p>
  {:else if menu.level === "none"}
    <p class="none">Not a date yet</p>
  {:else}
    {#if menu.level === "month"}
      {@render wholeButton(menu.whole)}
    {/if}
    {#each sections as section, sectionIndex (section.id)}
      <div
        class="grid"
        class:list={section.columns === 1}
        data-section={section.id}
      >
        {#each section.choices as choice, index (choice.text)}
          {@render choiceButton(section, sectionIndex, choice, index)}
        {/each}
      </div>
    {/each}
  {/if}
</div>

<style>
  .date-menu {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 0.35rem;
  }

  .grid.list {
    grid-template-columns: 1fr;
    gap: 0.15rem;
  }

  .choice {
    display: flex;
    align-items: baseline;
    justify-content: center;
    gap: 0.5rem;
    min-height: 2.75rem;
    padding: 0 0.6rem;
    border: 1px solid transparent;
    border-radius: 0.95rem;
    font-size: 1.05rem;
    color: rgb(255 255 255 / 0.94);
    transition:
      background 160ms,
      border-color 160ms;
  }

  .choice.wide {
    justify-content: space-between;
    min-height: 2.5rem;
    font-size: 0.95rem;
  }

  .choice:not(.closed):hover {
    background: rgb(255 255 255 / 0.05);
  }

  .choice.closed {
    cursor: default;
    color: rgb(255 255 255 / 0.34);
  }

  .choice.cursor {
    outline: 1.5px solid var(--nk-cyan);
    outline-offset: 1px;
    background: rgb(127 208 240 / 0.14);
  }

  .hint {
    font-size: 0.8rem;
    color: rgb(255 255 255 / 0.62);
  }

  .whole {
    align-self: flex-start;
    min-height: 2.5rem;
    padding: 0 1.1rem;
    border: 1px solid rgb(255 255 255 / 0.14);
    border-radius: 999px;
    font-size: 0.85rem;
    color: var(--nk-cyan-soft);
    transition: background 150ms;
  }

  .whole:hover {
    background: rgb(127 208 240 / 0.1);
  }

  .none {
    padding: 0.8rem 0.4rem;
    font-size: 0.9rem;
    color: rgb(255 255 255 / 0.62);
  }
</style>
