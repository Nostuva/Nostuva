<script lang="ts">
  import { sealedText } from "$lib/attachments/sealedText";
  import { plainWritesRefused } from "$lib/memoryStore/plainWriteGuard";
  import { tick } from "svelte";
  import Icon from "../Icon.svelte";
  import { refresh } from "$icons";
  import { taskSelection, taskSchedulesStore } from "$runes";
  import type { TaskItemState } from "./tiptapExtensions";
  import NoteQuickMenu from "./NoteQuickMenu.svelte";
  import { redirectTaskControl } from "./taskControlTarget";

  interface Props {
    id: string | null;
    taskState: TaskItemState;
    comment: string | null;
    completedCount: number;
    memoryId: string | null;
    contentEl: HTMLElement;
    isEditable: () => boolean;
    onCycle: () => void;
    onSetState: (state: TaskItemState) => void;
    onDelete: () => void;
    onSetComment: (comment: string | null) => void;
  }

  let {
    id,
    taskState,
    comment,
    completedCount,
    memoryId,
    contentEl,
    isEditable,
    onCycle,
    onSetState,
    onDelete,
    onSetComment,
  }: Props = $props();

  // ponytail: length threshold instead of measuring overflow
  const COMMENT_CLAMP_THRESHOLD = 120;

  let editingComment = $state(false);
  let commentDraft = $state("");
  let commentExpanded = $state(false);
  let commentTextarea = $state<HTMLTextAreaElement>();
  let menuButton = $state<HTMLButtonElement>();
  let menuOpen = $state(false);

  const selectionActive = $derived(
    taskSelection.active &&
      memoryId !== null &&
      taskSelection.memoryId === memoryId,
  );
  const selected = $derived(
    selectionActive && id !== null && taskSelection.selectedIds.has(id),
  );
  const showPill = $derived(
    id !== null &&
      memoryId !== null &&
      taskSchedulesStore.memoryId === memoryId &&
      taskSchedulesStore.isTaskRepeatConfigured(id),
  );
  const commentIsLong = $derived(
    (comment?.length ?? 0) > COMMENT_CLAMP_THRESHOLD,
  );

  function attachContent(node: HTMLElement) {
    node.appendChild(contentEl);
    return () => {
      contentEl.remove();
    };
  }

  const menuAvailable = $derived(
    id !== null && memoryId !== null && !selectionActive,
  );

  function openRepeatSettings() {
    if (!memoryId || !id) return;
    taskSelection.enter(memoryId, id);
    taskSelection.openConfig(memoryId, "tasks");
  }

  function startSelecting() {
    if (!memoryId || !id) return;
    taskSelection.enter(memoryId, id);
  }

  const sealed = plainWritesRefused();

  function cancelWithReason() {
    onSetState("canceled");
    void startEditingComment();
  }

  const menuActions = $derived([
    ...(sealed ? [] : [{ label: "Repeat settings", run: openRepeatSettings }]),
    ...(isEditable()
      ? [{ label: "Cancel with a reason", run: cancelWithReason }]
      : []),
    ...(sealed ? [] : [{ label: "Select", run: startSelecting }]),
    ...(isEditable() ? [{ label: "Delete", run: onDelete, danger: true }] : []),
  ]);

  function toggleSelection() {
    if (id) taskSelection.toggle(id);
  }

  function handleRowClick(e: MouseEvent) {
    if (!selectionActive) return;
    e.preventDefault();
    e.stopPropagation();
    toggleSelection();
  }

  function handleRowKeydown(e: KeyboardEvent) {
    if (!selectionActive) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      toggleSelection();
    }
  }

  function handleCheckboxClick(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (redirectTaskControl(e, ".task-checkbox")) return;
    if (selectionActive) {
      toggleSelection();
      return;
    }
    if (isEditable()) onCycle();
  }

  async function startEditingComment() {
    if (selectionActive || !isEditable()) return;
    commentDraft = comment ?? "";
    editingComment = true;
    await tick();
    commentTextarea?.focus();
  }

  function commitComment() {
    editingComment = false;
    const trimmed = commentDraft.trim();
    onSetComment(trimmed.length > 0 ? trimmed : null);
  }

  const checkboxLabel = $derived(
    taskState === "pending"
      ? "Mark task completed"
      : taskState === "completed"
        ? "Mark task canceled"
        : "Mark task pending",
  );
</script>

