<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { activity } from "$lib/runes/activity.svelte";
  import { isNoticeUndoShortcut } from "$lib/activity/keyboard";
  import { startActivityListeners } from "$lib/activity/listeners";
  import ImportProgress from "./ImportProgress.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import { close } from "$lib/assets/icons";
  import { lotus } from "./Shell/lotusState.svelte";
  import { outsideReaction } from "$lib/utils/focusEvents";
  import { noticeFlight } from "./Shell/motion";
  import { shellUi } from "./Shell/panelState.svelte";
  import { avoidNoticeOverlap } from "$lib/utils/noticePlacement";

  let details = $state<string | null>(null);
  let noticeElement = $state<HTMLDivElement>();
  const currentId = $derived(activity.current?.id);
  const anchor = $derived(
    shellUi.titleRows > 0 ? "row" : shellUi.docks > 0 ? "dock" : "page",
  );
  const chipped = $derived(lotus.view.chip !== null);

  function pauseInBackground() {
    const event = activity.current;
    if (event)
      activity.pause(
        event.id,
        "background",
        document.hidden || !document.hasFocus(),
      );
  }

  $effect(() => {
    const id = currentId;
    const element = noticeElement;
    if (!id || !element) return;
    untrack(() => {
      pauseInBackground();
      activity.pause(id, "hover", element.matches(":hover"));
      activity.pause(id, "focus", element.contains(document.activeElement));
    });
  });

  onMount(() => {
    void activity.init();
    const stop = startActivityListeners();
    return () => {
      void stop.then(cleanup => {
        cleanup();
        activity.dispose();
      });
      activity.dispose();
    };
  });

  function focusOut(
    event: FocusEvent & { currentTarget: EventTarget & HTMLDivElement },
    id: string,
  ) {
    if (
      !(event.relatedTarget instanceof Node) ||
      !event.currentTarget.contains(event.relatedTarget)
    )
      activity.pause(id, "focus", false);
  }

  function keydown(event: KeyboardEvent) {
    const target = event.target;
    const editing =
      target instanceof Element &&
      !!target.closest(
        "input, textarea, [contenteditable=true], [role=textbox]",
      );
    if (!isNoticeUndoShortcut(event, editing)) return;
    if (!activity.hasUndo) return;
    event.preventDefault();
    void activity.undo();
  }
</script>

<svelte:window
  onkeydown={keydown}
  onblur={pauseInBackground}
  onfocus={pauseInBackground}
/>
<svelte:document onvisibilitychange={pauseInBackground} />

<div
  {@attach avoidNoticeOverlap}
  class="stage pointer-events-none fixed z-9998 flex px-4"
  data-anchor={anchor}
  data-chip={chipped}
  data-covered={shellUi.panel === "lotus"}
