<script lang="ts">
	import MemoryShell from './MemoryShell.svelte';
	import { flameGlyph, starGlyph } from './glyphs';
	import Icon from './Icon.svelte';
	import { streakHistory } from '$lib/memory/counters';
	import { observeSize } from '$lib/attachments';

	interface Props {
		variant?: 'standard' | 'compact' | 'node';
		value: string;
		title: string;
		meta?: string;
		streak?: number;
		best?: number;
		week?: boolean[];
		history?: boolean[];
		today?: string;
		height?: number;
		tags?: string[];
	}

	const WEEKS = 30;
	const DAY_INITIALS = ['S', 'M', 'T', 'W', 'T', 'F', 'S'];

	let {
		variant = 'standard',
		value,
		title,
		meta,
		streak = 0,
		best = 0,
		week = [],
		history: recorded,
		today: day,
		height,
		tags
	}: Props = $props();

	const weekday = $derived(day ? new Date(`${day}T00:00:00Z`).getUTCDay() : new Date().getDay());
	const initials = $derived(
		Array.from({ length: 7 }, (_, k) => DAY_INITIALS[(weekday - 6 + k + 7) % 7])
	);
	const history = $derived(recorded ?? streakHistory(week, streak, WEEKS, title));
	const weeksAvailable = $derived(Math.floor(history.length / 7));
	const recent = $derived(history.slice(-7));
	let heatWidth = $state(0);
	let heatHeight = $state(0);
	const GAP = 2;
	const cell = $derived(Math.min(14, Math.max(4, Math.floor((heatHeight - 6 * GAP) / 7))));
	const shown = $derived(
		heatWidth > 0
			? Math.min(weeksAvailable, Math.max(1, Math.floor((heatWidth + GAP) / (cell + GAP))))
			: Math.min(weeksAvailable, 12)
	);
	const columns = $derived(
		Array.from({ length: shown }, (_, c) =>
			Array.from({ length: 7 }, (_, r) => {
				const index = history.length - 7 * (shown - c) + r;
				return { hit: history[index], run: index >= history.length - streak };
			})
		)
	);
	const label = $derived(
		`${streak} day streak, ${best} best, ${recent.filter(Boolean).length} of 7 days this week`
	);
</script>

