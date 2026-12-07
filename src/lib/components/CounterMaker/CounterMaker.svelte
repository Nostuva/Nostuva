<script lang="ts">
  import { onMount, tick } from "svelte";
  import { MediaQuery } from "svelte/reactivity";
  import { memoryStore } from "$lib/memoryStore";
  import { beforeNavigate, goto } from "$app/navigation";
  import { error as logError, info } from "@tauri-apps/plugin-log";
  import { Icon } from "$components";
  import { close } from "$icons";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import { localDateString } from "$lib/db/counters";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { notice } from "$runes";
  import type { CounterKind, CreateCounterInput } from "$lib/types/counters";
  import { goBack, replaceCurrentEntry } from "$lib/utils/navigationHistory";
  import { noticeKeepout } from "$lib/utils/noticePlacement";
  import DateRows from "./DateRows.svelte";
  import KindSwitch from "./KindSwitch.svelte";
  import MakerStage from "./MakerStage.svelte";
  import {
    creationInput,
    draftMeta,
    isStartable,
    needsDiscardAsk,
    openingDraft,
    type CounterDraft,
    type DateFieldName,
  } from "./model";

  interface PendingExit {
    url: URL | null;
    delta: number;
  }

  let {
    create,
    hrefFor = (id: string) => `/${id}`,
  }: {
    create: (input: CreateCounterInput) => Promise<string>;
    hrefFor?: (id: string) => string;
  } = $props();

  const store = memoryStore();
  const wide = new MediaQuery("(min-width: 1024px)");
  const STAGE_SHARE_DVH = 55;
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const todayIso = localDateString(new Date());

  let draft = $state<CounterDraft>(openingDraft(todayIso));
  let openDate = $state<DateFieldName | null>(wide.current ? "target" : null);
  let innerWidth = $state(window.innerWidth);
  let innerHeight = $state(window.innerHeight);
  let creating = $state(false);
  let createdId = $state<string | null>(null);
  let asking = $state(false);
  let leaving = false;
  let pending: PendingExit = { url: null, delta: 0 };

  const pageSize = $derived({ w: innerWidth, h: innerHeight });
  const sceneInsets = $derived(
    wide.current
      ? { bottom: "0px", left: "26.5rem" }
      : { bottom: `${100 - STAGE_SHARE_DVH}dvh` },
  );
  const meta = $derived(draftMeta(draft, timezone));
  const startable = $derived(isStartable(draft));
  const askedTitle = $derived(draft.title.trim());

  useLayer(
    "sheet",
    () => asking,
    () => keepEditing(),
  );

  beforeNavigate(navigation => {
    if (leaving || creating || navigation.willUnload) return;
    if (!needsDiscardAsk(draft)) return;
    navigation.cancel();
    pending =
      navigation.type === "popstate"
        ? { url: null, delta: navigation.delta ?? 0 }
        : { url: navigation.to?.url ?? null, delta: 0 };
    void askToDiscard();
  });

  onMount(() => {
    if (wide.current) void focusTitle();
  });

  async function focusTitle() {
    await tick();
    requestAnimationFrame(() =>
      Array.from(
        document.querySelectorAll<HTMLTextAreaElement>("[data-maker-title]"),
      )
        .at(-1)
        ?.focus({ preventScroll: true }),
    );
  }

  async function askToDiscard() {
    asking = true;
    await tick();
    document.querySelector<HTMLElement>("[data-keep-editing]")?.focus();
  }

  async function keepEditing() {
    asking = false;
    pending = { url: null, delta: 0 };
    await tick();
    const next = wide.current ? "[data-maker-title]" : "[data-maker-start]";
    document.querySelector<HTMLElement>(next)?.focus({ preventScroll: true });
  }

  function leave() {
    leaving = true;
    asking = false;
    if (pending.delta !== 0) history.go(pending.delta);
    else if (pending.url) void goto(pending.url);
    else void goBack("/");
    pending = { url: null, delta: 0 };
  }

  function requestLeave() {
    if (creating) return;
    if (needsDiscardAsk(draft)) void askToDiscard();
    else leave();
  }

  function chooseKind(kind: CounterKind) {
    if (kind === draft.kind) return;
    draft.kind = kind;
    openDate =
      wide.current && kind === "decrease" && !draft.targetDate
        ? "target"
        : null;
  }

  function chooseStart(iso: string) {
    draft.startDate = iso;
  }

  function chooseTarget(iso: string) {
    draft.targetDate = iso;
  }

  async function start() {
    if (creating) return;
    if (!startable) {
      openDate = "target";
      return;
    }
    creating = true;
    try {
      if (!store.sealed) info(`Creating counter kind=${draft.kind}`);
      const memoryId = await create(creationInput(draft, todayIso, timezone));
      leaving = true;
      createdId = memoryId;
      await tick();
      await replaceCurrentEntry(hrefFor(memoryId));
    } catch (e) {
      leaving = false;
      const message = e instanceof Error ? e.message : String(e);
      logError(
        store.sealed
          ? "Protected counter creation failed"
          : `Counter creation failed: ${message}`,
      );
      notice.error(
        "Couldn't create the counter",
        store.sealed ? undefined : message,
      );
    } finally {
      creating = false;
    }
  }

  function submitFromTitle() {
    if (startable) void start();
    else openDate = "target";
  }
