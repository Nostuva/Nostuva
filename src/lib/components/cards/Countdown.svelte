<script lang="ts">
	import CounterFace from './CounterFace.svelte';
	import type { CounterMode } from './CounterFace.svelte';
	import { dayText, daysBetween, nearness, untilLabel, untilStrip } from '$lib/memory/counterStrip';
	import { DEMO_TODAY } from '$lib/memory/counters';

	interface Props {
		variant?: 'standard' | 'compact' | 'node';
		surface?: 'glass';
		mode?: Exclude<CounterMode, 'since'>;
		value: string;
		label?: string;
		unit?: string;
		title: string;
		meta?: string;
		target?: string;
		today?: string;
		height?: number;
		tags?: string[];
	}

	let {
		variant = 'standard',
		surface,
		mode = 'until',
		value,
		label,
		unit,
		title,
		meta,
		target,
		today = DEMO_TODAY,
		height,
		tags
	}: Props = $props();

	const counting = $derived(!!target && (mode === 'until' || mode === 'today'));
	const strip = $derived(counting ? untilStrip(today, target!) : null);
	const near = $derived(
		mode === 'today' ? 1 : counting ? nearness(daysBetween(today, target!)) : 0
	);
	const line = $derived(
		mode === 'undated' ? 'No date yet' : target ? dayText(target, today) : (meta ?? null)
	);
</script>

<CounterFace
	{variant}
	{surface}
	{mode}
	label={label ?? unit ?? 'Days until'}
	{value}
	{title}
	{line}
	{near}
	{strip}
	stripLabel={strip ? untilLabel(today, target!) : undefined}
	{height}
	{tags}
/>
