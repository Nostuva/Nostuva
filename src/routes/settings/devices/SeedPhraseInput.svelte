<script lang="ts">
  import { onDestroy } from "svelte";
  import {
    noteDeviceFocus,
    notePhrase,
  } from "$lib/components/Places/fx/signals.svelte";

  interface Props {
    id: string;
    label: string;
    value: string;
  }

  let { id, label, value = $bindable() }: Props = $props();

  onDestroy(() => {
    noteDeviceFocus(null);
    notePhrase("");
  });
</script>

<div>
  <label for={id} class="mb-2 block text-[0.9rem] font-medium text-white/90">
    {label}
  </label>
  <textarea
    {id}
    bind:value
    oninput={() => notePhrase(value)}
    onfocus={() => noteDeviceFocus("recovery")}
    onblur={() => noteDeviceFocus(null)}
    rows={3}
    class="w-full rounded-(--nk-radius-inner) border border-white/10 bg-white/5 px-3 py-2 text-[0.875rem] text-white/90 transition-colors outline-none placeholder:text-white/50 focus:border-(--nk-cyan)"
    placeholder="Enter your 24-word recovery phrase..."
    spellcheck={false}
    autocomplete="off"
    autocapitalize="off"></textarea>
</div>
