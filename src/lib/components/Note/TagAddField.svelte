<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    autoUpdate,
    computePosition,
    flip,
    offset,
    shift,
    size,
  } from "@floating-ui/dom";
  import { memoryStore } from "$lib/memoryStore";
  import { visibleBounds } from "$lib/attachments/keepOnScreen";
  import { normalizeTagName } from "$lib/utils/tagName";
  import { rowSuggestions, SUGGESTION_LIMIT } from "./menus/tagRow";

  interface Props {
    onNote: string[];
    onAdd: (name: string) => void;
    onClose: () => void;
  }

  let { onNote, onAdd, onClose }: Props = $props();

  const SEPARATOR = /[,\s]/;
  const listId = `tag-suggestions-${Math.random().toString(36).slice(2)}`;

  let pill = $state<HTMLSpanElement>();
  let input = $state<HTMLInputElement>();
  let menu = $state<HTMLDivElement>();
  let draft = $state("");
  let active = $state(0);
  let pool = $state<string[]>([]);
  let closing: ReturnType<typeof setTimeout> | undefined;
  let request = 0;
  const store = memoryStore();

  const suggestions = $derived(rowSuggestions(draft, pool, onNote));

  async function loadPool(query: string, taken: number) {
    const ticket = ++request;
    try {
      const names = await store.tags.suggest(
        normalizeTagName(query),
        SUGGESTION_LIMIT + taken + 1,
      );
      if (ticket === request) pool = names;
    } catch {
      if (ticket === request) pool = [];
    }
  }

  function add(name: string) {
    const clean = normalizeTagName(name);
    if (!clean) return;
    onAdd(clean);
    draft = "";
    active = 0;
  }

  function pickActive() {
    const pick = suggestions[active];
    if (pick) add(pick.name);
    else add(draft);
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const count = Math.max(suggestions.length, 1);
      active = (active + (event.key === "ArrowDown" ? 1 : -1) + count) % count;
    } else if (event.key === "Enter") {
      event.preventDefault();
      pickActive();
    } else if (event.key === "," || event.key === " ") {
      event.preventDefault();
      if (normalizeTagName(draft)) pickActive();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
    } else if (event.key === "Backspace" && !draft) {
      event.preventDefault();
      onClose();
    }
  }

  function handleInput() {
    active = 0;
    if (!SEPARATOR.test(draft)) return;
    const [head, ...rest] = draft.split(SEPARATOR);
    if (normalizeTagName(head)) add(head);
    draft = rest.join("").trimStart();
  }

  function handleBlur() {
    closing = setTimeout(onClose, 120);
  }

  function keepFocus(event: Event) {
    event.preventDefault();
    clearTimeout(closing);
  }

  function visibleArea() {
    const bounds = visibleBounds();
    const dock = document.querySelector<HTMLElement>(".dock-host");
    const dockTop = dock?.getBoundingClientRect().top ?? Infinity;
    const anchorBottom = pill?.getBoundingClientRect().bottom ?? 0;
    const bottom =
      dockTop > anchorBottom ? Math.min(bounds.bottom, dockTop) : bounds.bottom;
    return {
      x: bounds.left,
      y: bounds.top,
      width: bounds.right - bounds.left,
      height: Math.max(0, bottom - bounds.top),
    };
  }

  function place() {
    if (!pill || !menu) return;
    const boundary = visibleArea();
    const target = menu;
    void computePosition(pill, target, {
      strategy: "fixed",
      placement: "bottom-start",
      middleware: [
        offset(6),
        flip({ boundary, padding: 8 }),
        shift({ boundary, padding: 12 }),
        size({
          boundary,
          padding: 8,
          apply({ availableHeight }) {
            target.style.maxHeight = `${Math.max(120, availableHeight)}px`;
          },
        }),
      ],
    }).then(({ x, y }) => {
      target.style.left = `${x}px`;
      target.style.top = `${y}px`;
    });
  }

  $effect(() => {
    void loadPool(draft, onNote.length);
  });

  $effect(() => {
    void suggestions.length;
    void tick().then(place);
  });

  onMount(() => {
    input?.focus({ preventScroll: true });
    pill?.scrollIntoView({ block: "nearest" });
    if (!pill || !menu) return;
    menu.showPopover();
    const stop = autoUpdate(pill, menu, place);
    window.visualViewport?.addEventListener("resize", place);
    window.visualViewport?.addEventListener("scroll", place);
    return () => {
      clearTimeout(closing);
      stop();
      window.visualViewport?.removeEventListener("resize", place);
      window.visualViewport?.removeEventListener("scroll", place);
    };
  });
