export const DEMO_TODAY = '2026-10-10';

const hash = (text: string) => {
	let h = 2166136261;
	for (const char of text) h = Math.imul(h ^ char.charCodeAt(0), 16777619);
	return h >>> 0;
};

export const streakHistory = (week: boolean[], streak: number, weeks: number, seed: string) => {
	const length = weeks * 7;
	let state = hash(seed) || 1;
	const next = () => {
		state = Math.imul(state, 1664525) + 1013904223;
		return (state >>> 8) / 0xffffff;
	};
	const days = Array.from({ length }, () => next() < 0.7);
	const recent = Array.from({ length: 7 }, (_, k) => week[k] ?? false);
	for (let k = 0; k < 7; k++) days[length - 7 + k] = recent[k];
	for (let k = 0; k < Math.min(streak, length); k++) days[length - 1 - k] = true;
	if (streak < length) days[length - 1 - streak] = false;
	return days;
};

export const trailingRun = (days: boolean[]) => {
	let run = 0;
	while (run < days.length && days[days.length - 1 - run]) run++;
	return run;
};
