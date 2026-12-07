const DAY_MS = 86_400_000;
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const DAY_INITIALS = ['S', 'M', 'T', 'W', 'T', 'F', 'S'];
const DAY_UNIT_MAX_SPAN = 60;
const MONTH_UNIT_MAX_SPAN = 540;
const WINDOW = 6;
const WINDOW_WITH_ORIGIN = 5;

export type StripUnit = 'days' | 'months' | 'years';
export type StripZone = 'before' | 'range' | 'after';
export type StripKind = 'unit' | 'end' | 'origin';

export interface StripCell {
	key: string;
	kind: StripKind;
	top: string | null;
	text: string;
	zone: StripZone;
	today: boolean;
	edge: 'left' | 'right' | null;
}

export interface CounterOrigin {
	from: string;
	to: string;
}

function parse(iso: string): number {
	return Date.parse(`${iso}T00:00:00Z`);
}

export function daysBetween(from: string, to: string): number {
	return Math.round((parse(to) - parse(from)) / DAY_MS);
}

export function dayText(iso: string, today: string): string {
	const date = new Date(parse(iso));
	const text = `${date.getUTCDate()} ${MONTHS[date.getUTCMonth()]}`;
	return date.getUTCFullYear() === Number(today.slice(0, 4))
		? text
		: `${text} ${date.getUTCFullYear()}`;
}

function shortDayText(iso: string, today: string): string {
	const year = Number(iso.slice(0, 4));
	const text = dayText(iso, today);
	return year === Number(today.slice(0, 4))
		? text
		: `${text.replace(` ${year}`, '')} ’${String(year).slice(2)}`;
}

export function originLine(origin: CounterOrigin, today: string, short: boolean): string {
	return short
		? `Countdown from ${shortDayText(origin.from, today)}`
		: `Counted down from ${dayText(origin.from, today)} to ${dayText(origin.to, today)}`;
}

export function stripUnit(count: number): StripUnit {
	if (count <= DAY_UNIT_MAX_SPAN) return 'days';
	return count <= MONTH_UNIT_MAX_SPAN ? 'months' : 'years';
}

function monthNumber(iso: string): number {
	return Number(iso.slice(0, 4)) * 12 + Number(iso.slice(5, 7)) - 1;
}

function position(unit: StripUnit, iso: string): number {
	if (unit === 'days') return Math.round(parse(iso) / DAY_MS);
	if (unit === 'months') return monthNumber(iso);
	return Number(iso.slice(0, 4));
}

function unitCell(unit: StripUnit, at: number): StripCell {
	if (unit === 'days') {
		const date = new Date(at * DAY_MS);
		return {
			key: String(at),
			kind: 'unit',
			top: DAY_INITIALS[date.getUTCDay()],
			text: String(date.getUTCDate()),
			zone: 'range',
			today: false,
			edge: null
		};
	}
	if (unit === 'months') {
		const month = at % 12;
		return {
			key: String(at),
			kind: 'unit',
			top: month === 0 ? String(Math.floor(at / 12)) : null,
			text: MONTHS[month],
			zone: 'range',
			today: false,
			edge: null
		};
	}
	return {
		key: String(at),
		kind: 'unit',
		top: null,
		text: String(at),
		zone: 'range',
		today: false,
		edge: null
	};
}

function unitCells(
	unit: StripUnit,
	from: number,
	to: number,
	now: number,
	first: number,
	last: number,
	edgeAt: number,
	edgeSide: 'left' | 'right'
): StripCell[] {
	const cells: StripCell[] = [];
	for (let at = from; at <= to; at++) {
		const cell = unitCell(unit, at);
		cell.today = at === now;
		cell.zone = at < first ? 'before' : at > last ? 'after' : 'range';
		cell.edge = at === edgeAt ? edgeSide : null;
		cells.push(cell);
	}
	return cells;
}

function endCell(key: string, top: string, iso: string, today: string): StripCell {
	return {
		key,
		kind: 'end',
		top,
		text: dayText(iso, today),
		zone: 'range',
		today: false,
		edge: null
	};
}

function originLabels(origin: CounterOrigin, today: string): { top: string; text: string } {
	const from = new Date(parse(origin.from));
	const to = new Date(parse(origin.to));
	if (from.getUTCFullYear() !== to.getUTCFullYear()) {
		return {
			top: 'Counted down',
			text: `${dayText(origin.from, today)} – ${dayText(origin.to, today)}`
		};
	}
	const year = to.getUTCFullYear();
	const shortDay = (date: Date) => `${date.getUTCDate()} ${MONTHS[date.getUTCMonth()]}`;
	return {
		top:
			year === Number(today.slice(0, 4))
				? 'Counted down'
				: `Counted down ’${String(year).slice(2)}`,
		text: `${shortDay(from)} – ${shortDay(to)}`
	};
}

function originCell(origin: CounterOrigin, today: string): StripCell {
	return {
		key: 'origin',
		kind: 'origin',
		...originLabels(origin, today),
		zone: 'range',
		today: false,
		edge: null
	};
}

export function sinceStrip(
	today: string,
	since: string,
	origin: CounterOrigin | null = null
): StripCell[] {
	const count = daysBetween(since, today) + (origin ? 0 : 1);
	const unit = stripUnit(count);
	const now = position(unit, today);
	const start = position(unit, since);
	const size = origin ? WINDOW_WITH_ORIGIN : WINDOW;
	const from = unit === 'years' ? Math.max(start, now - (size - 1)) : now - (size - 1);
	const cells = unitCells(unit, from, now, now, start, now, start, 'left');
	const lead = origin
		? originCell(origin, today)
		: unit !== 'days' || start < from
			? endCell('start', 'Since', since, today)
			: null;
	return lead ? [lead, ...cells] : cells;
}

export function untilStrip(today: string, target: string): StripCell[] {
	const unit = stripUnit(daysBetween(today, target));
	const now = position(unit, today);
	const end = position(unit, target);
	const to = unit === 'years' ? Math.min(end, now + (WINDOW - 1)) : now + (WINDOW - 1);
	const cells = unitCells(unit, now, to, now, now, end, end, 'right');
	return unit !== 'days' || end > to ? [...cells, endCell('due', 'Due', target, today)] : cells;
}

export function nearness(daysLeft: number): number {
	return Math.min(1, Math.max(0, 1 - daysLeft / 30));
}

export function untilLabel(today: string, target: string): string {
	return `Due ${dayText(target, today)}, today ${dayText(today, today)}`;
}

export function sinceLabel(today: string, since: string, origin: CounterOrigin | null): string {
	const base = `Since ${dayText(since, today)}, today ${dayText(today, today)}`;
	return origin ? `${originLine(origin, today, false)}. ${base}` : base;
}
