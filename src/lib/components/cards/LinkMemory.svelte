<script lang="ts">
	import MemoryShell from './MemoryShell.svelte';
	import { externalGlyph, linkGlyph, starGlyph } from './glyphs';
	import Icon from './Icon.svelte';
	import { steamReviewTone, type SteamDetails } from '$lib/memory/steam';
	import { articleOf } from '$lib/memory/wiki';

	interface Language {
		name: string;
		share: number;
		color: string;
	}

	interface Props {
		site?: 'generic' | 'github' | 'myanimelist' | 'steam' | 'wikipedia';
		variant?: 'standard' | 'compact' | 'node';
		surface?: 'glass';
		title: string;
		href?: string;
		domain?: string;
		image?: string;
		description?: string;
		logo?: string;
		stars?: string;
		languages?: Language[];
		meta?: string[];
		accent?: string;
		steam?: SteamDetails;
		steamPlacement?: 'capture';
		story?: string;
		snapshot?: string;
		snapshotCaption?: string;
		tags?: string[];
	}

	let {
		site = 'generic',
		variant = 'standard',
		surface,
		title,
		href,
		domain,
		image,
		description,
		logo,
		stars,
		languages = [],
		meta = [],
		accent,
		steam,
		steamPlacement,
		story,
		snapshot,
		snapshotCaption = 'Page as saved',
		tags
	}: Props = $props();

	const article = $derived(site === 'wikipedia' ? articleOf(title) : undefined);
</script>

