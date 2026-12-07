<script lang="ts" module>
	export interface TodoItem {
		text: string;
		state: 'done' | 'open' | 'cancelled';
		reason?: string;
	}
</script>

<script lang="ts">
	import MemoryShell from './MemoryShell.svelte';
	import Icon from './Icon.svelte';
	import { cancel } from '$icons';

	interface Props {
		variant?: 'standard' | 'compact' | 'node';
		title: string;
		items: TodoItem[];
		height?: number;
		tags?: string[];
	}

	let { variant = 'standard', title, items, height, tags }: Props = $props();

	const live = $derived(items.filter((item) => item.state !== 'cancelled'));
	const done = $derived(live.filter((item) => item.state === 'done').length);
	const share = $derived(live.length ? Math.round((done / live.length) * 100) : 0);
</script>

<MemoryShell fit={6.5} {height} {variant} {tags}>
	<div class="body">
		<header>
			<p class="nk-title">{title}</p>
			<p class="count" aria-label="{done} of {live.length} done"><b>{done}</b> / {live.length}</p>
		</header>
		<span class="rail" aria-hidden="true"><i style:width="{share}%"></i></span>
		<ul>
			{#each items as item, index (index)}
				<li data-state={item.state}>
					<span class="box" aria-hidden="true">
						{#if item.state === 'cancelled'}<Icon
								icon={cancel}
							/>{:else if item.state === 'done'}<svg
								viewBox="0 0 12 12"
								fill="none"
								stroke="currentColor"
								stroke-width="1.8"
								stroke-linecap="round"
								stroke-linejoin="round"><path d="M2.6 6.4l2.3 2.3 4.5-5" /></svg
							>{/if}
					</span>
					<span class="text">{item.text}</span>
					{#if item.reason}<span class="reason">{item.reason}</span>{/if}
				</li>
			{/each}
		</ul>
	</div>
</MemoryShell>

<style>
	p {
		margin: 0;
	}

	.body {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 8px;
		min-height: 0;
	}

	header {
		display: flex;
		gap: 10px;
		align-items: baseline;
		justify-content: space-between;
	}

	.nk-title {
		overflow: hidden;
		text-overflow: ellipsis;
		font-size: 1.0625rem;
		white-space: nowrap;
	}

	.count {
		flex: none;
		font-family: var(--font-mono);
		font-size: 0.6875rem;
		letter-spacing: 0.04em;
		color: rgb(255 255 255 / 0.5);
	}

	.count b {
		font-weight: 400;
		color: var(--nk-cyan);
	}

	.rail {
		display: block;
		height: 3px;
		background: rgb(255 255 255 / 0.1);
		border-radius: 2px;
	}

	.rail i {
		display: block;
		height: 100%;
		background: var(--nk-cyan);
		border-radius: 2px;
		box-shadow: 0 0 8px rgb(127 208 240 / 0.5);
	}

	ul {
		display: flex;
		align-content: flex-start;
		flex: 1;
		flex-flow: column wrap;
		gap: 0;
		min-height: 0;
		padding: 0;
		margin: 0;
		overflow: hidden;
		list-style: none;
	}

	li {
		display: grid;
		flex: 1 1 auto;
		align-content: center;
		width: 100%;
		max-height: 4rem;
		grid-template-columns: auto minmax(0, 1fr);
		column-gap: 9px;
		align-items: start;
		font-family: var(--font-serif);
		font-size: 0.9375rem;
		line-height: 1.3;
		color: rgb(255 255 255 / 0.88);
	}

	li + li {
		border-top: 1px solid rgb(255 255 255 / 0.07);
	}

	li:nth-child(n + 4) {
		display: none;
	}

	.text,
	.reason {
		overflow: hidden;
		overflow-wrap: anywhere;
		line-clamp: 2;
		-webkit-line-clamp: 2;
		-webkit-box-orient: vertical;
	}

	.text {
		display: -webkit-box;
	}

	.box {
		display: grid;
		width: 1.1rem;
		height: 1.1rem;
		margin-top: 0.1rem;
		place-items: center;
		border: 1.5px solid rgb(255 255 255 / 0.4);
		border-radius: 50%;
	}

	.box :global(svg) {
		width: 100%;
		height: 100%;
	}

	li[data-state='done'] {
		color: rgb(255 255 255 / 0.5);
	}

	li[data-state='done'] .box {
		padding: 2px;
		color: #06141c;
		background: var(--nk-cyan);
		border-color: var(--nk-cyan);
	}

	li[data-state='cancelled'] .box {
		width: 1.25rem;
		height: 1.25rem;
		margin: 0 -0.075rem;
		color: var(--nk-amber);
		border: 0;
	}

	li[data-state='cancelled'] .text {
		color: rgb(255 255 255 / 0.5);
		text-decoration: line-through;
	}

	.reason {
		display: none;
		grid-column: 2;
		margin-top: 2px;
		font-family: var(--font-sans);
		font-size: var(--nk-text-meta);
		line-height: 1.3;
		color: rgb(255 255 255 / 0.5);
	}

	@container (min-height: 10rem) {
		li:nth-child(n + 4) {
			display: grid;
		}

		li:nth-child(n + 6) {
			display: none;
		}

		.reason {
			display: -webkit-box;
		}

		li:has(.reason) {
			max-height: 4.75rem;
		}
	}

	@container (min-height: 15rem) {
		li:nth-child(n + 6) {
			display: grid;
		}

		li:nth-child(n + 9) {
			display: none;
		}
	}

	@container (min-height: 20rem) {
		li:nth-child(n + 9) {
			display: grid;
		}
	}
</style>
