<script lang="ts">
	import Countdown from './Countdown.svelte';
	import type { CounterMode } from './CounterFace.svelte';
	import DaysSince from './DaysSince.svelte';
	import Streak from './Streak.svelte';
	import type { CounterOrigin } from '$lib/memory/counterStrip';

	interface Props {
		kind: 'countdown' | 'countup' | 'manual';
		variant?: 'standard' | 'compact' | 'node';
		surface?: 'glass';
		mode?: Exclude<CounterMode, 'since'>;
		value: string;
		label?: string;
		unit?: string;
		title: string;
		meta?: string;
		streak?: number;
		best?: number;
		week?: boolean[];
		history?: boolean[];
		today?: string;
		target?: string;
		since?: string;
		origin?: CounterOrigin | null;
		height?: number;
		tags?: string[];
	}

	let {
		kind,
		variant = 'standard',
		surface,
		mode,
		value,
		label,
		unit,
		title,
		meta,
		streak,
		best,
		week,
		history,
		today,
		target,
		since,
		origin,
		height,
		tags
	}: Props = $props();
</script>

{#if kind === 'manual'}
	<Streak
		{variant}
		{value}
		{title}
		{meta}
		{streak}
		{best}
		{week}
		{history}
		{today}
		{height}
		{tags}
	/>
{:else if kind === 'countdown'}
	<Countdown
		{variant}
		{surface}
		{mode}
		{value}
		{label}
		{unit}
		{title}
		{meta}
		{target}
		{today}
		{height}
		{tags}
	/>
{:else}
	<DaysSince
		{variant}
		{surface}
		{value}
		{label}
		{unit}
		{title}
		{meta}
		{since}
		{origin}
		{today}
		{height}
		{tags}
	/>
{/if}
