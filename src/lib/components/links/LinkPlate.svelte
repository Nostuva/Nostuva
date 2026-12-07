<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { lock, star } from "$lib/assets/icons";
  import SiteMark from "./shared/SiteMark.svelte";
  import {
    aspectOf,
    clampAspect,
    compactNumber,
    domainHue,
    originName,
    statusLine,
  } from "./shared/facts";
  import type { CardProps } from "./shared/types";

  let { link, variant }: CardProps = $props();

  const compact = $derived(variant === "compact");
  const ratio = $derived.by(() => {
    const natural = aspectOf(link);
    if (natural === undefined) return undefined;
    return compact
      ? clampAspect(natural, 1.25, 1.9)
      : clampAspect(natural, 1, 2);
  });
  const status = $derived(statusLine(link));
  const busy = $derived(
    link.capture === "pending" || link.capture === "replacing",
  );
  const bare = $derived(
    !link.image &&
      !link.description &&
      !link.github &&
      !link.steam &&
      !link.anime &&
      !link.wikipedia,
  );
  const topLanguages = $derived(
    (link.github?.languages ?? []).slice(0, compact ? 1 : 2),
  );
  const sectionChips = $derived((link.wikipedia?.sections ?? []).slice(0, 3));
  const steamTags = $derived(
    (link.steam?.tags ?? []).slice(0, compact ? 0 : 3),
  );
  const animeLine = $derived(
    [
      link.anime?.format,
      link.anime?.episodes ? `${link.anime.episodes} eps` : undefined,
      link.anime?.studio,
    ]
      .filter(Boolean)
      .join(" · "),
  );
</script>

<article
  class="card"
  data-variant={variant}
  data-site={link.site}
  data-capture={link.capture}
  style:--hue={domainHue(link.domain)}
