export interface FlightStart {
  fromX: number;
  fromY: number;
  fromS: number;
  fromR: number;
  rebasedAt: number | null;
  settleMs: number;
}

export interface CardPlace {
  x: number;
  y: number;
  s: number;
  r: number;
}

export const MIN_SETTLE_MS = 240;

const wobble = (q: number) => 1 + Math.sin(Math.PI * q) * 0.12;
const smooth = (t: number) => {
  const c = Math.min(1, Math.max(0, t));
  return c * c * (3 - 2 * c);
};

function share(flight: FlightStart, q: number, now: number): number {
  return flight.rebasedAt === null
    ? q
    : smooth((now - flight.rebasedAt) / flight.settleMs);
}

export function flightAt(
  flight: FlightStart,
  q: number,
  now: number,
  to: CardPlace,
): CardPlace {
  const rest = share(flight, q, now);
  const at = (from: number, target: number) => from + (target - from) * rest;
  return {
    x: at(flight.fromX, to.x),
    y: at(flight.fromY, to.y),
    s: at(flight.fromS, to.s) * wobble(q),
    r: at(flight.fromR, to.r),
  };
}

export function flightSettled(flight: FlightStart, now: number): boolean {
  return flight.rebasedAt === null || now - flight.rebasedAt >= flight.settleMs;
}

/** Restart the rest of a flight from where the card is on screen, after its box moved by dx. */
export function rebaseFlight(
  flight: FlightStart,
  q: number,
  remainingMs: number,
  now: number,
  at: CardPlace,
  dx: number,
) {
  if (q <= 0 && flight.rebasedAt === null) {
    flight.fromX += dx;
    return;
  }
  flight.fromX = at.x;
  flight.fromY = at.y;
  flight.fromS = at.s / wobble(q);
  flight.fromR = at.r;
  flight.rebasedAt = now;
  flight.settleMs = Math.max(remainingMs, MIN_SETTLE_MS);
}