</script>

<svelte:window bind:innerWidth bind:innerHeight />

<div
  class="maker"
  data-wide={wide.current}
  data-kind={draft.kind}
  style:--stage-share="{STAGE_SHARE_DVH}dvh"
  style:--main-width={sceneInsets.left}
  style:--scene-inset-bottom={sceneInsets.bottom}
  style:--scene-inset-left={sceneInsets.left}
>
  <section class="stage" aria-label="Counter preview">
    <MakerStage
      {meta}
      bind:title={draft.title}
      onsubmit={submitFromTitle}
      onescape={requestLeave}
      strip={wide.current}
      {pageSize}
      framed={wide.current}
      handoff={createdId}
      insets={sceneInsets}
    />
    {#if !wide.current}
      <button
        type="button"
        class="close"
        aria-label="Cancel"
        onclick={requestLeave}
      >
        <Icon icon={close} class="size-5" />
      </button>
    {/if}
  </section>

  <aside class="controls" aria-label="New counter">
    <div class="column">
      {#if wide.current}
        <header class="top">
          <h1 class="nk-title text-[1.5rem]">New counter</h1>
          <button type="button" class="cancel" onclick={requestLeave}>
            Cancel
            <kbd>Esc</kbd>
          </button>
        </header>
      {:else}
        <h1 class="sr-only">New counter</h1>
      {/if}

      <KindSwitch
        kind={draft.kind}
        onchange={chooseKind}
        onpointerpick={() => wide.current && void focusTitle()}
      />

      <DateRows
        {draft}
        {todayIso}
        inline={wide.current}
        bind:open={openDate}
        onstart={chooseStart}
        ontarget={chooseTarget}
      />
    </div>

    <footer class="start">
      <div
        {@attach asking ? noticeKeepout : undefined}
        hidden={!asking}
        inert={!asking}
        role="alertdialog"
        aria-labelledby="discard-question"
      >
        <div class="ask">
          <p id="discard-question">Discard “{askedTitle}”?</p>
          <div class="ask-actions">
            <Btn kind="ghost" data-keep-editing onclick={keepEditing}>
              Keep editing
            </Btn>
            <Btn kind="danger" onclick={leave}>Discard</Btn>
          </div>
        </div>
      </div>
      <div hidden={asking} inert={asking}>
        <Btn
          kind="primary"
          data-maker-start
          class={["w-full", !startable && "opacity-60"]}
          aria-disabled={!startable}
          disabled={creating}
          onclick={start}
        >
          Start
        </Btn>
      </div>
    </footer>
  </aside>
</div>

<style>
  .maker {
    --places-ground: #0e1015;
    --places-edge: rgb(150 190 220 / 0.1);
    --sheet-lap: 1.25rem;
    --stage-pad-top: calc(var(--app-safe-area-top) + 3.5rem);
    --stage-pad-bottom: calc(var(--sheet-lap) + 1rem);
    position: relative;
    z-index: 1;
    display: grid;
    grid-template-rows: var(--stage-share) minmax(0, 1fr);
    height: 100dvh;
    overflow: hidden;
    color: rgb(255 255 255 / 0.9);
  }

  .stage {
    position: relative;
    grid-row: 1;
    min-width: 0;
    touch-action: pan-y;
  }

  .close {
    position: absolute;
    top: calc(var(--app-safe-area-top) + 0.5rem);
    left: max(0.75rem, var(--app-safe-area-left));
    z-index: 3;
    display: grid;
    place-items: center;
    width: 2.75rem;
    height: 2.75rem;
    border-radius: 999px;
    color: rgb(255 255 255 / 0.9);
    background: rgb(6 8 12 / 0.6);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.14);
    cursor: pointer;
  }

  .close:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  .controls {
    position: relative;
    z-index: 2;
    grid-row: 2;
    display: flex;
    flex-direction: column;
    min-width: 0;
    margin-top: calc(var(--sheet-lap) * -1);
    padding-bottom: var(--app-keyboard-inset-height, 0px);
    overflow: hidden;
    border-radius: 1.25rem 1.25rem 0 0;
    background: var(--places-ground);
    box-shadow:
      0 -1px 0 var(--places-edge),
      0 -16px 32px -16px rgb(0 0 0 / 0.7);
  }

  .column {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    gap: 1rem;
    padding: 1.25rem max(1.25rem, var(--app-safe-area-right)) 0.5rem
      max(1.25rem, var(--app-safe-area-left));
    overflow-y: auto;
    scroll-padding-block: 0.5rem;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: rgb(255 255 255 / 0.18) transparent;
  }

  .start {
    flex-shrink: 0;
    z-index: 1;
    padding: 1.5rem max(1.25rem, var(--app-safe-area-right))
      max(1rem, var(--app-safe-area-bottom))
      max(1.25rem, var(--app-safe-area-left));
    background: linear-gradient(
      to top,
      var(--places-ground) 72%,
      rgb(14 16 21 / 0)
    );
  }

  .ask {
    display: grid;
    gap: 0.75rem;
  }

  .ask p {
    margin: 0;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow-wrap: anywhere;
    font-size: 0.875rem;
    color: rgb(255 255 255 / 0.9);
  }

  .ask-actions {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.5rem;
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }

  .cancel {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 2.75rem;
    margin-right: -0.5rem;
    padding: 0 0.5rem;
    border-radius: var(--nk-radius-inner);
    font-size: var(--nk-text-meta);
    color: rgb(255 255 255 / 0.62);
    cursor: pointer;
    transition: color 150ms;
  }

  .cancel:hover {
    color: #fff;
  }

  .cancel:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  kbd {
    padding: 0.0625rem 0.375rem;
    border-radius: 4px;
    font: inherit;
    font-size: 0.6875rem;
    color: rgb(255 255 255 / 0.5);
    background: rgb(255 255 255 / 0.06);
  }

  @media (max-width: 1023.98px) {
    .maker[data-kind="decrease"] {
      --stage-pad-bottom: calc(var(--sheet-lap) + 3rem);
    }
  }

  @media (min-width: 1024px) {
    .maker {
      --sheet-lap: 0rem;
      --stage-pad-top: 4.5rem;
      --stage-pad-bottom: 4rem;
      grid-template-columns: var(--main-width) minmax(0, 1fr);
      grid-template-rows: minmax(0, 1fr);
    }

    .controls {
      grid-column: 1;
      grid-row: 1;
      margin-top: 0;
      border-radius: 0;
      border-right: 1px solid var(--places-edge);
      box-shadow: none;
    }

    .stage {
      grid-column: 2;
      grid-row: 1;
    }

    .column {
      padding: max(
          1rem,
          calc(var(--titlebar-overlay, 0px) + var(--app-top-gap))
        )
        1.5rem 0.5rem;
    }

    .start {
      padding: 1.5rem 1.5rem 2rem;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .cancel {
      transition: none;
    }
  }
</style>
