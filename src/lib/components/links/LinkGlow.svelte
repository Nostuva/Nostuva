<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { externalLink, lock } from "$lib/assets/icons";
  import SiteMark from "./shared/SiteMark.svelte";
  import {
    aspectOf,
    clampAspect,
    compactNumber,
    domainHue,
  } from "./shared/facts";
  import type { Snippet } from "svelte";
  import type { LinkView } from "./shared/types";

  let {
    link,
    captures,
    showTitle = true,
  }: { link: LinkView; captures: Snippet; showTitle?: boolean } = $props();

  interface Stat {
    value: string;
    label: string;
  }

  const stats = $derived.by<Stat[]>(() => {
    const out: Stat[] = [];
    const { github, steam, anime } = link;
    if (github?.stars !== undefined)
      out.push({ value: compactNumber(github.stars), label: "stars" });
    if (github?.languages[0]?.share !== undefined)
      out.push({
        value: `${Math.round(github.languages[0].share)}%`,
        label: github.languages[0].name,
      });
    if (steam?.reviewPercent !== undefined)
      out.push({ value: `${steam.reviewPercent}%`, label: "positive" });
    if (steam?.price) out.push({ value: steam.price, label: "price" });
    if (anime?.score) out.push({ value: anime.score, label: "score" });
    if (anime?.episodes)
      out.push({ value: `${anime.episodes}`, label: "episodes" });
    if (anime?.studio) out.push({ value: anime.studio, label: "studio" });
    return out;
  });

  const chips = $derived.by(() => {
    if (link.steam) return link.steam.tags;
    if (link.anime) return link.anime.genres;
    if (link.github)
      return link.github.languages.map(l =>
        l.share === undefined ? l.name : `${l.name} ${l.share}%`,
      );
    return link.wikipedia?.sections ?? [];
  });

  const ratio = $derived(clampAspect(aspectOf(link) ?? 1.6, 0.8, 1.9));
  const prose = $derived(link.wikipedia?.lead ?? link.description);
  const urlTitle = $derived(link.title.startsWith(link.domain));
  const reviewLine = $derived(link.steam?.reviewSummary);
</script>

<article
  class="page"
  data-capture={link.capture}
  style:--hue={domainHue(link.domain)}