{#snippet mark()}
	{#if logo}<img
			class="logo"
			src={logo}
			alt=""
			decoding="async"
		/>{:else if site === 'myanimelist'}<span class="mal" aria-hidden="true">MAL</span
		>{:else if site === 'wikipedia'}<span class="wiki" aria-hidden="true">W</span>{:else}<Icon
			icon={linkGlyph}
			size={16}
		/>{/if}
{/snippet}

<MemoryShell {variant} {surface} flush {tags}>
	<div class="link" data-site={site} data-variant={variant} data-steam-placement={steamPlacement}>
		{#if site === 'github'}
			<div class="pad">
				<div class="top">
					<span class="mark">{@render mark()}</span>
					{#if stars}<span class="nk-meta stars"><Icon icon={starGlyph} size={13} />{stars}</span
						>{/if}
				</div>
				<p class="repo">
					{#if href}<a {href}>{title.replace('/', '/\u200b')}</a>{:else}{title.replace(
							'/',
							'/\u200b'
						)}{/if}
				</p>
				{#if description}<p class="nk-body">{description}</p>{/if}
				{#each meta as line}<p class="nk-meta">{line}</p>{/each}
				<div class="tally">
					<div class="langbar" aria-hidden="true">
						{#each languages as l}<i style:flex={l.share} style:background={l.color}></i>{/each}
					</div>
					<ul class="langs">
						{#each languages as l}
							<li class="nk-meta"><i style:background={l.color}></i>{l.name} {l.share}%</li>
						{/each}
					</ul>
				</div>
			</div>
		{:else if site === 'myanimelist'}
			<div class="stack">
				<div class="cover fill">
					{#if image}<img src={image} alt="" decoding="async" />{/if}
					<span class="mark corner">{@render mark()}</span>
				</div>
				<div class="pad">
					<p class="nk-title big clamp">
						{#if href}<a {href}>{title}</a>{:else}{title}{/if}
					</p>
					{#each meta as line}<p class="nk-body">{line}</p>{/each}
				</div>
			</div>
		{:else if site === 'steam' && steamPlacement}
			<div class="listing">
				<div class="listing-top">
					{#if image}<img class="capsule" src={image} alt="" decoding="async" />{/if}
					<div class="listing-head">
						<p class="nk-title clamp">
							{#if logo}<img
									class="steam-mark"
									src={logo}
									alt=""
									decoding="async"
								/>{/if}{#if href}<a {href}>{title}</a>{:else}{title}{/if}
						</p>
						{#if steam}
							<p class="listing-review">
								<span class="steam-summary" data-tone={steamReviewTone(steam.reviewSummary)}
									>{steam.reviewSummary}</span
								>
								<span class="steam-muted">({steam.positivePercent}%)</span>
							</p>
						{/if}
					</div>
				</div>
				<div class="listing-meta steam-muted">
					{#each [...meta].reverse() as line}<p>{line}</p>{/each}
				</div>
				<div class="listing-foot">
					{#if steam}
						<ul class="steam-tags" aria-label="Steam user tags">
							{#each steam.tags.slice(0, 3) as tag}<li title={tag}>{tag}</li>{/each}
						</ul>
						<div class="steam-buy flex flex-none items-center gap-1.5 text-[#e5edf3]">
							{#if steam.price.discount_percent > 0}
								<span
									class="bg-[#4c6b22] px-1.5 py-1 text-[15px] leading-none font-bold text-[#beee11]"
									>-{steam.price.discount_percent}%</span
								>
							{/if}
							<div class="flex flex-col text-right text-[13px] leading-[1.2]">
								{#if steam.price.discount_percent > 0}<del class="steam-muted text-[10px]"
										>{steam.price.initial_formatted}</del
									>{/if}
								<span>{steam.price.final_formatted}</span>
							</div>
						</div>
					{:else if description}<span class="price">{description}</span>{/if}
				</div>
			</div>
		{:else if site === 'steam'}
			<div class="cover steam-capsule">
				{#if image}<img src={image} alt="" decoding="async" />{/if}
				<span class="mark corner">{@render mark()}</span>
			</div>
			<div class="steam-details flex flex-1 flex-col gap-2 px-3 py-2.5 text-xs leading-[1.35]">
				<p class="nk-title big clamp">
					{#if href}<a {href}>{title}</a>{:else}{title}{/if}
				</p>
				{#if steam}
					<div class="steam-reviews max-w-full self-start">
						{#if variant !== 'compact'}<span class="steam-muted">All Reviews</span>{/if}
						<p>
							<span class="steam-summary" data-tone={steamReviewTone(steam.reviewSummary)}
								>{steam.reviewSummary}</span
							>
							{#if variant === 'standard'}<span class="steam-muted">
									({steam.positivePercent}% of {steam.reviewCount.toLocaleString('en-US')})</span
								>{:else if variant !== 'compact'}<span class="steam-muted">
									({steam.positivePercent}%)</span
								>{/if}
						</p>
					</div>
					<ul class="steam-tags" aria-label="Steam user tags">
						{#each steam.tags.slice(0, variant === 'standard' ? 5 : 3) as tag}<li title={tag}>
								{tag}
							</li>{/each}
					</ul>
					{#if variant === 'standard'}
						<div class="steam-buy flex items-center gap-2 self-end text-sm text-[#e5edf3]">
							{#if steam.price.discount_percent > 0}
								<span class="bg-[#4c6b22] px-2 py-1 text-xl leading-none font-bold text-[#beee11]"
									>-{steam.price.discount_percent}%</span
								>
							{/if}
							<div class="flex flex-col py-1 pl-2 text-right">
								{#if steam.price.discount_percent > 0}<del class="steam-muted text-[11px]"
										>{steam.price.initial_formatted}</del
									>{/if}
								<span>{steam.price.final_formatted}</span>
							</div>
						</div>
					{/if}
				{:else if description}<span class="price">{description}</span>{/if}
				<div class="steam-meta steam-muted grid gap-0.5">
					{#each meta as line}<p>{line}</p>{/each}
				</div>
				{#if story}<p class="steam-story text-[13px] leading-[1.4] text-[#dce6ed]">{story}</p>{/if}
			</div>
		{:else if site === 'wikipedia'}
			<div class="wikibody">
				{#if image}<img class="lead" src={image} alt="" decoding="async" />{/if}
				<div class="pad">
					<div class="top">
						<span class="mark">{@render mark()}</span>
						<p class="nk-title big clamp">
							{#if href}<a {href}>{title}</a>{:else}{title}{/if}
						</p>
					</div>
					{#if description}<p class="nk-body small clamp4">{description}</p>{/if}
					{#if article}
						<div class="more nk-body small">
							<p class="extract">{article.extract}</p>
							<ul class="sections" aria-label="Sections">
								{#each article.sections as section}<li>{section}</li>{/each}
							</ul>
						</div>
					{/if}
				</div>
				{#if snapshot}
					<figure>
						<img src={snapshot} alt="" decoding="async" />
						<figcaption class="nk-meta">{snapshotCaption}</figcaption>
					</figure>
				{/if}
			</div>
		{:else}
			{#if image}<img class="shot" src={image} alt="" decoding="async" />{/if}
			<div class="pad foot">
				<div class="text">
					<p class="nk-title clamp">{title}</p>
					{#if domain}<p class="nk-meta">{domain}</p>{/if}
					{#if description}<p class="nk-body">{description}</p>{/if}
				</div>
				<span class="ext" aria-hidden="true"><Icon icon={externalGlyph} size={16} /></span>
			</div>
		{/if}
	</div>
</MemoryShell>

<style>
	.link ~ :global(.nk-tags) {
		padding-top: 0;
	}

	.link {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		container-type: inline-size;
	}

	p {
		margin: 0;
	}

	.pad {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
		padding: 12px 14px 14px;
	}

	[data-variant='compact'] .pad,
	[data-variant='node'] .pad {
		gap: 4px;
		padding: 10px 12px 12px;
	}

	.nk-title {
		font-size: 0.9375rem;
	}

	.nk-title.big {
		font-size: 1.0625rem;
	}

	@container (max-width: 150px) {
		.nk-title.big {
			font-size: 0.875rem;
		}
	}

	@container (max-width: 135px) {
		.pad {
			padding-inline: 10px;
		}
	}

	.clamp {
		display: -webkit-box;
		overflow: hidden;
		line-clamp: 2;
		-webkit-line-clamp: 2;
		-webkit-box-orient: vertical;
	}

	.clamp4 {
		display: -webkit-box;
		overflow: hidden;
		line-clamp: 4;
		-webkit-line-clamp: 4;
		-webkit-box-orient: vertical;
	}

	@container (max-width: 135px) {
		.clamp {
			line-clamp: 3;
			-webkit-line-clamp: 3;
		}
	}

	[data-variant='compact'] .nk-title.big,
	[data-variant='node'] .nk-title.big {
		font-size: 1rem;
	}

	.top {
		display: flex;
		gap: 10px;
		align-items: center;
		min-width: 0;
	}

	.mark {
		display: inline-flex;
		flex: none;
		align-items: center;
		color: rgb(255 255 255 / 0.6);
	}

	.mark.corner {
		position: absolute;
		top: 8px;
		left: 8px;
		padding: 3px;
		background: rgb(0 0 0 / 0.55);
		border-radius: 6px;
		backdrop-filter: blur(4px);
	}

	.logo {
		width: 22px;
		height: 22px;
		object-fit: contain;
		border-radius: 50%;
	}

	.mal {
		padding: 2px 5px;
		font-size: 0.75rem;
		font-weight: 800;
		color: white;
		background: #2e51a2;
		border-radius: 4px;
	}

	.wiki {
		font-family: var(--font-serif);
		font-size: 1.25rem;
		line-height: 1;
		color: white;
	}

	.shot {
		width: 100%;
		aspect-ratio: 16 / 10;
		object-fit: cover;
	}

	.foot {
		flex-direction: row;
		gap: 8px;
		align-items: flex-end;
		justify-content: space-between;
	}

	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}

	.ext {
		flex: none;
		color: rgb(255 255 255 / 0.6);
	}

	.repo {
		font-size: 1rem;
		overflow-wrap: anywhere;
		color: var(--nk-cyan-soft);
	}

	[data-site='github'] {
		justify-content: center;
		min-height: 0;
	}

	[data-site='github'] .pad {
		flex: 1 1 auto;
		flex-flow: column wrap;
		align-content: flex-start;
		justify-content: center;
		min-height: 0;
		overflow: hidden;
	}

	[data-site='github'] .pad > * {
		flex: none;
		width: 100%;
		margin-right: 100vw;
	}

	.tally {
		display: flex;
		flex-direction: column;
		gap: 8px;
		margin-top: 4px;
	}

	@container (max-width: 219px) {
		.langs {
			flex-direction: column;
			gap: 2px;
		}
	}

	.stars {
		display: inline-flex;
		flex: none;
		gap: 4px;
		align-items: center;
		margin-left: auto;
	}

	.langbar {
		display: flex;
		gap: 2px;
		height: 6px;
		overflow: hidden;
		border-radius: 3px;
	}

	.langbar i {
		display: block;
	}

	.langs {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 14px;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.langs li {
		display: flex;
		gap: 6px;
		align-items: center;
	}

	.langs i {
		width: 8px;
		height: 8px;
		border-radius: 50%;
	}

	.cover {
		position: relative;
		display: flex;
		justify-content: center;
		aspect-ratio: 5 / 4;
		overflow: hidden;
	}

	.cover.steam-capsule {
		flex: none;
		aspect-ratio: 460 / 215;
	}

	.cover img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: 50% 22%;
	}

	.cover .logo {
		width: 22px;
		height: 22px;
		object-fit: contain;
	}

	[data-site='steam'] .cover img:not(.logo) {
		object-fit: contain;
		object-position: center;
	}

	[data-site='steam'] {
		background: linear-gradient(#1b2838, #2a475e);
		color: #e5edf3;
	}

	.steam-muted {
		color: #bdcbd6;
	}

	.steam-summary[data-tone='positive'] {
		color: #66c0f4;
	}

	.steam-summary[data-tone='mixed'] {
		color: #b9a074;
	}

	.steam-summary[data-tone='negative'] {
		padding: 1px 3px;
		color: #a34c25;
		background: #f2ede4;
		border-radius: 2px;
	}

	.steam-tags {
		display: flex;
		flex: none;
		flex-wrap: wrap;
		gap: 4px;
		align-content: flex-start;
		height: calc(1.35em + 4px);
		margin: 0;
		padding: 0;
		overflow: hidden;
		font-size: 11px;
		line-height: 1.35;
		list-style: none;
	}

	.steam-tags li {
		flex: none;
		min-width: 0;
		padding: 2px 4px;
		color: #67c1f5;
		white-space: nowrap;
		background: rgb(103 193 245 / 0.2);
		border-radius: 2px;
	}

	.steam-buy {
		margin-top: auto;
	}

	.steam-story {
		margin-top: auto;
	}

	[data-variant='node'] .steam-tags {
		font-size: 10px;
	}

	[data-variant='node'] .steam-tags li {
		padding-inline: 3px;
	}

	[data-site='steam'][data-variant='node'] .steam-details {
		gap: 4px;
	}

	[data-site='steam'][data-variant='node'] {
		min-height: 296px;
	}

	[data-site='steam'][data-variant='compact'] .steam-details {
		gap: 3px;
		padding: 8px;
		font-size: 11px;
	}

	[data-site='steam'][data-variant='compact'] .nk-title {
		font-size: 14px;
		line-height: 1.35;
	}

	[data-variant='compact'] .steam-meta {
		font-size: 10px;
	}

	[data-variant='node'] .steam-meta {
		font-size: 11px;
	}

	[data-variant='node'] .steam-story {
		font-size: 14px;
	}

	@container (max-width: 219px) {
		[data-variant='compact'] .steam-details {
			padding: 8px;
		}
	}

	.link[data-steam-placement] {
		container: listing / size;
	}

	.listing {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 8px;
		justify-content: space-between;
		min-height: 0;
		padding: 10px 12px;
		font-size: 11px;
		line-height: 1.35;
	}

	.listing-top {
		display: grid;
		grid-template-columns: minmax(0, 46%) minmax(0, 1fr);
		gap: 10px;
		align-items: start;
	}

	.capsule {
		display: block;
		width: 100%;
		aspect-ratio: 460 / 215;
		object-fit: cover;
		border-radius: 3px;
	}

	.listing-head {
		display: flex;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}

	.listing .nk-title {
		font-size: 14px;
		line-height: 1.25;
		color: #e5edf3;
	}

	.steam-mark {
		display: inline-block;
		width: 14px;
		height: 14px;
		margin-right: 6px;
		vertical-align: -2px;
		object-fit: contain;
		filter: brightness(2.4);
	}

	.listing-meta {
		display: none;
		font-size: 11px;
	}

	.listing-meta p:nth-child(2) {
		display: none;
	}

	.listing-foot {
		display: flex;
		gap: 8px;
		align-items: center;
		justify-content: space-between;
	}

	.listing-foot .steam-tags {
		flex: 1;
		min-width: 0;
	}

	@container listing (min-height: 8.5rem) {
		.listing-meta {
			display: block;
		}
	}

	@container listing (min-height: 9.75rem) {
		.listing-meta p:nth-child(2) {
			display: block;
		}
	}

	@container listing (min-width: 21rem) {
		.listing-top {
			grid-template-columns: minmax(0, 52%) minmax(0, 1fr);
		}

		.listing {
			font-size: 12px;
		}

		.listing .nk-title {
			font-size: 16px;
		}
	}

	.price {
		font-family: var(--font-serif);
		font-size: 1rem;
		color: rgb(255 255 255 / 0.9);
	}

	.small {
		font-size: var(--nk-text-meta);
		line-height: 1.4;
	}

	.stack {
		display: flex;
		flex: 1;
		flex-direction: column;
	}

	.cover.fill {
		flex: 1;
		aspect-ratio: auto;
		min-height: 72px;
	}

	[data-site='myanimelist'][data-variant='node'] .cover.fill {
		flex: none;
		aspect-ratio: 225 / 318;
	}

	.cover.fill img {
		position: absolute;
		inset: 0;
	}

	.wikibody {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 12px;
		min-height: 0;
		padding: 14px;
	}

	.wikibody .pad {
		padding: 0;
	}

	.wikibody > .pad {
		container: wikipad / inline-size;
		flex: 1;
	}

	@container wikipad (max-width: 6.5rem) {
		.wikibody .mark {
			display: none;
		}
	}

	.wikibody .top {
		gap: 8px;
	}

	.more {
		container-type: size;
		display: flex;
		flex: 1 1 0;
		flex-direction: column;
		gap: 6px;
		min-height: 0;
	}

	.extract {
		display: none;
		overflow: hidden;
	}

	.sections {
		display: none;
		flex-wrap: wrap;
		gap: 4px;
		max-height: calc(var(--nk-text-meta) * 1.25 + 6px);
		padding: 0;
		margin: auto 0 0;
		overflow: hidden;
		list-style: none;
	}

	.sections li {
		padding: 1px 7px;
		font-size: 0.6875rem;
		line-height: 1.25;
		color: rgb(255 255 255 / 0.62);
		white-space: nowrap;
		border: 1px solid var(--nk-hairline);
		border-radius: 999px;
	}

	@container (min-height: 1lh) {
		.extract {
			display: -webkit-box;
			-webkit-box-orient: vertical;
		}
	}

	@container (min-height: 1lh) {
		.extract {
			line-clamp: 1;
			-webkit-line-clamp: 1;
		}
	}

	@container (min-height: 2lh) {
		.extract {
			line-clamp: 2;
			-webkit-line-clamp: 2;
		}
	}

	@container (min-height: 3lh) {
		.extract {
			line-clamp: 3;
			-webkit-line-clamp: 3;
		}
	}

	@container (min-height: 4lh) {
		.extract {
			line-clamp: 4;
			-webkit-line-clamp: 4;
		}
	}

	@container (min-height: 5lh) {
		.extract {
			line-clamp: 5;
			-webkit-line-clamp: 5;
		}
	}

	@container (min-height: 6lh) {
		.extract {
			line-clamp: 6;
			-webkit-line-clamp: 6;
		}
	}

	@container (min-height: 7lh) {
		.extract {
			line-clamp: 7;
			-webkit-line-clamp: 7;
		}
	}

	@container (min-height: 8lh) {
		.extract {
			line-clamp: 8;
			-webkit-line-clamp: 8;
		}
	}

	@container (min-height: 9lh) {
		.extract {
			line-clamp: 9;
			-webkit-line-clamp: 9;
		}
	}

	@container (min-height: 10lh) {
		.extract {
			line-clamp: 10;
			-webkit-line-clamp: 10;
		}
	}

	@container (min-height: 11lh) {
		.extract {
			line-clamp: 11;
			-webkit-line-clamp: 11;
		}
	}

	@container (min-height: 12lh) {
		.extract {
			line-clamp: 12;
			-webkit-line-clamp: 12;
		}
	}

	@container (min-height: calc(3lh + 1.7rem)) {
		.sections {
			display: flex;
		}
	}

	@container (min-height: calc(3lh + 1.7rem)) {
		.extract {
			line-clamp: 3;
			-webkit-line-clamp: 3;
		}
	}

	@container (min-height: calc(4lh + 1.7rem)) {
		.extract {
			line-clamp: 4;
			-webkit-line-clamp: 4;
		}
	}

	@container (min-height: calc(5lh + 1.7rem)) {
		.extract {
			line-clamp: 5;
			-webkit-line-clamp: 5;
		}
	}

	@container (min-height: calc(6lh + 1.7rem)) {
		.extract {
			line-clamp: 6;
			-webkit-line-clamp: 6;
		}
	}

	@container (min-height: calc(7lh + 1.7rem)) {
		.extract {
			line-clamp: 7;
			-webkit-line-clamp: 7;
		}
	}

	@container (min-height: calc(8lh + 1.7rem)) {
		.extract {
			line-clamp: 8;
			-webkit-line-clamp: 8;
		}
	}

	@container (min-height: calc(9lh + 1.7rem)) {
		.extract {
			line-clamp: 9;
			-webkit-line-clamp: 9;
		}
	}

	@container (min-height: calc(10lh + 1.7rem)) {
		.extract {
			line-clamp: 10;
			-webkit-line-clamp: 10;
		}
	}

	@container (min-height: calc(11lh + 1.7rem)) {
		.extract {
			line-clamp: 11;
			-webkit-line-clamp: 11;
		}
	}

	@container (min-height: calc(12lh + 1.7rem)) {
		.extract {
			line-clamp: 12;
			-webkit-line-clamp: 12;
		}
	}

	.lead {
		width: 100%;
		aspect-ratio: 16 / 10;
		object-fit: cover;
		border-radius: var(--nk-radius-inner);
	}

	figure {
		display: none;
		flex: none;
		flex-direction: column;
		gap: 4px;
		align-items: center;
		width: 72px;
		margin: 0;
		text-align: center;
	}

	figure img {
		width: 100%;
		aspect-ratio: 72 / 87;
		object-fit: cover;
		border: 1px solid var(--nk-hairline);
		border-radius: 4px;
	}

	@media (min-resolution: 2dppx) {
		figure img {
			width: 36px;
		}
	}

	@container (min-width: 300px) and (max-width: 360px) {
		.wikibody .nk-title.big {
			font-size: 0.9375rem;
		}
	}

	@container (min-width: 300px) {
		.wikibody {
			flex-direction: row;
			gap: 14px;
			align-items: stretch;
		}

		.lead {
			width: 36%;
			aspect-ratio: auto;
		}

		.wikibody .pad {
			flex: 1;
		}

		figure {
			display: flex;
			align-self: flex-start;
		}
	}

	@container (min-width: 220px) {
		[data-variant='compact'] .wikibody {
			flex-direction: row;
			gap: 10px;
			align-items: stretch;
			padding: 10px;
		}

		[data-variant='compact'] .lead {
			width: 36%;
			aspect-ratio: auto;
		}

		[data-variant='compact'] .wikibody .pad {
			flex: 1;
		}

		[data-variant='compact'] .stack {
			display: grid;
			grid-template-columns: 42% 1fr;
		}

		[data-variant='compact'] .stack .cover {
			aspect-ratio: auto;
		}

		[data-variant='compact'] .cover.fill {
			min-height: 0;
		}

		[data-variant='compact'] .pad {
			justify-content: center;
		}
	}
</style>
