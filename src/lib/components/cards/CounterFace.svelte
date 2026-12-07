<script lang="ts" module>
	export type CounterMode = 'until' | 'today' | 'passed' | 'undated' | 'since';
</script>

<script lang="ts">
	import MemoryShell from './MemoryShell.svelte';
	import type { StripCell } from '$lib/memory/counterStrip';

	interface Props {
		variant?: 'standard' | 'compact' | 'node';
		surface?: 'glass';
		mode: CounterMode;
		label: string;
		value: string;
		title: string;
		line?: string | null;
		near?: number;
		strip?: StripCell[] | null;
		stripLabel?: string;
		height?: number;
		tags?: string[];
	}

	let {
		variant = 'standard',
		surface,
		mode,
		label,
		value,
		title,
		line,
		near = 0,
		strip,
		stripLabel,
		height,
		tags
	}: Props = $props();

	const warm = $derived(mode === 'until' || mode === 'today');
	const room = $derived(variant === 'standard');
	const showLine = $derived(!!line && !(room && strip));
</script>

<MemoryShell fit={5.5} {height} {variant} {surface} tone={warm ? 'amber' : 'cyan'} {tags}>
	<div
		class="body"
		data-kind="counter"
		data-variant={variant}
		data-mode={mode}
		data-warm={warm}
		style:--near={near}
	>
		<div class="main">
			<p class="label">{label}</p>
			<p class="value">{value}</p>
			<p class="nk-title">{title}</p>
			{#if showLine}<p class="nk-meta line">{line}</p>{/if}
		</div>

		{#if room}
			{#if strip}
				<div class="strip" role="img" aria-label={stripLabel}>
					{#each strip as cell (cell.key)}
						<span
							class="cell"
							data-kind={cell.kind}
							data-zone={cell.zone}
							data-today={cell.today}
							data-edge={cell.edge}
						>
							{#if cell.top}<i>{cell.top}</i>{/if}
							<b>{cell.text}</b>
						</span>
					{/each}
				</div>
			{:else if mode === 'undated'}
				<span class="dashed" aria-hidden="true"></span>
			{/if}
		{/if}
	</div>
</MemoryShell>

<style>
	p {
		margin: 0;
	}

	.body {
		position: relative;
		display: flex;
		flex: 1 1 auto;
		flex-direction: column;
		gap: 6px;
		justify-content: space-between;
		isolation: isolate;
	}

	.body[data-warm='true']::before {
		position: absolute;
		inset: calc(var(--nk-pad) * -1);
		z-index: -1;
		content: '';
		background: radial-gradient(
			90% 75% at 50% 112%,
			rgb(240 150 66 / calc(var(--near) * 0.36)),
			transparent 74%
		);
	}

	.main {
		display: flex;
		min-width: 0;
		min-height: 0;
		flex: 1;
		flex-direction: column;
		gap: 4px;
		align-items: center;
		justify-content: center;
	}

	.label {
		font-family: var(--font-serif);
		font-size: 0.6875rem;
		font-weight: 500;
		line-height: 1;
		text-indent: 0.3em;
		text-transform: uppercase;
		letter-spacing: 0.3em;
		color: rgb(255 255 255 / 0.62);
		white-space: nowrap;
	}

	.value {
		max-width: 100%;
		font-family: var(--font-serif);
		font-size: 2.375rem;
		font-weight: 300;
		line-height: 0.92;
		letter-spacing: -0.02em;
		color: rgb(255 248 234 / 0.96);
	}

	.body[data-warm='true'] .value {
		text-shadow: 0 0 22px rgb(240 166 78 / calc(0.1 + var(--near) * 0.3));
	}

	.body[data-mode='today'] .label {
		color: rgb(240 166 78 / 0.9);
	}

	.body[data-mode='today'] .value {
		color: var(--nk-amber);
		text-shadow: 0 0 24px rgb(240 166 78 / 0.45);
	}

	.body[data-mode='undated'] .value,
	.body[data-mode='passed'] .value {
		color: rgb(255 255 255 / 0.55);
		text-shadow: none;
	}

	.nk-title {
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		font-size: clamp(0.9375rem, 5cqh, 1.375rem);
		text-align: center;
		white-space: nowrap;
	}

	.line {
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		font-size: 0.75rem;
		line-height: 1.25;
		color: rgb(255 255 255 / 0.55);
		white-space: nowrap;
	}

	.body[data-variant='compact'] .line {
		font-size: 0.6875rem;
	}

	.dashed {
		display: block;
		height: 0;
		margin: 2px 0;
		border-top: 1.5px dashed rgb(255 255 255 / 0.3);
	}

	.strip {
		display: flex;
		gap: 2px;
		align-items: flex-end;
	}

	.cell {
		display: flex;
		min-width: 0;
		flex: 1 1 0;
		flex-direction: column;
		gap: 1px;
		align-items: center;
		padding-bottom: 3px;
		font-family: var(--font-serif);
		color: rgb(244 230 205 / 0.88);
		text-shadow: 0 1px 2px rgb(0 0 0 / 0.8);
	}

	.cell i {
		max-width: 100%;
		overflow: hidden;
		font-family: var(--font-serif);
		font-size: 0.5rem;
		font-style: normal;
		line-height: 1.2;
		text-indent: 0.2em;
		text-overflow: clip;
		text-transform: uppercase;
		letter-spacing: 0.2em;
		white-space: nowrap;
		opacity: 0.6;
	}

	.cell b {
		max-width: 100%;
		overflow: hidden;
		font-size: 0.8125rem;
		font-weight: 400;
		font-variant-numeric: lining-nums tabular-nums;
		line-height: 1.2;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.cell[data-zone='before'] {
		color: var(--nk-before-start);
	}

	.cell[data-zone='after'] {
		color: var(--nk-after-target);
	}

	.cell[data-edge='left'] {
		box-shadow: inset 1px 0 0 var(--nk-boundary-before);
	}

	.cell[data-edge='right'] {
		box-shadow: inset -1px 0 0 var(--nk-boundary-before);
	}

	.cell[data-kind='end'],
	.cell[data-kind='origin'] {
		flex: 2.1 1 0;
		box-shadow: none;
	}

	.cell[data-kind='origin'] {
		flex: 3.6 1 0;
		box-shadow: inset -1px 0 0 var(--nk-boundary-before);
	}

	.cell[data-kind='origin'] i {
		letter-spacing: 0.1em;
	}

	.cell[data-kind='origin'] + .cell[data-edge='left'] {
		box-shadow: none;
	}

	.cell[data-kind='end'] b,
	.cell[data-kind='origin'] b {
		font-family: var(--font-mono);
		font-size: 0.5625rem;
		letter-spacing: 0;
		color: rgb(255 255 255 / 0.62);
	}

	.cell[data-today='true'] {
		color: var(--nk-amber);
	}

	.cell[data-today='true'] b {
		font-weight: 600;
		text-decoration: underline;
		text-decoration-thickness: 1.5px;
		text-underline-offset: 3px;
	}

	@container (min-height: 8rem) {
		.value {
			font-size: 3.25rem;
		}
	}
</style>
