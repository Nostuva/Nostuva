<script lang="ts">
  import { activity } from "$lib/runes/activity.svelte";
  import {
    FALLBACK_DETAIL,
    metaLine,
    rowAction,
    workLine,
    type ActivityRow,
  } from "./activityRows";

  let {
    row,
    now,
    expanded,
    onToggleDetails,
    onGo,
  }: {
    row: ActivityRow;
    now: number;
    expanded: boolean;
    onToggleDetails: (id: string) => void;
    onGo: (href: string) => void;
  } = $props();

  const event = $derived(row.type === "event" ? row.event : null);
  const busy = $derived(event ? activity.busy(event.id) : false);
  const action = $derived(
    event
      ? rowAction(event, {
          canUndo: activity.canUndo(event.id),
          canFix: activity.canFix(event.id),
          busy,
        })
      : null,
  );

  function link(href: string) {
    if (event) activity.markSeen([event.id]);
    onGo(href);
  }
</script>

{#if row.type === "work"}
  <li class="row" data-activity-work={row.id}>
    <div class="line">
      <div class="text">
        <p class="title">{row.job.label}</p>
        <p class="meta">{workLine(row.job)}</p>
      </div>
    </div>
    <span
      class="bar"
      class:known={row.job.progress !== null}
      style:--progress={`${(row.job.progress ?? 0) * 100}%`}
    ></span>
  </li>
{:else if event}
  <li
    class="row"
    data-activity-id={event.id}
    data-kind={event.kind}
    data-unseen={event.kind === "error" && !event.seen}
  >
    {#if row.group}<p class="group">{row.group}</p>{/if}
    <div class="line" data-focus-row tabindex="-1">
      <div class="text">
        <p class="title">
          {#if event.kind === "error" && !event.resolved}<span
              class="mark"
              aria-hidden="true"
            ></span>{/if}<span class="words">{event.title}</span>
        </p>
        <p class="meta">{metaLine(event, now)}</p>
      </div>
      {#if action?.kind === "undo"}
        <button
          type="button"
          class="action"
          aria-disabled={busy}
          onclick={() => !busy && activity.undo(event.id)}
          >{busy ? "Undoing" : "Undo"}</button
        >
      {:else if action?.kind === "link"}
        <button type="button" class="action" onclick={() => link(action.href)}
          >{action.label}</button
        >
      {:else if action?.kind === "run"}
        <button
          type="button"
          class="action"
          aria-disabled={busy}
          onclick={() => !busy && activity.fix(event.id)}
          >{busy ? "Trying" : action.label}</button
        >
      {:else if action?.kind === "details"}
        <button
          type="button"
          class="action"
          aria-expanded={expanded}
          onclick={() => {
            onToggleDetails(event.id);
            activity.markSeen([event.id]);
          }}>Details</button
        >
      {/if}
    </div>
    {#if expanded}
      <p class="detail">{event.detail || FALLBACK_DETAIL}</p>
    {/if}
  </li>
{/if}

<style>
  .row {
    position: relative;
    list-style: none;
  }

  .group {
    height: var(--lotus-group);
    padding: 8px 12px 0;
    font-size: 12px;
    line-height: 16px;
    color: rgb(255 255 255 / 0.5);
  }

  .line {
    display: flex;
    height: var(--lotus-activity);
    align-items: center;
    gap: 8px;
    padding: 0 4px 0 12px;
    outline: none;
  }

  .line:focus-visible {
    border-radius: 12px;
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .text {
    min-width: 0;
    flex: 1;
  }

  .title {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 8px;
    font-size: 14px;
    line-height: 20px;
    color: rgb(255 255 255 / 0.9);
  }

  .words {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mark {
    width: 6px;
    height: 6px;
    flex: none;
    border-radius: 9999px;
    background: #f87171;
  }

  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    line-height: 16px;
    color: rgb(255 255 255 / 0.5);
  }

  .action {
    display: inline-flex;
    min-height: 44px;
    flex: none;
    align-items: center;
    border-radius: 9999px;
    padding: 0 12px;
    font-size: 14px;
    color: var(--nk-cyan);
  }

  @media (hover: hover) {
    .action:hover:not([aria-disabled="true"]) {
      background: rgb(255 255 255 / 0.06);
    }
  }

  .action:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .action[aria-disabled="true"] {
    color: rgb(255 255 255 / 0.5);
  }

  .detail {
    height: calc(var(--lotus-detail) - 8px);
    margin: 0 12px 8px;
    border-radius: 10px;
    background: rgb(255 255 255 / 0.04);
    padding: 8px 10px;
    overflow-y: auto;
    font-size: 12px;
    line-height: 18px;
    white-space: pre-wrap;
    color: rgb(255 255 255 / 0.62);
    scrollbar-width: thin;
  }

  .bar {
    position: absolute;
    right: 12px;
    bottom: 0;
    left: 12px;
    height: 2px;
    border-radius: 9999px;
    background: rgb(255 255 255 / 0.08);
  }

  .bar.known::after {
    display: block;
    width: var(--progress);
    height: 100%;
    border-radius: inherit;
    background: var(--nk-cyan);
    content: "";
  }
</style>
