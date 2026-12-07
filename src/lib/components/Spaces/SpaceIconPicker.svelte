<script lang="ts">
  import { tick } from "svelte";
  import { useLayer } from "$lib/runes/layers.svelte";

  const EMOJI = [
    "🌊",
    "🏯",
    "🌿",
    "🏔️",
    "📖",
    "☕",
    "🎞️",
    "🏠",
    "✈️",
    "🌸",
    "🎧",
    "🍜",
    "🔥",
    "🌙",
    "🧶",
    "📷",
  ];

  let {
    open,
    icon,
    onpick,
    onclose,
  }: {
    open: boolean;
    icon: string;
    onpick: (icon: string) => void;
    onclose: () => void;
  } = $props();

  let tab = $state<"emoji" | "label">("emoji");
  let label = $state("");
  let pop = $state<HTMLDivElement>();

  useLayer(
    "menu",
    () => open,
    () => onclose(),
  );

  $effect(() => {
    if (open)
      void tick().then(() =>
        pop
          ?.querySelector<HTMLElement>('[aria-selected="true"]')
          ?.focus({ preventScroll: true }),
      );
  });

  function setLabel() {
    const value = label.trim().slice(0, 8);
    if (value) onpick(value);
  }
</script>

{#if open}
  <div bind:this={pop} class="pop" role="dialog" aria-label="Icon">
    <p class="nk-body mb-2.5">Pick an emoji to represent this space.</p>
    <div
      role="tablist"
      class="mb-3 flex gap-0.5 rounded-(--nk-radius-inner) bg-white/6 p-0.5"
    >
      {#each [["emoji", "Emoji"], ["label", "Label"]] as [id, text] (id)}
        <button
          type="button"
          role="tab"
          aria-selected={tab === id}
          onclick={() => (tab = id as typeof tab)}
          class="min-h-11 flex-1 cursor-pointer rounded-[5px] text-[0.8125rem] transition-colors outline-none focus-visible:ring-2 focus-visible:ring-(--nk-cyan) {tab ===
          id
            ? 'bg-white/14 text-white'
            : 'text-white/55 hover:text-white/85'}">{text}</button
        >
      {/each}
    </div>
    {#if tab === "emoji"}
      <div class="grid grid-cols-[repeat(auto-fill,minmax(2.75rem,1fr))] gap-1">
        {#each EMOJI as emoji (emoji)}
          <button
            type="button"
            aria-label={emoji}
            aria-pressed={icon === emoji}
            onclick={() => onpick(emoji)}
            class="grid h-11 cursor-pointer place-items-center rounded-(--nk-radius-inner) text-[1.2rem] transition-colors outline-none hover:bg-white/10 focus-visible:ring-2 focus-visible:ring-(--nk-cyan) {icon ===
            emoji
              ? 'bg-white/14'
              : ''}">{emoji}</button
          >
        {/each}
      </div>
    {:else}
      <input
        bind:value={label}
        maxlength="8"
        placeholder="Emoji or short label"
        aria-label="Emoji or short label"
        oninput={setLabel}
        class="min-h-11 w-full rounded-(--nk-radius-inner) border border-white/10 bg-white/5 px-3 text-[0.875rem] text-white/90 outline-none placeholder:text-white/50 focus:border-(--nk-cyan)"
      />
    {/if}
  </div>
{/if}

<style>
  .pop {
    margin-top: 10px;
    width: 100%;
    padding: 14px;
    border-radius: var(--nk-radius-card);
    background: #12141a;
    border: 1px solid rgb(150 190 220 / 0.16);
    box-shadow: 0 24px 48px -16px rgb(0 0 0 / 0.8);
  }
</style>
