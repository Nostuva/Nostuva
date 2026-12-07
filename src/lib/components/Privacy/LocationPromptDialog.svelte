<script lang="ts">
  import type { Attachment } from "svelte/attachments";
  import { locationPrompt } from "$lib/privacy/locationPrompt.svelte";

  let { count }: { count: number } = $props();

  const many = $derived(count > 1);
  const title = $derived(
    many ? `${count} photos carry a location` : "This photo carries a location",
  );
  const note = $derived(
    many
      ? "They record where they were taken. Keep them as they are, or save them without the location. Nothing else about them changes."
      : "It records where the photo was taken. Keep it as it is, or save it without the location. Nothing else about it changes.",
  );
  let remember = $state(false);

  const focusOnMount: Attachment<HTMLButtonElement> = node => {
    node.focus();
  };

  const button =
    "inline-flex min-h-11 cursor-pointer items-center justify-center rounded-(--nk-radius-inner) px-4 text-[0.8125rem] font-medium transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)";
</script>

<div
  class="location-scrim fixed inset-0 z-[900] flex items-center justify-center bg-black/70 p-4"
  role="presentation"
  onpointerdown={event => {
    if (event.target === event.currentTarget) locationPrompt.dismiss();
  }}
>
  <div
    class="location-card w-full max-w-md rounded-(--nk-radius-card) border border-white/10 bg-[rgb(6_8_12/0.96)] p-5 shadow-2xl"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="location-prompt-title"
    aria-describedby="location-prompt-note"
  >
    <h2
      id="location-prompt-title"
      class="font-serif text-[1.25rem] leading-snug text-white/90"
    >
      {title}
    </h2>
    <p
      id="location-prompt-note"
      class="mt-2 text-[0.875rem] leading-snug text-white/65"
    >
      {note}
    </p>

    <label
      class="mt-4 flex min-h-11 cursor-pointer items-center gap-3 text-[0.875rem] text-white/80"
    >
      <input
        type="checkbox"
        bind:checked={remember}
        class="location-check size-5 shrink-0 cursor-pointer"
      />
      <span>Don't show again</span>
    </label>
    <p class="mt-0.5 pl-8 text-[0.75rem] leading-snug text-white/50">
      Your choice becomes the default. Change it in Settings, Privacy.
    </p>

    <div class="mt-5 flex flex-wrap items-center justify-between gap-2">
      <button
        type="button"
        onclick={() => locationPrompt.dismiss()}
        class="{button} text-white/60 hover:text-white/90"
      >
        Cancel
      </button>
      <div class="flex flex-wrap justify-end gap-2">
        <button
          type="button"
          onclick={() => locationPrompt.answer("keep", remember)}
          class="{button} border border-white/14 text-white/85 hover:border-white/30 hover:text-white"
        >
          Keep location
        </button>
        <button
          type="button"
          {@attach focusOnMount}
          onclick={() => locationPrompt.answer("remove", remember)}
          class="{button} bg-(--nk-cyan) text-zinc-950 hover:bg-(--nk-cyan-soft)"
        >
          Remove location
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .location-check {
    appearance: none;
    border: 1.5px solid rgb(255 255 255 / 0.4);
    border-radius: 4px;
    background: transparent;
    transition:
      background-color 150ms,
      border-color 150ms;
  }

  .location-check:hover {
    border-color: rgb(255 255 255 / 0.7);
  }

  .location-check:checked {
    border-color: var(--nk-cyan);
    background: var(--nk-cyan)
      url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20' fill='none' stroke='%2309090b' stroke-width='2.4' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m4.5 10.5 3.5 3.5 7.5-8'/%3E%3C/svg%3E")
      center / 100% no-repeat;
  }

  .location-check:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  .location-scrim {
    animation: location-fade 180ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  .location-card {
    animation: location-rise 220ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  @keyframes location-fade {
    from {
      opacity: 0;
    }
  }

  @keyframes location-rise {
    from {
      opacity: 0;
      transform: translate3d(0, 8px, 0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .location-scrim,
    .location-card {
      animation: none;
    }
  }
</style>
