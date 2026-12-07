<script lang="ts">
  import githubLogo from "$lib/assets/links/github.png";
  import steamLogo from "$lib/assets/links/steam.png";
  import Icon from "$lib/components/Icon.svelte";
  import { link as linkIcon } from "$lib/assets/icons";
  import { domainHue } from "./facts";
  import type { LinkSite } from "./types";

  let {
    site,
    domain,
    size = 18,
  }: { site: LinkSite; domain: string; size?: number } = $props();

  const hue = $derived(domainHue(domain));
  const initial = $derived(
    domain
      .replace(/^www\./, "")
      .charAt(0)
      .toUpperCase(),
  );
</script>

<span
  class="mark"
  style:--size="{size}px"
  style:--hue={hue}
  data-site={site}
  aria-hidden="true"
>
  {#if site === "github"}
    <img src={githubLogo} alt="" />
  {:else if site === "steam"}
    <img src={steamLogo} alt="" />
  {:else if site === "myanimelist"}
    <span class="letters mal">MAL</span>
  {:else if site === "wikipedia"}
    <span class="letters wiki">W</span>
  {:else if domain}
    <span class="letters generic">{initial}</span>
  {:else}
    <Icon icon={linkIcon} class="size-full" />
  {/if}
</span>

<style>
  .mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: var(--size);
    height: var(--size);
    overflow: hidden;
    border-radius: 5px;
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    border-radius: 50%;
  }

  .letters {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    font-size: calc(var(--size) * 0.58);
    font-weight: 700;
    line-height: 1;
    color: white;
  }

  .mal {
    font-size: calc(var(--size) * 0.36);
    font-weight: 800;
    background: #2e51a2;
  }

  .wiki {
    font-family: var(--font-serif);
    font-size: calc(var(--size) * 0.78);
    font-weight: 400;
    color: #f4f1e8;
    background: #3b3a37;
  }

  .generic {
    background: hsl(var(--hue) 28% 32%);
  }
</style>
