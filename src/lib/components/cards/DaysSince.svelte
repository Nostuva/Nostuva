<script lang="ts">
	import CounterFace from './CounterFace.svelte';
	import {
		dayText,
		originLine,
		sinceLabel,
		sinceStrip,
		type CounterOrigin
	} from '$lib/memory/counterStrip';
	import { DEMO_TODAY } from '$lib/memory/counters';

	interface Props {
		variant?: 'standard' | 'compact' | 'node';
		surface?: 'glass';
		value: string;
		label?: string;
		unit?: string;
		title: string;
		meta?: string;
		since?: string;
		origin?: CounterOrigin | null;
		today?: string;
		height?: number;
		tags?: string[];
	}

	let {
		variant = 'standard',
		surface,
		value,
		label,
		unit,
		title,
		meta,
		since,
		origin = null,
		today = DEMO_TODAY,
		height,
		tags
	}: Props = $props();

	const strip = $derived(since ? sinceStrip(today, since, origin) : null);
	const line = $derived(
		origin
			? originLine(origin, today, true)
			: since
				? `Since ${dayText(since, today)}`
				: (meta ?? null)
	);
</script>

<CounterFace
	{variant}
	{surface}
	mode="since"
	label={label ?? unit ?? 'Days since'}
	{value}
	{title}
	{line}
	{strip}
	stripLabel={strip && since ? sinceLabel(today, since, origin) : undefined}
	{height}
	{tags}
/>