>
  {#if link.detailsPending && !link.image}
    <div
      class="skeleton"
      style:aspect-ratio={compact ? 1.6 : 1.8}
      aria-hidden="true"
    ></div>
  {:else if link.image && ratio}
    <div
      class="picture"
      style:aspect-ratio={ratio}
      data-replacing={link.capture === "replacing"}
    >
      <img src={link.image.src} alt="" decoding="async" />
    </div>
  {:else}
    <div class="wash" aria-hidden="true"></div>
  {/if}

  <div class="body">
    <p class="title" class:repo={link.site === "github"} data-bare={bare}>
      {link.site === "github" ? link.title.replace("/", "/​") : link.title}
    </p>

    {#if link.site === "github" && link.github}
      {#if link.github.languages.length}
        <div class="langs">
          {#if link.github.languages.every(language => language.share !== undefined)}
            <div class="langbar" aria-hidden="true">
              {#each link.github.languages as language (language.name)}
                <i
                  style:flex={language.share ?? 1}
                  style:background={language.color}
                ></i>
              {/each}
            </div>
          {/if}
          <p class="meta">
            {#each topLanguages as language, index (language.name)}{index
                ? " · "
                : ""}<i
                class="language-dot"
                style:background={language.color}
                aria-hidden="true"
              ></i>{language.name}
              {language.share === undefined ? "" : `${language.share}%`}{/each}
          </p>
        </div>
      {/if}
      {#if !compact && link.description}<p class="text">
          {link.description}
        </p>{/if}
    {:else if link.site === "steam" && link.steam}
      {#if link.steam.reviewSummary}
        <p class="meta">
          <span class="tone">{link.steam.reviewSummary}</span>
          {#if link.steam.reviewPercent !== undefined && !compact}<span>
              · {link.steam.reviewPercent}%</span
            >{/if}
        </p>
      {/if}
      {#if steamTags.length}
        <ul class="chips" aria-label="Steam tags">
          {#each steamTags as tag (tag)}<li>{tag}</li>{/each}
        </ul>
      {/if}
    {:else if link.site === "myanimelist" && link.anime}
      {#if animeLine}<p class="meta">{animeLine}</p>{/if}
      {#if !compact && link.description}<p class="text">
          {link.description}
        </p>{/if}
    {:else if link.site === "wikipedia" && link.wikipedia}
      {#if link.wikipedia.lead}<p class="text lead">
          {link.wikipedia.lead}
        </p>{/if}
      {#if !compact && sectionChips.length}
        <ul class="chips quiet" aria-label="Sections">
          {#each sectionChips as section (section)}<li>{section}</li>{/each}
        </ul>
      {/if}
    {:else if link.description}
      <p class="text">{link.description}</p>
    {/if}

    <div class="foot">
      <span class="origin">
        {#if link.capture === "manual"}
          <Icon icon={lock} class="size-3.5" />
        {:else}
          <SiteMark site={link.site} domain={link.domain} size={14} />
        {/if}
        <span class="domain">{originName(link)}</span>
      </span>
      {#if status}
        <span class="status" data-busy={busy}
          ><i aria-hidden="true"></i>{status}</span
        >
      {:else if link.github?.stars !== undefined}
        <span class="fact"
          ><Icon icon={star} class="size-3.5" />{compactNumber(
            link.github.stars,
          )}</span
        >
      {:else if link.steam?.price}
        <span class="fact">{link.steam.price}</span>
      {:else if link.anime?.score}
        <span class="fact"
          ><Icon icon={star} class="size-3.5" />{link.anime.score}</span
        >
      {/if}
    </div>
  </div>
</article>

<style>
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow: hidden;
    container-type: inline-size;
    color: rgb(255 255 255 / 0.62);
    background: var(--nk-surface);
    border: 1px solid var(--nk-hairline);
    border-radius: var(--nk-radius-card);
    box-shadow: var(--nk-shadow-card);
  }

  .card[data-variant="compact"] {
    border-radius: var(--nk-radius-compact);
  }

  .picture,
  .skeleton {
    position: relative;
    width: 100%;
    overflow: hidden;
    background: #0d141d;
  }

  .picture img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: 50% 24%;
  }

  .picture[data-replacing="true"] img {
    opacity: 0.55;
  }

  .skeleton {
    background: linear-gradient(100deg, #0d141d 30%, #16212e 50%, #0d141d 70%) 0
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

  .wash {
    height: 3px;
    background: linear-gradient(
      90deg,
      hsl(var(--hue) 40% 46% / 0.9),
      hsl(var(--hue) 40% 46% / 0)
    );
  }

  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 10px 12px 11px;
  }

  [data-variant="standard"] .body {
    gap: 7px;
    padding: 12px 14px 13px;
  }

  p,
  ul {
    margin: 0;
  }

  .title {
    display: -webkit-box;
    overflow: hidden;
    font-family: var(--font-serif);
    font-size: 0.9375rem;
    line-height: 1.22;
    color: rgb(255 255 255 / 0.92);
    overflow-wrap: anywhere;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  [data-variant="standard"] .title {
    font-size: 1.0625rem;
  }

  .title.repo {
    color: var(--nk-cyan-soft);
  }

  .title[data-bare="true"] {
    font-family: var(--font-sans);
    font-size: 0.8125rem;
    color: rgb(255 255 255 / 0.7);
    line-clamp: 3;
    -webkit-line-clamp: 3;
  }

  .text,
  .meta {
    font-size: var(--nk-text-meta);
    line-height: 1.4;
    color: rgb(255 255 255 / 0.55);
  }

  .text {
    display: -webkit-box;
    overflow: hidden;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  [data-variant="standard"] .text {
    line-clamp: 3;
    -webkit-line-clamp: 3;
  }

  [data-site="wikipedia"] .text.lead {
    line-clamp: 3;
    -webkit-line-clamp: 3;
  }

  [data-site="wikipedia"][data-variant="standard"] .text.lead {
    line-clamp: 4;
    -webkit-line-clamp: 4;
  }

  .tone {
    color: #66c0f4;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    max-height: 1.65rem;
    padding: 0;
    overflow: hidden;
    list-style: none;
  }

  .chips li {
    flex: none;
    padding: 2px 6px;
    font-size: 0.6875rem;
    line-height: 1.3;
    color: #67c1f5;
    white-space: nowrap;
    background: rgb(103 193 245 / 0.16);
    border-radius: 3px;
  }

  .chips.quiet li {
    color: rgb(255 255 255 / 0.6);
    background: none;
    border: 1px solid var(--nk-hairline);
    border-radius: 999px;
  }

  .langs {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .language-dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    margin-right: 4px;
    border-radius: 50%;
  }

  .langbar {
    display: flex;
    gap: 2px;
    height: 5px;
    overflow: hidden;
    border-radius: 3px;
  }

  .langbar i {
    display: block;
  }

  .foot {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
    min-width: 0;
    padding-top: 2px;
    margin-top: auto;
  }

  .origin {
    display: flex;
    gap: 6px;
    align-items: center;
    min-width: 0;
    color: rgb(255 255 255 / 0.5);
  }

  .domain {
    overflow: hidden;
    font-size: var(--nk-text-meta);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .fact {
    display: inline-flex;
    flex: none;
    gap: 3px;
    align-items: center;
    font-size: var(--nk-text-meta);
    font-variant-numeric: tabular-nums;
    color: rgb(255 255 255 / 0.78);
  }

  .status {
    display: inline-flex;
    flex: none;
    gap: 6px;
    align-items: center;
    font-size: 0.6875rem;
    color: rgb(255 255 255 / 0.66);
  }

  .status i {
    width: 6px;
    height: 6px;
    border: 1px solid rgb(255 255 255 / 0.5);
    border-radius: 50%;
  }

  .status[data-busy="true"] i {
    background: var(--nk-cyan);
    border-color: var(--nk-cyan);
    animation: beat 1.6s ease-in-out infinite;
  }

  @keyframes beat {
    50% {
      opacity: 0.25;
    }
  }

  @container (max-width: 190px) {
    .card:not([data-capture="ready"]) .status {
      flex-direction: row-reverse;
    }

    .card:not([data-capture="ready"]) .domain {
      display: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .skeleton,
    .status[data-busy="true"] i {
      animation: none;
    }
  }
</style>
