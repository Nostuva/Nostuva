<script lang="ts">
	interface Props {
		icon: string;
		color?: string;
		size?: number | string;
		class?: string;
	}

	let { icon, color = 'currentColor', size = '100%', class: className = '' }: Props = $props();

	const markup = $derived(
		icon.replace(
			'<svg ',
			`<svg width="${size}" height="${size}" color="${color}" class="${className}" aria-hidden="true" `
		)
	);
</script>

{@html markup}
