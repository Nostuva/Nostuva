<script lang="ts">
	import type { Snippet } from 'svelte';
	import MemoryShell from './MemoryShell.svelte';

	interface Props {
		variant?: 'standard' | 'compact' | 'node';
		surface?: 'glass';
		title?: string;
		body?: string;
		highlight?: string;
		meta?: string;
		tone?: 'cyan' | 'amber' | 'match';
		large?: boolean;
		tags?: string[];
		children?: Snippet;
	}

	let {
		variant = 'standard',
		surface,
		title,
		body,
		highlight,
		meta,
		tone = 'cyan',
		large = false,
		tags,
		children
	}: Props = $props();

	const parts = $derived(
		body && highlight && body.includes(highlight) ? body.split(highlight) : [body ?? '']
	);
</script>

<MemoryShell {variant} {surface} {tone} {tags}>
	{#if title}<p class="nk-title" class:large>{title}</p>{/if}
	{#if children}
		{@render children()}
	{:else if body}
		<p class="nk-body">
			{#if parts.length > 1}{parts[0]}<mark>{highlight}</mark>{parts
					.slice(1)
					.join(highlight)}{:else}{body}{/if}
		</p>
	{/if}
	{#if meta}<p class="nk-meta rule">{meta}</p>{/if}
</MemoryShell>

<style>
	p {
		margin: 0;
	}

	.nk-title {
		font-size: 1.0625rem;
	}

	.nk-title.large {
		font-size: 1.5rem;
		line-height: 1.25;
	}

	mark {
		color: var(--nk-cyan);
		background: none;
	}

	.rule {
		padding-top: 10px;
		margin-top: auto;
		border-top: 1px solid var(--nk-hairline);
	}
</style>