</script>

<span class="adding" bind:this={pill}>
  <span class="hash" aria-hidden="true">#</span>
  <input
    bind:this={input}
    bind:value={draft}
    placeholder="tag"
    aria-label="New tag"
    enterkeyhint="enter"
    role="combobox"
    aria-expanded={suggestions.length > 0}
    aria-controls={listId}
    aria-autocomplete="list"
    aria-activedescendant={suggestions.length > 0
      ? `${listId}-${active}`
      : undefined}
    onkeydown={handleKeydown}
    oninput={handleInput}
    onblur={handleBlur}
    onfocus={() => clearTimeout(closing)}
    autocapitalize="off"
    autocomplete="off"
    spellcheck="false"
  />
</span>

<div
  bind:this={menu}
  class="tag-suggestions"
  popover="manual"
  role="presentation"
  contenteditable="false"
  class:empty={suggestions.length === 0}
  onmousedown={keepFocus}
  onpointerdown={keepFocus}
>
  <ul id={listId} role="listbox" aria-label="Tag suggestions">
    {#each suggestions as hit, index (`${hit.create}:${hit.name}`)}
      <li
        id={`${listId}-${index}`}
        role="option"
        aria-selected={index === active}
        class:on={index === active}
      >
        <button type="button" tabindex="-1" onclick={() => add(hit.name)}>
          {#if hit.create}<span class="create">Create</span>{/if}<span
            class="name">#{hit.name}</span
          >
        </button>
      </li>
    {/each}
  </ul>
</div>

<style>
  .adding {
    display: inline-flex;
    flex: 0 1 11rem;
    min-width: 6rem;
    align-items: center;
    gap: 2px;
    height: 28px;
    margin-block: -4px;
    padding-inline: 10px;
    border-radius: 999px;
    background: rgb(127 208 240 / 0.1);
    box-shadow: inset 0 0 0 1px rgb(127 208 240 / 0.35);
  }

  .hash {
    color: var(--nk-cyan-soft);
    font-size: 13px;
  }

  input {
    min-width: 0;
    flex: 1;
    padding: 0;
    border: 0;
    background: transparent;
    color: rgb(255 255 255 / 0.92);
    font: inherit;
    font-size: 16px;
    outline: none;
  }

  @media (min-width: 640px) {
    input {
      font-size: 13.5px;
    }
  }

  .tag-suggestions {
    position: fixed;
    inset: auto;
    width: min(18rem, calc(100vw - 24px));
    margin: 0;
    padding: 5px;
    overflow-y: auto;
    border: 1px solid var(--nk-hairline);
    border-radius: var(--nk-radius-card);
    background: var(--nk-base);
    box-shadow: var(--nk-shadow-card);
    color: rgb(255 255 255 / 0.9);
    font: 14px/1.4 var(--font-sans);
  }

  .tag-suggestions.empty {
    visibility: hidden;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  button {
    display: flex;
    width: 100%;
    align-items: baseline;
    gap: 8px;
    min-height: 40px;
    padding: 9px 10px;
    border: 0;
    border-radius: var(--nk-radius-inner);
    background: transparent;
    color: inherit;
    text-align: left;
  }

  .name {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  li.on button {
    background: rgb(127 208 240 / 0.14);
    color: var(--nk-cyan-soft);
  }

  @media (hover: hover) {
    button:hover {
      background: var(--nk-surface-hover);
    }
  }

  .create {
    flex: none;
    color: rgb(255 255 255 / 0.5);
    font-size: 12px;
  }
</style>
