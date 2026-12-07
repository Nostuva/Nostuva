<script lang="ts">
  import { Icon } from "$components";
  import { arrowLeft } from "$icons";
  import { SETTINGS_INDEX } from "$lib/settings/places";
  import { returnToSettingsIndex } from "./indexReturn";

  let { class: className = "" }: { class?: string } = $props();
</script>

<a
  href={SETTINGS_INDEX}
  onclick={returnToSettingsIndex}
  class="nk-meta -ml-1 inline-flex min-h-11 items-center gap-1.5 rounded px-1 transition-colors hover:text-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan) {className}"
>
  <Icon icon={arrowLeft} class="size-4 text-(--nk-cyan)" />
  Settings
</a>
