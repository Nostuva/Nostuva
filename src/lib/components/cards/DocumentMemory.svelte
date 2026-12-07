<script lang="ts">
	import MemoryShell from './MemoryShell.svelte';
	import { documentGlyph } from './glyphs';
	import Icon from './Icon.svelte';

	interface Props {
		variant?: 'standard' | 'compact' | 'thumb' | 'node';
		surface?: 'glass';
		title: string;
		meta: string;
		heading?: string;
		body?: string;
		margin?: string;
		image?: string;
		page?: string;
		reservePage?: boolean;
		fill?: boolean;
		tags?: string[];
	}

	let {
		variant = 'standard',
		surface,
		title,
		meta,
		heading,
		body,
		margin,
		image,
		page,
		reservePage = false,
		fill = false,
		tags
	}: Props = $props();
</script>

<MemoryShell {variant} {surface} flush={variant === 'thumb'} {tags}>
	<div class="doc" data-variant={variant} data-fill={fill}>
		{#if variant !== 'node' && page}
			<img class="page sheet" src={page} alt="" aria-hidden="true" decoding="async" />
		{:else if variant === 'compact' && reservePage}
			<div class="page sheet pending" aria-hidden="true"></div>
		{:else if variant !== 'compact' && variant !== 'node'}
			<div class="page" data-figure={!!image} aria-hidden="true">
				{#if heading}<p class="heading">{heading}</p>{/if}
				{#if body}<p class="body">{body}</p>{/if}
				{#if image}<img src={image} alt="" decoding="async" />{/if}
				{#if margin}<p class="margin">{margin}</p>{/if}
			</div>
		{/if}
		<div class="row">
			<span class="badge" aria-hidden="true"><Icon icon={documentGlyph} size={20} /></span>
			<div class="text">
				<p class="nk-title">{title}</p>
				<p class="nk-meta">{meta}</p>
			</div>
		</div>
	</div>
</MemoryShell>

<style>
	.doc {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 10px;
		justify-content: center;
		container-type: inline-size;
	}

	.doc[data-variant='standard'] {
		min-height: 0;
	}

	.doc[data-variant='thumb'] {
		gap: 0;
	}

	.doc[data-variant='thumb'] .page {
		align-self: stretch;
		width: 100%;
		aspect-ratio: 2 / 1;
		padding: 10px 12px;
		border-radius: 0;
	}

	.doc[data-variant='thumb'] .sheet {
		padding: 0;
		object-position: 50% 0;
	}

	.doc[data-variant='compact'] .sheet {
		aspect-ratio: 4 / 3;
		object-position: 50% 0;
	}

	.doc[data-variant='thumb'] .row {
		padding: 10px 12px 12px;
	}

	.doc[data-variant='thumb'] .heading {
		font-size: clamp(0.9375rem, 8cqw, 1.25rem);
	}

	.doc[data-fill='true'] {
		container-type: size;
	}

	.page {
		display: flex;
		flex: none;
		flex-direction: column;
		gap: 8px;
		align-self: center;
		width: 100%;
		aspect-ratio: 8.5 / 11;
		padding: 7% 8%;
		overflow: hidden;
		color: var(--nk-ink);
		background: var(--nk-paper);
		border-radius: var(--nk-radius-inner);
	}

	.sheet {
		padding: 0;
		object-fit: cover;
		filter: none;
	}

	.pending {
		background: rgb(255 255 255 / 0.05);
	}

	.row {
		display: flex;
		gap: 12px;
		align-items: center;
	}

	.badge {
		display: grid;
		flex: none;
		width: 36px;
		height: 36px;
		place-items: center;
		color: white;
		background: var(--nk-pdf-red);
		border-radius: 8px;
	}

	.text {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	.text p {
		margin: 0;
	}

	.text .nk-title {
		display: -webkit-box;
		overflow: hidden;
		font-size: 1rem;
		line-clamp: 2;
		-webkit-line-clamp: 2;
		-webkit-box-orient: vertical;
	}

	.text .nk-meta {
		display: -webkit-box;
		overflow: hidden;
		line-clamp: 2;
		-webkit-line-clamp: 2;
		-webkit-box-orient: vertical;
	}

	.doc[data-variant='node'] .text .nk-meta {
		display: block;
		overflow: visible;
		line-clamp: unset;
		-webkit-line-clamp: unset;
	}

	.page ~ .row .badge {
		display: none;
	}

	.doc[data-fill='true'] .page {
		--page-h: min(180cqw, calc(100cqh - var(--row-h, 64px)));
		width: min(100%, calc(var(--page-h) * 0.7727));
		height: var(--page-h);
		aspect-ratio: auto;
	}

	@container (max-height: 119px) or (max-width: 69px) {
		.doc[data-fill='true'] .page {
			display: none;
		}

		.doc[data-fill='true'] .page ~ .row .badge {
			display: grid;
		}
	}

	@container (max-width: 179px) {
		.row {
			flex-direction: column;
			gap: 8px;
			align-items: flex-start;
		}

		.doc[data-fill='true'] .page {
			--row-h: 118px;
		}

		.text .nk-title {
			font-size: 0.875rem;
			line-clamp: 4;
			-webkit-line-clamp: 4;
		}
	}

	.heading {
		margin: 0;
		font-family: var(--font-serif);
		font-size: clamp(0.875rem, 9cqw, 1.125rem);
		line-height: 1.2;
	}

	.body {
		margin: 0;
		font-family: var(--font-serif);
		font-size: var(--nk-text-meta);
		line-height: 1.45;
		color: rgb(38 35 30 / 0.75);
	}

	.page[data-figure='true'] :is(.heading, .body) {
		display: -webkit-box;
		overflow: hidden;
		line-clamp: 2;
		-webkit-line-clamp: 2;
		-webkit-box-orient: vertical;
	}

	.page[data-figure='true'] .body {
		line-clamp: 3;
		-webkit-line-clamp: 3;
	}

	@container (max-width: 239px) {
		.page[data-figure='true'] .body {
			display: none;
		}
	}

	.page[data-figure='true']::before,
	.page[data-figure='true']::after {
		flex: none;
		height: 22px;
		content: '';
		background: repeating-linear-gradient(
			to bottom,
			rgb(38 35 30 / 0.3) 0 2px,
			transparent 2px 7px
		);
	}

	.page[data-figure='true']::after {
		flex: 1;
		min-height: 0;
	}

	@container (min-width: 240px) {
		.page[data-figure='true']::before {
			display: none;
		}
	}

	.page[data-figure='true'] img {
		flex: none;
		aspect-ratio: 16 / 10;
		min-height: 0;
	}

	img {
		display: block;
		flex: 1;
		width: 100%;
		min-height: 3rem;
		object-fit: cover;
		filter: grayscale(1) contrast(0.9);
		border-radius: 3px;
	}

	.margin {
		align-self: flex-end;
		margin: -4px 4px 0 0;
		font-family: var(--font-hand);
		font-size: 1rem;
		line-height: 1;
		color: #c98a2a;
		transform: rotate(-6deg);
	}
</style>