>
  <div class="notice-stack flex max-w-full flex-col items-center gap-2">
    {#each activity.work.filter(work => work.kind === "import") as work (work.id)}
      <ImportProgress {work} />
    {/each}
    <div
      class="notice-region max-w-full"
      aria-label="Notices"
      role="status"
      aria-live="polite"
      aria-atomic="true"
    >
      {#if activity.current}
        {@const event = activity.current}
        <div
          bind:this={noticeElement}
          class="notice pointer-events-auto flex max-w-lg min-w-0 items-center gap-3 rounded-3xl border border-(--nk-hairline) py-1 pl-4 text-sm text-white/90"
          class:pr-2={event.kind !== "note"}
          class:pr-4={event.kind === "note"}
          transition:noticeFlight
          role="group"
          aria-label={event.kind === "error"
            ? "Error notice"
            : event.kind === "undo"
              ? "Undo notice"
              : "Notice"}
          data-notice-kind={event.kind}
          data-notice-id={event.id}
          onpointerenter={() => activity.pause(event.id, "hover", true)}
          onpointerleave={() => activity.pause(event.id, "hover", false)}
          onfocusin={outsideReaction(() =>
            activity.pause(event.id, "focus", true),
          )}
          onfocusout={outsideReaction(e => focusOut(e, event.id))}
        >
          {#if event.kind === "error"}<span
              class="size-1.5 shrink-0 rounded-full bg-red-400"
              aria-hidden="true"
            ></span>{/if}
          <div class="min-w-0 flex-1 py-2">
            <p class="leading-5 break-words">{event.title}</p>
            {#if details === event.id}
              <p
                class="mt-2 max-h-[40vh] overflow-auto text-xs leading-5 whitespace-pre-wrap text-white/62"
              >
                {event.detail ||
                  "Try the action again. If it keeps failing, save diagnostics from Settings → About."}
              </p>
            {/if}
          </div>
          {#if activity.queued > 0}<span
              class="text-xs text-white/62"
              aria-label={`${activity.queued} more notices`}
              >+{activity.queued}</span
            >{/if}
          {#if event.kind === "undo"}
            <button
              type="button"
              class="action"
              disabled={activity.busy(event.id)}
              onclick={() => activity.undo(event.id)}
              >{activity.busy(event.id) ? "Undoing" : "Undo"}</button
            >
          {:else if event.fix?.href}
            <a
              class="action"
              href={event.fix.href}
              onclick={() => activity.markSeen([event.id])}>{event.fix.label}</a
            >
          {:else if event.fix?.label === "Details"}
            <button
              type="button"
              class="action"
              aria-expanded={details === event.id}
              onclick={() => {
                details = details === event.id ? null : event.id;
                activity.markSeen([event.id]);
              }}>Details</button
            >
          {:else}
            <button
              type="button"
              class="action"
              disabled={activity.busy(event.id)}
              onclick={() => activity.fix(event.id)}
              >{activity.busy(event.id) ? "Trying" : event.fix?.label}</button
            >
          {/if}
          {#if event.kind === "error"}
            <button
              type="button"
              class="flex size-11 shrink-0 items-center justify-center rounded-full text-white/62 hover:text-white focus-visible:outline-2 focus-visible:outline-(--nk-cyan)"
              aria-label="Dismiss notice"
              onclick={() => activity.dismiss(event.id)}
              ><Icon icon={close} class="size-4" /></button
            >
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .notice-region:empty {
    position: absolute;
  }

  .stage[data-anchor="page"],
  .stage[data-anchor="dock"] {
    right: 0;
    bottom: max(
      var(--shell-stack-bottom, 0px) + var(--shell-tokens-height, 0px) + 1rem,
      var(--app-keyboard-overlap-height, 0px) + 1rem
    );
    left: 0;
    justify-content: center;
  }

  .stage[data-anchor="dock"][data-chip="true"] {
    bottom: max(
      var(--shell-stack-bottom, 0px) + var(--shell-tokens-height, 0px) + 3.75rem,
      var(--app-keyboard-overlap-height, 0px) + 1rem
    );
  }

  .stage[data-anchor="row"] {
    top: 54px;
    right: 0;
    left: 0;
    justify-content: flex-end;
    padding-right: 12px;
  }

  .stage[data-anchor="row"] .notice-stack {
    align-items: flex-end;
  }

  .stage[data-covered="true"] .notice,
  .stage[data-covered="true"] :global(.import-progress) {
    opacity: 0;
    pointer-events: none;
    transition: none;
  }

  .notice {
    transition: opacity 180ms ease 240ms;
    background:
      linear-gradient(var(--nk-surface), var(--nk-surface)), var(--nk-base);
    box-shadow: 0 14px 32px -12px rgb(0 0 0 / 0.85);
  }
  .action {
    display: inline-flex;
    min-height: 44px;
    flex-shrink: 0;
    align-items: center;
    border-radius: 999px;
    padding: 0 12px;
    color: var(--nk-cyan);
  }
  .action:hover {
    background: rgb(255 255 255 / 0.06);
  }
  .action:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }
  .action:disabled {
    opacity: 0.6;
  }
</style>
