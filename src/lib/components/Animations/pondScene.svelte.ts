export interface PondDay {
  date: string;
  count: number;
}

type RippleListener = (x: number, y: number) => void;

const rippleListeners = new Set<RippleListener>();

export const pondScene = $state({
  key: null as string | null,
  day: "",
  todayCount: 0,
  pastDays: [] as PondDay[],
});

export function publishPondScene(
  key: string,
  day: string,
  todayCount: number,
  pastDays: PondDay[],
) {
  pondScene.key = key;
  pondScene.day = day;
  pondScene.todayCount = todayCount;
  pondScene.pastDays = pastDays;
}

export function clearPondScene() {
  pondScene.key = null;
  pondScene.day = "";
  pondScene.todayCount = 0;
  pondScene.pastDays = [];
}

export function sendPondRipple(x: number, y: number) {
  for (const listener of rippleListeners) listener(x, y);
}

export function onPondRipple(listener: RippleListener): () => void {
  rippleListeners.add(listener);
  return () => rippleListeners.delete(listener);
}
