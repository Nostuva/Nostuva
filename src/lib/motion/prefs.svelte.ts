const browser = typeof window !== 'undefined';

export const motion = $state({ reduced: false, supported: true });

if (browser) {
	const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
	motion.reduced = mq.matches;
	motion.supported = typeof window.requestAnimationFrame === 'function';
	mq.addEventListener('change', (e) => (motion.reduced = e.matches));
}

export function motionEnabled(): boolean {
	return !motion.reduced && motion.supported;
}
