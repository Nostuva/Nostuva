<script lang="ts">
  import { curtainLevel } from "$lib/scene/room/interlude";
  import { sceneStage } from "$lib/scene/stage.svelte";

  interface Props {
    initial: boolean;
  }

  let { initial }: Props = $props();

  const INERT_FROM = 0.5;
  const UNANSWERED_MS = 15000;

  let unanswered = $state(false);

  $effect(() => {
    const timer = setTimeout(() => (unanswered = true), UNANSWERED_MS);
    return () => clearTimeout(timer);
  });

  const level = $derived(
    sceneStage.veilPublished
      ? curtainLevel(sceneStage.veil)
      : initial && !unanswered
        ? 1
        : 0,
  );
  const shut = $derived(level >= INERT_FROM);

  function toBody(node: HTMLElement) {
    document.body.appendChild(node);
    return () => node.remove();
  }

  $effect(() => {
    if (level <= 0) return;
    document.documentElement.toggleAttribute("data-room-black", true);
    return () =>
      document.documentElement.toggleAttribute("data-room-black", false);
  });

  const bars = (
    window as unknown as {
      NostuvaSystemBars?: { hide(): void; show(): void };
    }
  ).NostuvaSystemBars;

  $effect(() => {
    if (!bars || level < 1) return;
    const hide = () => bars.hide();
    hide();
    window.addEventListener("app:resume", hide);
    return () => {
      window.removeEventListener("app:resume", hide);
      bars.show();
    };
  });

  $effect(() => {
    if (!shut) return;
    const curtain = document.querySelector("[data-room-curtain]");
    const hidden = [...document.body.children].filter(
      element =>
        element !== curtain && element instanceof HTMLElement && !element.inert,
    ) as HTMLElement[];
    for (const element of hidden) {
      element.inert = true;
      element.setAttribute("aria-hidden", "true");
    }
    return () => {
      for (const element of hidden) {
        element.inert = false;
        element.removeAttribute("aria-hidden");
      }
    };
  });
</script>

{#if level > 0}
  <div
    class="curtain"
    data-room-curtain
    style:opacity={level}
    role="presentation"
    {@attach toBody}
  ></div>
{/if}

<style>
  :global(html[data-room-black]),
  :global(html[data-room-black] *) {
    scrollbar-width: none !important;
  }

  :global(html[data-room-black] ::-webkit-scrollbar) {
    display: none !important;
  }

  .curtain {
    position: fixed;
    inset: 0;
    z-index: 2147483000;
    background: #000;
    pointer-events: none;
    transition: none;
  }
</style>
