<script lang="ts">
	import type { Snippet } from 'svelte';

	type Variant = 'standard' | 'compact' | 'thumb' | 'node';
	type Tone = 'cyan' | 'amber' | 'match';

	interface Props {
		variant?: Variant;
		tone?: Tone;
		surface?: 'glass' | 'glass-cyan' | 'glass-amber' | 'paper' | 'night';
		flush?: boolean;
		fit?: number;
		height?: number;
		tags?: string[];
		children: Snippet;
	}

	let {
		variant = 'standard',
		tone = 'cyan',
		surface,
		flush = false,
		fit,
		height,
		tags,
		children
	}: Props = $props();
</script>

<article
	class="shell"
	data-variant={variant}
	data-tone={tone}
	data-surface={surface}
	data-flush={flush}
	data-fit={fit !== undefined}
	style:height={height === undefined ? undefined : `${height}px`}
	style:min-height={fit === undefined || height !== undefined
		? undefined
		: `calc(${fit}rem + var(--nk-pad) * 2 + 2px${tags?.length ? ' + 2rem' : ''})`}
>
	{@render children()}
	{#if tags?.length}
		<ul class="nk-tags">
			{#each tags as tag (tag)}<li>{tag}</li>{/each}
		</ul>
	{/if}
</article>

<style>
	.shell {
		position: relative;
		display: flex;
		flex-direction: column;
		gap: 10px;
		min-width: 0;
		padding: var(--nk-pad);
		overflow: hidden;
		color: rgb(255 255 255 / 0.62);
		background: var(--nk-surface);
		border: 1px solid var(--nk-hairline);
		border-radius: var(--nk-radius-card);
		box-shadow: var(--nk-shadow-card);
		backdrop-filter: blur(8px);
	}

	.shell[data-fit='true'] {
		container: card / size;
	}

	.shell[data-tone='match'] {
		border-color: var(--nk-hairline-match);
	}

	.shell[data-tone='amber'] {
		border-color: var(--nk-hairline-amber);
	}

	.shell[data-variant='compact'] {
		--nk-pad: 12px;
		gap: 8px;
		border-radius: var(--nk-radius-compact);
	}

	.shell[data-variant='node'] {
		--nk-pad: 10px;
		gap: 6px;
		border-radius: var(--nk-radius-compact);
		box-shadow: none;
	}

	.shell[data-variant='thumb'] {
		border-radius: var(--nk-radius-inner);
		box-shadow: none;
		backdrop-filter: none;
	}

	.shell[data-surface='glass'] {
		background: var(--nk-surface-glass);
		border-color: rgb(160 205 235 / 0.3);
		backdrop-filter: blur(14px) saturate(1.2);
		box-shadow:
			inset 0 1px 0 rgb(255 255 255 / 0.14),
			var(--nk-glow-cyan);
	}

	.shell[data-surface='glass'][data-tone='amber'] {
		border-color: rgb(245 175 90 / 0.5);
		box-shadow:
			inset 0 1px 0 rgb(255 255 255 / 0.14),
			var(--nk-glow-amber);
	}

	.shell[data-surface='glass-cyan'] {
		background: rgb(22 52 78 / 0.5);
		border-color: rgb(127 208 240 / 0.45);
		backdrop-filter: blur(14px) saturate(1.2);
		box-shadow:
			inset 0 1px 0 rgb(255 255 255 / 0.14),
			var(--nk-glow-cyan);
	}

	.shell[data-surface='glass-amber'] {
		background: rgb(54 36 18 / 0.5);
		border-color: rgb(245 175 90 / 0.5);
		backdrop-filter: blur(14px) saturate(1.2);
		box-shadow:
			inset 0 1px 0 rgb(255 255 255 / 0.14),
			var(--nk-glow-amber);
	}

	.shell[data-surface='paper'] {
		color: rgb(38 35 30 / 0.7);
		background: #e6e1d2;
		border-color: rgb(38 35 30 / 0.18);
		box-shadow: var(--nk-shadow-card);
		backdrop-filter: none;
	}

	.shell[data-surface='night'] {
		color: rgb(255 255 255 / 0.62);
		background: rgb(12 10 8 / 0.94);
		border-color: rgb(240 166 78 / 0.38);
		box-shadow:
			inset 0 1px 0 rgb(255 255 255 / 0.06),
			var(--nk-glow-amber);
		backdrop-filter: none;
	}

	.shell[data-surface='paper'] :global(.nk-title) {
		color: var(--nk-ink);
	}

	.shell[data-surface='paper'] :global(.nk-meta) {
		color: rgb(38 35 30 / 0.6);
	}

	.shell[data-flush='true'] {
		--nk-pad: 0;
		gap: 0;
	}

	.nk-tags {
		--chip: calc(0.75rem * 1.45 + 4px);
		display: flex;
		flex-wrap: wrap;
		gap: 5px;
		max-height: var(--chip);
		padding: 0;
		margin: 0;
		overflow: hidden;
		list-style: none;
	}

	.shell[data-flush='true'] .nk-tags {
		max-height: calc(var(--chip) + 10px);
		padding: 10px 12px 0;
		margin-bottom: 12px;
	}

	.nk-tags li {
		max-width: 100%;
		padding: 1px 8px;
		overflow: hidden;
		text-overflow: ellipsis;
		font-size: 0.75rem;
		line-height: 1.45;
		color: var(--nk-cyan-soft);
		white-space: nowrap;
		background: rgb(127 208 240 / 0.1);
		border: 1px solid rgb(127 208 240 / 0.3);
		border-radius: 999px;
	}

	.nk-tags li::before {
		content: '#';
		opacity: 0.6;
	}

	.shell[data-surface='paper'] .nk-tags li {
		color: #1f4a63;
		background: rgb(31 74 99 / 0.08);
		border-color: rgb(31 74 99 / 0.3);
	}
</style>