>
  <div class="glow" aria-hidden="true">
    {#if link.image}
      <img src={link.image.src} alt="" />
    {/if}
  </div>

  <header class="hero">
    {#if link.detailsPending && !link.image}
      <div
        class="art skeleton"
        style:aspect-ratio="1.7"
        aria-hidden="true"
      ></div>
    {:else if link.image}
      <div class="art" style:aspect-ratio={ratio}>
        <img src={link.image.src} alt="" />
      </div>
    {:else}
      <div class="art field" style:aspect-ratio="2" aria-hidden="true">
        {#if link.capture === "manual"}<Icon
            icon={lock}
            class="size-10"
          />{:else}<SiteMark
            site={link.site}
            domain={link.domain}
            size={44}
          />{/if}
      </div>
    {/if}

    <div class="panel">
      <p class="source">
        <SiteMark site={link.site} domain={link.domain} size={16} />
        <span>{link.domain}</span>
        <span aria-hidden="true">·</span>
        <span>Saved {link.savedAt}</span>
        {#if link.inProtectedSpace}<Icon icon={lock} class="size-3.5" />{/if}
      </p>
      {#if showTitle}<h2 class:url={urlTitle}>{link.title}</h2>{/if}
      {#if reviewLine}<p class="review">{reviewLine}</p>{/if}
      {#if stats.length}
        <ul class="stats">
          {#each stats as stat (stat.label)}
            <li><b>{stat.value}</b><span>{stat.label}</span></li>
          {/each}
        </ul>
      {/if}
      {#if prose}<p class="prose">{prose}</p>{/if}
      {#if chips.length}
        <ul class="chips">
          {#each chips as chip (chip)}<li>{chip}</li>{/each}
        </ul>
      {/if}
      {#if link.tags.length}
        <ul class="tags" aria-label="Tags">
          {#each link.tags as tag (tag)}<li>{tag}</li>{/each}
        </ul>
      {/if}
      {#if /^https?:\/\//i.test(link.url)}
        <a
          class="open"
          href={link.url}
          target="_blank"
          rel="noopener noreferrer"
        >
          <Icon icon={externalLink} class="size-4" />
          Open in browser
        </a>
      {/if}
    </div>
  </header>

  {@render captures()}
</article>

<style>
  .page {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 22px;
    padding: 0 0 32px;
    color: rgb(255 255 255 / 0.72);
    container-type: inline-size;
    isolation: isolate;
  }

  .glow {
    position: absolute;
    inset: 0 0 auto;
    z-index: -1;
    height: 640px;
    overflow: hidden;
    pointer-events: none;
    background: radial-gradient(
      90% 70% at 30% 0%,
      hsl(var(--hue) 34% 22% / 0.7),
      transparent 70%
    );
    mask-image: linear-gradient(to bottom, black 35%, transparent);
  }

  .glow img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    filter: blur(70px) saturate(1.3) brightness(0.3);
    opacity: 0.7;
    transform: scale(1.4);
  }

  p,
  h2,
  ul {
    margin: 0;
  }

  .hero {
    display: grid;
    gap: 0;
  }

  .art {
    position: relative;
    width: 100%;
    max-height: 460px;
    overflow: hidden;
    background: #0b1018;
  }

  .art img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: 50% 22%;
  }

  .art.field {
    display: grid;
    place-items: center;
    color: rgb(255 255 255 / 0.6);
    background:
      radial-gradient(
        110% 80% at 20% 0%,
        hsl(var(--hue) 36% 28%),
        transparent 70%
      ),
      hsl(var(--hue) 26% 11%);
  }

  .skeleton {
    background: linear-gradient(100deg, #0b1018 30%, #172433 50%, #0b1018 70%) 0
      0 / 220% 100%;
    animation: sweep 1.8s ease-in-out infinite;
  }

  @keyframes sweep {
    from {
      background-position: 110% 0;
    }
    to {
      background-position: -110% 0;
    }
  }

  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 18px 16px 18px;
    margin: -28px 12px 0;
    background: var(--nk-surface-glass);
    backdrop-filter: blur(16px) saturate(1.2);
    border: 1px solid rgb(160 205 235 / 0.3);
    border-radius: 16px;
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.12),
      var(--nk-glow-cyan);
  }

  @container (min-width: 760px) {
    .hero {
      grid-template-columns: minmax(0, 1.05fr) minmax(0, 1fr);
      gap: 28px;
      align-items: center;
      padding: 28px 32px 0;
    }

    .art {
      border-radius: 16px;
      box-shadow: 0 30px 60px -28px rgb(0 0 0 / 0.9);
    }

    .panel {
      padding: 24px;
      margin: 0;
    }
  }

  .source {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    font-size: var(--nk-text-meta);
    color: rgb(255 255 255 / 0.55);
  }

  h2 {
    font-size: 1.625rem;
    line-height: 1.15;
    color: white;
    text-shadow: 0 1px 12px rgb(0 0 0 / 0.5);
    overflow-wrap: anywhere;
  }

  h2.url {
    font-family: var(--font-sans);
    font-size: 1rem;
    line-height: 1.4;
  }

  .review {
    font-size: 0.8125rem;
    color: #66c0f4;
  }

  .stats {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 22px;
    padding: 0;
    list-style: none;
  }

  .stats li {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .stats b {
    font-family: var(--font-serif);
    font-size: 1.375rem;
    font-weight: 400;
    line-height: 1.15;
    color: white;
  }

  .stats span {
    font-size: 0.6875rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: rgb(255 255 255 / 0.5);
  }

  .prose {
    font-size: 0.875rem;
    line-height: 1.55;
    color: rgb(255 255 255 / 0.74);
  }

  .chips,
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 0;
    list-style: none;
  }

  .chips li {
    padding: 3px 9px;
    font-size: 0.75rem;
    color: rgb(255 255 255 / 0.7);
    background: rgb(255 255 255 / 0.06);
    border-radius: 999px;
  }

  .tags li {
    padding: 3px 10px;
    font-size: var(--nk-text-meta);
    color: var(--nk-cyan-soft);
    background: rgb(60 140 190 / 0.22);
    border-radius: 999px;
  }

  .open {
    display: inline-flex;
    gap: 8px;
    align-items: center;
    justify-content: center;
    align-self: flex-start;
    min-height: 44px;
    padding: 0 18px;
    font-size: 0.8125rem;
    font-weight: 500;
    color: #06121a;
    text-decoration: none;
    background: var(--nk-cyan);
    border-radius: 999px;
  }

  @container (max-width: 759px) {
    .open {
      align-self: stretch;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .skeleton {
      animation: none;
    }
  }
</style>
