<script lang="ts">
  import { tick, untrack } from "svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { savableUrl } from "$lib/links/savableUrl";

  let {
    initialUrl,
    onSave,
    onClose,
  }: {
    initialUrl: string;
    onSave: (url: string) => void;
    onClose: () => void;
  } = $props();

  let text = $state(untrack(() => initialUrl));
  let input = $state<HTMLInputElement>();

  const url = $derived(savableUrl(text));
  const invalid = $derived(text.trim().length > 0 && !url);

  useLayer(
    "modal",
    () => true,
    () => onClose(),
  );

  $effect(() => {
    void tick().then(() => {
      input?.focus({ preventScroll: true });
      input?.select();
    });
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!url) return;
    onSave(url);
    onClose();
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
  class="fixed inset-0 z-60 flex items-start justify-center bg-black/70 p-4 pt-[16vh] backdrop-blur-md"
  role="dialog"
  aria-modal="true"
  aria-label="Save link"
  tabindex="-1"
  onclick={event => event.target === event.currentTarget && onClose()}
>
  <form
    class="w-full max-w-md rounded-3xl border border-white/8 bg-[rgba(6,8,12,0.96)] p-5 shadow-2xl"
    onsubmit={submit}
  >
    <h2 class="text-sm font-medium text-white/85">Save link</h2>
    <p class="mt-1 text-xs text-white/50">
      Paste or type the address of a page.
    </p>
    <input
      bind:this={input}
      bind:value={text}
      type="url"
      inputmode="url"
      autocomplete="off"
      autocapitalize="off"
      spellcheck="false"
      placeholder="https://"
      aria-label="Link address"
      aria-invalid={invalid}
      class="mt-4 min-h-11 w-full rounded-xl border border-white/10 bg-black/20 px-4 py-2.5 text-sm text-white placeholder-white/40 transition-colors focus:border-(--nk-cyan)/50 focus:outline-none"
    />
    {#if invalid}
      <p class="mt-2 text-xs text-white/60" role="status">
        Use a full web address that starts with http:// or https://.
      </p>
    {/if}
    <div class="mt-4 flex justify-end gap-2">
      <button
        type="button"
        onclick={onClose}
        class="min-h-11 rounded-xl border border-white/8 px-4 text-sm text-white/60 transition-colors hover:border-white/15 hover:text-white/85"
      >
        Cancel
      </button>
      <button
        type="submit"
        disabled={!url}
        class="min-h-11 rounded-xl bg-(--nk-cyan) px-5 text-sm font-medium text-zinc-950 transition-opacity disabled:cursor-not-allowed disabled:opacity-40"
      >
        Save link
      </button>
    </div>
  </form>
</div>