<MemoryShell fit={4.5} {height} {variant} surface="night" tone="amber" {tags}>
	<div class="body" data-kind="manual" data-variant={variant} role="group" aria-label={label}>
		<div class="l">
			<div class="id">
				<p class="nk-title">{title}</p>
				{#if meta}<p class="nk-meta since">{meta}</p>{/if}
			</div>
			<p class="num"><span class="value">{value}</span><span class="times">times</span></p>
		</div>
		<div class="r">
			<div class="week" aria-hidden="true">
				{#each recent as hit, k (k)}
					<span class="day" data-hit={hit} data-today={k === 6}>
						<i class="initial">{initials[k]}</i><i class="dot"></i>
					</span>
				{/each}
			</div>
			<div
				class="heat"
				aria-hidden="true"
				{@attach observeSize((size) => {
					heatWidth = size.width;
					heatHeight = size.height;
				})}
				style:grid-template-columns="repeat({shown}, 1fr)"
				style:grid-template-rows="repeat(7, {cell}px)"
			>
				{#each columns as column}
					{#each column as day}<i data-hit={day.hit} data-run={day.run}></i>{/each}
				{/each}
			</div>
			<p class="stats" aria-hidden="true">
				<span class="streak"><Icon icon={flameGlyph} /><b>{streak}</b><i>streak</i></span>
				<span class="best"><Icon icon={starGlyph} /><b>{best}</b><i>best</i></span>
			</p>
		</div>
	</div>
</MemoryShell>

<style>
	p {
		margin: 0;
	}

	.body {
		--icon: clamp(17px, 4.6cqw, 28px);
		--mark: clamp(15px, 4.4cqw, 30px);
		display: flex;
		flex: 1 1 auto;
		flex-direction: column;
		gap: 5px;
		justify-content: space-between;
		min-height: 0;
	}

	.l,
	.r {
		display: flex;
		flex-direction: column;
		gap: 5px;
		min-height: 0;
	}

	.l {
		justify-content: space-between;
	}

	.r {
		flex: 1;
		justify-content: space-between;
	}

	.id {
		min-width: 0;
	}

	.nk-title {
		overflow: hidden;
		text-overflow: ellipsis;
		font-size: clamp(0.8125rem, 6.5cqh, 1.25rem);
		white-space: nowrap;
	}

	.since {
		display: none;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.num {
		display: flex;
		gap: 6px;
		align-items: baseline;
	}

	.value {
		font-family: var(--font-serif);
		font-size: clamp(2rem, min(26cqw, 22cqh), 6rem);
		font-weight: 300;
		line-height: 0.95;
		letter-spacing: -0.02em;
		color: rgb(255 255 255 / 0.96);
	}

	.times {
		font-size: 0.5625rem;
		letter-spacing: 0.24em;
		color: rgb(240 166 78 / 0.9);
		text-transform: uppercase;
	}

	.week {
		display: grid;
		grid-template-columns: repeat(7, minmax(0, 1fr));
		gap: 3px;
	}

	.day {
		display: flex;
		flex-direction: column;
		gap: 3px;
		align-items: center;
	}

	.initial {
		display: none;
		font-size: 0.6875rem;
		font-style: normal;
		line-height: 1;
		color: rgb(255 255 255 / 0.42);
	}

	.dot {
		width: min(100%, var(--mark));
		aspect-ratio: 1;
		background: var(--nk-amber);
		border-radius: 50%;
		box-shadow: 0 0 9px rgb(240 166 78 / 0.75);
	}

	.day[data-hit='false'] .dot {
		background: transparent;
		border: 2px solid rgb(240 166 78 / 0.5);
		box-shadow: none;
	}

	.day[data-today='true'] .initial {
		color: var(--nk-amber);
	}

	.heat {
		display: none;
		flex: 1;
		gap: 2px;
		align-content: center;
		min-height: 0;
		mask-image: linear-gradient(to right, transparent, #000 28px);
	}

	.heat i {
		background: rgb(255 255 255 / 0.07);
		border-radius: 2px;
	}

	.heat i[data-hit='true'] {
		background: rgb(240 166 78 / 0.38);
	}

	.heat i[data-run='true'][data-hit='true'] {
		background: var(--nk-amber);
		box-shadow: 0 0 6px rgb(240 166 78 / 0.55);
	}

	.stats {
		display: flex;
		gap: 10px;
		align-items: center;
		justify-content: space-between;
		font-size: 0.75rem;
		line-height: 1.2;
		color: rgb(255 255 255 / 0.62);
		white-space: nowrap;
	}

	.stats span {
		display: inline-flex;
		gap: 4px;
		align-items: center;
	}

	.stats b {
		font-size: 0.875rem;
		font-weight: 600;
		color: rgb(255 255 255 / 0.92);
	}

	.stats :global(svg) {
		flex: none;
		width: var(--icon);
		height: var(--icon);
		stroke-width: 1.5;
		fill: rgb(240 166 78 / 0.28);
	}

	.best :global(svg) {
		color: rgb(255 255 255 / 0.7);
		fill: rgb(255 255 255 / 0.1);
	}

	.stats i {
		display: none;
		font-style: normal;
	}

	.streak {
		color: var(--nk-amber);
	}

	@container (max-height: 6.25rem) and (not ((min-width: 14rem) and (min-aspect-ratio: 9/5))) {
		.body {
			display: grid;
			grid-template-areas:
				'id id'
				'num stats'
				'week week';
			--icon: 15px;
			--mark: 18px;
			grid-template-columns: minmax(0, 1fr) auto;
			grid-template-rows: auto minmax(0, 1fr) auto;
			gap: 4px 10px;
		}

		.l,
		.r {
			display: contents;
		}

		.id {
			grid-area: id;
		}

		.num {
			align-self: center;
			grid-area: num;
		}

		.week {
			grid-area: week;
		}

		.stats {
			flex-direction: column;
			gap: 2px;
			align-items: flex-start;
			align-self: center;
			grid-area: stats;
			justify-content: center;
		}

		.value {
			font-size: 1.875rem;
		}

		.nk-title {
			font-size: 0.8125rem;
			line-height: 1.15;
		}
	}

	@container (max-height: 6.25rem) and (max-width: 8rem) and (not ((min-width: 14rem) and (min-aspect-ratio: 9/5))) {
		.times {
			display: none;
		}
	}

	@container (min-width: 9.5rem) {
		.stats i {
			display: inline;
		}
	}

	@container (min-height: 7.2rem) {
		.initial {
			display: block;
		}
	}

	@container (min-height: 8rem) {
		.since {
			display: block;
		}
	}

	@container (min-height: 11.5rem) {
		.heat {
			display: grid;
		}

		.r {
			flex: 1;
		}
	}

	@container (min-width: 14rem) and (min-aspect-ratio: 9/5) {
		.body {
			display: grid;
			grid-template-columns: minmax(0, max-content) minmax(0, 1fr);
			gap: 14px;
		}

		.stats i {
			display: none;
		}

		.value {
			font-size: clamp(2.25rem, min(22cqw, 50cqh), 6rem);
		}

		.nk-title {
			max-width: 9rem;
		}
	}

	@container (min-width: 14rem) and (min-aspect-ratio: 9/5) and (min-width: 19.5rem) {
		.stats i {
			display: inline;
		}
	}

	@container (min-width: 14rem) and (min-aspect-ratio: 9/5) and (min-height: 6.4rem) {
		.heat {
			display: grid;
		}
	}
</style>
