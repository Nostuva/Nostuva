<script lang="ts">
	import { untrack } from 'svelte';
	import { type } from '@tauri-apps/plugin-os';
	import { createPlaybackSlot } from '$lib/utils/playbackBudget.svelte';
	import { playbackCost, type PlaybackMedia } from '$lib/utils/playbackQueue';
	import { bindVideoSource } from '$lib/utils/videoSource';
	import Icon from '$lib/components/Icon.svelte';
	import { play } from '$lib/assets/icons';
	import MemoryShell from './MemoryShell.svelte';
	import { motion } from '$lib/motion/prefs.svelte';

	interface Props {
		variant?: 'standard' | 'compact' | 'node';
		src?: string;
		poster?: string;
		posterMissing?: boolean;
		alt?: string;
		title: string;
		duration?: string;
		meta?: string;
		ratio?: string;
		focus?: number;
		tall?: number;
		tags?: string[];
		media?: PlaybackMedia;
	}

	let {
		variant = 'standard',
		src,
		poster,
		posterMissing = false,
		alt = '',
		title,
		duration,
		meta,
		ratio,
		focus = 0.5,
		tall = 16 / 9,
		tags,
		media = {}
	}: Props = $props();

	let frame = $state<HTMLElement>();
	let video = $state<HTMLVideoElement>();
	let inView = $state(false);
	let progress = $state(0);
	let measured = $state<number>();
	let decoded = $state(false);
	let running = $state(false);
	let recovering = false;
	let unplayable = $state(false);

	const slot = createPlaybackSlot();
	const nativeLoop = type() !== 'linux';
	const moving = $derived(!!src && !motion.reduced && motion.supported);
	const playing = $derived(slot.granted && !slot.suspended);
	const videoVisible = $derived(playing && decoded && running);
	const showsVideo = $derived(!!src && slot.granted);
	const placeholder = $derived(!poster && !videoVisible && (posterMissing || unplayable));
	const aspect = $derived(ratio ?? (variant === 'standard' ? '4 / 5' : '4 / 3'));

	$effect(() => {
		if (!frame) return;
		const watcher = new IntersectionObserver(
			([entry]) => (inView = entry.isIntersecting && entry.intersectionRatio >= 0.35),
			{ threshold: 0.35 }
		);
		watcher.observe(frame);
		return () => watcher.disconnect();
	});

	$effect(() => {
		slot.setCost(
			playbackCost({
				...media,
				width: video?.videoWidth || media.width,
				height: video?.videoHeight || media.height,
				duration: measured
			})
		);
	});

	$effect(() => {
		slot.want(moving && inView);
		return () => slot.want(false);
	});

	const start = (player: HTMLVideoElement) => {
		if (!slot.granted || slot.suspended) return;
		player.play().catch((error) => {
			if (error.name !== 'AbortError') slot.fail();
		});
	};

	$effect(() => {
		const player = video;
		if (!player) return;
		const stopObserving = untrack(() =>
			slot.observe(
				player,
				() => media,
				() => {
					recovering = true;
					player.pause();
					start(player);
				}
			)
		);
		const fail = () => {
			unplayable = true;
			slot.fail();
		};
		player.addEventListener('error', fail);
		let unload = () => {};
		if (slot.granted && src) {
			unload = bindVideoSource(player, src, fail, () => untrack(() => start(player)));
		}
		return () => {
			stopObserving();
			player.removeEventListener('error', fail);
			unload();
			progress = 0;
			decoded = false;
			running = false;
			recovering = false;
		};
	});

	$effect(() => {
		const player = video;
		if (!player || !slot.granted) return;
		if (slot.suspended) player.pause();
		else if (player.hasAttribute('src')) start(player);
	});

	const clock = (seconds: number) => {
		const whole = Math.round(seconds);
		return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
	};

	const label = $derived(duration ?? (measured === undefined ? undefined : clock(measured)));

	const LOOP_WRAP_SECONDS = 0.5;

	function wrapped(player: HTMLVideoElement) {
		if (nativeLoop && player.currentTime < LOOP_WRAP_SECONDS) slot.looped(player.duration);
	}

	function repeat(player: HTMLVideoElement) {
		if (nativeLoop) return;
		slot.looped(player.duration);
		if (!slot.granted) return;
		player.currentTime = 0;
		start(player);
	}

	const BAR_MIN_STEP = 0.02;

	const track = () => {
		if (!video || !video.duration) return;
		const next = video.currentTime / video.duration;
		if (Math.abs(next - progress) >= Math.max(BAR_MIN_STEP, 1 / video.duration)) progress = next;
	};
</script>