<div
  class="task-item-row {selected ? 'task-item-row--selected' : ''}"
  {...selectionActive ? { role: "button" as const, tabindex: -1 } : {}}
  onclick={handleRowClick}
  onkeydown={handleRowKeydown}
>
  <button
    type="button"
    class="task-checkbox"
    data-state={taskState}
    contenteditable="false"
    aria-label={checkboxLabel}
    onclick={handleCheckboxClick}
  >
    {#if taskState === "completed"}
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor">
        <path
          stroke-linecap="round"
          stroke-linejoin="round"
          stroke-width="3"
          d="M5 13l4 4L19 7"
        />
      </svg>
    {:else if taskState === "canceled"}
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor">
        <path stroke-linecap="round" stroke-width="2" d="M5.6 5.6l12.8 12.8" />
      </svg>
    {/if}
  </button>

  <div class="task-body">
    <div class="task-content-slot" {@attach attachContent}></div>

    {#if taskState === "canceled"}
      <div class="task-comment" contenteditable="false">
        {#if editingComment}
          <textarea
            spellcheck={!sealed}
            {@attach sealedText(sealed)}
            bind:this={commentTextarea}
            bind:value={commentDraft}
            class="task-comment-input"
            rows="2"
            placeholder="Why was this canceled?"
            onblur={commitComment}></textarea>
        {:else if comment}
          <button
            type="button"
            class="task-comment-text"
            onclick={startEditingComment}
          >
            <svg
              class="task-comment-icon"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="1.75"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                d="M21 11.5a8.5 8.5 0 0 1-8.5 8.5c-1.2 0-2.4-.25-3.4-.7L3 21l1.7-6.1A8.5 8.5 0 1 1 21 11.5z"
              />
            </svg>
            <span
              class={commentExpanded || !commentIsLong ? "" : "line-clamp-2"}
            >
              {comment}
            </span>
          </button>
          {#if commentIsLong}
            <button
              type="button"
              class="task-comment-toggle"
              onclick={e => {
                e.stopPropagation();
                commentExpanded = !commentExpanded;
              }}
            >
              {commentExpanded ? "show less" : "show more"}
            </button>
          {/if}
        {:else if isEditable() && !selectionActive}
          <button
            type="button"
            class="task-comment-add"
            onclick={startEditingComment}
          >
            Add a reason…
          </button>
        {/if}
      </div>
    {/if}
  </div>

  {#if showPill}
    <span
      class="task-repeat-pill"
      contenteditable="false"
      role="img"
      aria-label="Repeating task, completed {completedCount} times"
    >
      <Icon icon={refresh} class="size-3" />
      {completedCount}
    </span>
  {/if}

  {#if menuAvailable}
    <button
      bind:this={menuButton}
      type="button"
      class="task-menu-button"
      contenteditable="false"
      aria-label="Task actions"
      aria-haspopup="menu"
      aria-expanded={menuOpen}
      onclick={e => {
        e.preventDefault();
        e.stopPropagation();
        if (redirectTaskControl(e, ".task-menu-button")) return;
        menuOpen = !menuOpen;
      }}
    >
      <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
        <circle cx="12" cy="5" r="1.8" />
        <circle cx="12" cy="12" r="1.8" />
        <circle cx="12" cy="19" r="1.8" />
      </svg>
    </button>
  {/if}
</div>

{#if menuOpen && menuButton}
  <NoteQuickMenu
    anchor={menuButton}
    label="Task actions"
    actions={menuActions}
    onClose={() => (menuOpen = false)}
  />
{/if}

<style>
  .task-item-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    box-sizing: border-box;
    flex: 1 1 auto;
    min-width: 0;
    position: relative;
    padding: 0 44px;
    border-radius: 10px;
    outline: 1px solid transparent;
    transition:
      outline-color 0.15s ease,
      background 0.15s ease;
  }

  .task-item-row--selected {
    outline-color: var(--nk-cyan);
    background: rgb(127 208 240 / 0.09);
  }

  .task-menu-button {
    position: absolute;
    top: calc(0.5lh - 10px);
    right: 12px;
    display: grid;
    width: 20px;
    height: 20px;
    place-items: center;
    border-radius: 999px;
    color: rgb(255 255 255 / 0.55);
    transition:
      color 0.15s ease,
      background 0.15s ease;
  }

  .task-menu-button svg {
    position: relative;
    z-index: 1;
    width: min(18px, 1em);
    height: min(18px, 1em);
  }

  .task-menu-button::before {
    content: "";
    position: absolute;
    z-index: 0;
    top: 50%;
    left: 50%;
    width: 44px;
    height: 44px;
    transform: translate(-50%, -50%);
  }

  .task-menu-button:hover,
  .task-menu-button[aria-expanded="true"] {
    background: var(--nk-surface-hover);
    color: white;
  }

  .task-menu-button:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 1px;
  }

  .task-checkbox {
    position: absolute;
    top: calc((1lh - min(20px, 1em)) / 2);
    left: calc((44px - min(20px, 1em)) / 2);
    flex-shrink: 0;
    display: grid;
    place-items: center;
    width: min(20px, 1em);
    height: min(20px, 1em);
    color: transparent;
    cursor: pointer;
    transition: color 0.15s ease;
  }

  .task-checkbox::before {
    content: "";
    grid-area: 1 / 1;
    z-index: 1;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    border: 2px solid rgb(255 255 255 / 0.7);
    border-radius: 999px;
    background: transparent;
    transition:
      background 0.15s ease,
      border-color 0.15s ease;
  }

  .task-checkbox::after {
    content: "";
    position: absolute;
    z-index: 0;
    top: 50%;
    left: 50%;
    width: 44px;
    height: 44px;
    transform: translate(-50%, -50%);
  }

  .task-checkbox:hover::before {
    border-color: white;
  }

  .task-checkbox svg {
    grid-area: 1 / 1;
    z-index: 1;
    width: 55%;
    height: 55%;
  }

  .task-checkbox[data-state="completed"] {
    color: var(--nk-base);
  }

  .task-checkbox[data-state="completed"]::before {
    background: #84cc16;
    border-color: #84cc16;
  }

  .task-checkbox[data-state="canceled"] {
    color: var(--nk-amber);
  }

  .task-checkbox[data-state="canceled"]::before {
    border-color: var(--nk-amber);
  }

  @media (pointer: coarse) {
    .task-comment-text,
    .task-comment-toggle,
    .task-comment-add {
      position: relative;
    }

    .task-comment {
      --room-below: 15px;
    }

    :global(li:last-child) > .task-item-row > .task-body > .task-comment {
      --room-below: 14px;
      padding-bottom: 4px;
    }

    .task-comment-text::after,
    .task-comment-toggle::after,
    .task-comment-add::after {
      content: "";
      position: absolute;
      z-index: 1;
      left: 0;
      right: 0;
    }

    .task-comment-text::after {
      top: -1.5px;
      bottom: calc(var(--room-below) * -1);
    }

    .task-comment-text:has(+ .task-comment-toggle)::after {
      bottom: 0;
    }

    .task-comment-toggle::after {
      top: -2px;
      bottom: calc(var(--room-below) * -1 - 1px);
    }

    .task-comment-add::after {
      top: -4px;
      bottom: calc(var(--room-below) * -1);
    }
  }

  .task-body {
    flex: 1;
    min-width: 0;
    white-space: normal;
  }

  .task-content-slot {
    min-width: 0;
    white-space: pre-wrap;
  }

  .task-comment {
    margin-top: 2px;
    padding-left: 2px;
  }

  .task-comment-text {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    text-align: left;
    font-style: italic;
    font-size: 0.9em;
    color: rgb(255 255 255 / 0.62);
    cursor: text;
  }

  .task-comment-icon {
    width: 14px;
    height: 14px;
    flex-shrink: 0;
    margin-top: 0.25em;
  }

  .task-comment-toggle,
  .task-comment-add {
    font-style: italic;
    font-size: 0.85em;
    color: rgb(255 255 255 / 0.5);
    cursor: pointer;
  }

  .task-comment-toggle:hover,
  .task-comment-add:hover {
    color: rgb(255 255 255 / 0.62);
  }

  .task-comment-input {
    width: 100%;
    resize: none;
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 8px;
    padding: 6px 8px;
    font-style: italic;
    font-size: 0.9em;
    color: rgb(255 255 255 / 0.9);
    outline: none;
  }

  .task-comment-input:focus {
    border-color: var(--nk-amber);
  }

  .task-repeat-pill {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-top: 0.2em;
    padding: 1px 8px;
    border: 1px solid var(--nk-hairline);
    border-radius: 999px;
    font-size: 0.75em;
    color: rgb(255 255 255 / 0.9);
    user-select: none;
  }
</style>
