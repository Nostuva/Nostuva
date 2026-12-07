<script lang="ts">
	import MemoryShell from './MemoryShell.svelte';

	interface Props {
		variant?: 'standard' | 'compact' | 'thumb' | 'node';
		surface?: 'glass';
		src?: string;
		alt?: string;
		title?: string;
		meta?: string;
		ratio?: string;
		position?: string;
		captionBelow?: boolean;
		dim?: boolean;
		match?: boolean;
		tags?: string[];
	}

	let {
		variant = 'standard',
		surface,
		src,
		alt = '',
		title,
		meta,
		ratio,
		position,
		captionBelow = false,
		dim = false,
		match = false,
		tags
	}: Props = $props();

	const aspect = $derived(ratio ?? (variant === 'standard' ? '4 / 5' : '4 / 3'));
</script>

{#snippet caption(below = false)}
	<div class="caption" class:below>
		{#if title}<p class="nk-title">{title}</p>{/if}
		{#if meta}<p class="date">{meta}</p>{/if}
	</div>
{/snippet}

<MemoryShell {variant} {surface} tone={match ? 'match' : 'cyan'} flush {tags}>
	<div class="frame" data-variant={variant} style:aspect-ratio={aspect}>
		<img
			{src}
			{alt}
			loading="lazy"
			decoding="async"
			draggable="false"
			class:dim
			style:object-position={position}
		/>
		{#if (title || meta) && !captionBelow}{@render caption()}{/if}
	</div>
	{#if (title || meta) && captionBelow}{@render caption(true)}{/if}
</MemoryShell>

<style>
	.frame {
		position: relative;
		flex: 1;
		min-height: 0;
	}

	img {
		position: absolute;
		inset: 0;
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	img.dim {
		opacity: 0.62;
	}

	.caption {
		position: absolute;
		inset: auto 0 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
		padding: 64px 14px 12px;
		background: linear-gradient(
			to top,
			rgb(0 0 0 / 0.92),
			rgb(0 0 0 / 0.78) 38%,
			rgb(0 0 0 / 0.38) 72%,
			transparent
		);
		text-shadow: 0 1px 6px rgb(0 0 0 / 0.55);
	}

	.caption.below {
		position: static;
		padding: 10px;
		background: none;
		text-shadow: none;
	}

	.caption p {
		margin: 0;
	}

	.caption .nk-title {
		display: -webkit-box;
		overflow: hidden;
		font-size: 1.125rem;
		color: white;
		line-clamp: 2;
		-webkit-line-clamp: 2;
		-webkit-box-orient: vertical;
	}

	.caption {
		container-type: inline-size;
	}

	@container (max-width: 130px) {
		.caption .nk-title {
			font-size: 0.9375rem;
		}
	}

	.date {
		font-size: var(--nk-text-meta);
		line-height: 1.35;
		color: rgb(255 255 255 / 0.78);
	}

	[data-variant='thumb'] .caption,
	[data-variant='node'] .caption {
		padding: 48px 10px 8px;
	}

	[data-variant='thumb'] .nk-title,
	[data-variant='node'] .nk-title {
		font-size: 0.9375rem;
	}
</style>