<MemoryShell {variant} flush {tags}>
	<figure
		bind:this={frame}
		class="frame"
		style:aspect-ratio={aspect}
		data-variant={variant}
		style:--focus={focus}
		style:--tall={tall}
		data-playing={playing}
		data-video-visible={videoVisible}
	>
		{#if poster}
			<img
				src={poster}
				alt={alt || title}
				aria-hidden={videoVisible}
				loading="lazy"
				decoding="async"
				draggable="false"
			/>
		{/if}
		{#if placeholder}
			<div class="placeholder" data-video-placeholder aria-hidden="true">
				<Icon icon={play} class="size-10" />
			</div>
		{/if}
		{#if showsVideo}
			<video
				bind:this={video}
				style:visibility={videoVisible ? 'visible' : 'hidden'}
				{poster}
				muted
				loop={nativeLoop}
				playsinline
				preload={slot.granted ? 'auto' : 'none'}
				aria-label={alt || title}
				onloadedmetadata={(event) => (measured = event.currentTarget.duration)}
				onloadeddata={() => (decoded = true)}
				onpause={(event) => {
					if (!recovering && (nativeLoop || !event.currentTarget.ended)) running = false;
				}}
				onplaying={(event) => {
					recovering = false;
					if (!slot.granted || slot.suspended) event.currentTarget.pause();
					else {
						running = true;
						slot.played();
					}
				}}
				ontimeupdate={track}
				onseeked={(event) => wrapped(event.currentTarget)}
				onended={(event) => repeat(event.currentTarget)}
			></video>
		{/if}
		{#if label}<span class="badge"><i class="dot" aria-hidden="true"></i>{label}</span>{/if}
		<span class="bar" aria-hidden="true"><i style:transform="scaleX({progress})"></i></span>
		<figcaption>
			<p class="nk-title">{title}</p>
			{#if meta}<p class="meta">{meta}</p>{/if}
		</figcaption>
	</figure>
</MemoryShell>

<style>
	.frame {
		--anchor: 0.42;
		position: relative;
		flex: 1;
		min-height: 0;
		margin: 0;
		overflow: hidden;
		container-type: size;
		background: #05070a;
	}

	video,
	img {
		position: absolute;
		inset: 0;
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: 50% calc(var(--focus) * 100%);
	}

	.placeholder {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		color: rgb(255 255 255 / 0.4);
		background: linear-gradient(135deg, #111821, #1b2533);
	}

	.badge {
		position: absolute;
		top: 10px;
		right: 10px;
		display: inline-flex;
		gap: 6px;
		align-items: center;
		padding: 3px 8px 3px 7px;
		font-family: var(--font-mono);
		font-size: 0.6875rem;
		letter-spacing: 0.06em;
		color: rgb(255 255 255 / 0.92);
		background: rgb(5 7 10 / 0.62);
		border: 1px solid rgb(255 255 255 / 0.14);
		border-radius: 999px;
	}

	.dot {
		width: 6px;
		height: 6px;
		background: rgb(255 255 255 / 0.55);
		border-radius: 50%;
		transition: background-color 0.4s ease-in-out;
	}

	[data-playing='true'] .dot {
		background: var(--nk-amber);
		box-shadow: 0 0 8px rgb(240 166 78 / 0.8);
	}

	figcaption {
		position: absolute;
		inset: auto 0 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
		padding: 56px 14px 14px;
		background: linear-gradient(to top, rgb(0 0 0 / 0.88), rgb(0 0 0 / 0.55) 55%, transparent);
		text-shadow: 0 1px 6px rgb(0 0 0 / 0.55);
	}

	figcaption p {
		margin: 0;
	}

	.nk-title {
		display: -webkit-box;
		overflow: hidden;
		font-size: 1.0625rem;
		color: white;
		line-clamp: 2;
		-webkit-line-clamp: 2;
		-webkit-box-orient: vertical;
	}

	.meta {
		display: none;
		font-size: var(--nk-text-meta);
		line-height: 1.35;
		color: rgb(255 255 255 / 0.75);
	}

	.bar {
		position: absolute;
		z-index: 1;
		inset: auto 0 0;
		height: 2px;
		background: rgb(255 255 255 / 0.14);
	}

	.bar i {
		display: block;
		height: 100%;
		transform-origin: left;
		background: var(--nk-amber);
	}

	[data-variant='compact'] .nk-title,
	[data-variant='node'] .nk-title {
		font-size: 0.9375rem;
	}

	[data-variant='compact'] figcaption,
	[data-variant='node'] figcaption {
		padding: 28px 10px 10px;
	}

	@container (min-height: 12rem) {
		.meta {
			display: block;
		}
	}
</style>
