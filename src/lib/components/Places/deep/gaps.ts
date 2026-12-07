const GROUND_SELECTOR = ".place-head, .place-body > *, .place-index > *";
const FADE_PX = 28;
const MIN_GAP_PX = 12;

export function fieldShows(scroller: HTMLElement): boolean {
  const view = scroller.getBoundingClientRect();
  const covered: [number, number][] = [];
  scroller.querySelectorAll<HTMLElement>(GROUND_SELECTOR).forEach(element => {
    const box = element.getBoundingClientRect();
    const top = Math.max(view.top, box.top + FADE_PX);
    const bottom = Math.min(view.bottom, box.bottom - FADE_PX);
    if (bottom > top) covered.push([top, bottom]);
  });
  covered.sort((a, b) => a[0] - b[0]);
  let reach = view.top;
  for (const [top, bottom] of covered) {
    if (top - reach >= MIN_GAP_PX) return true;
    reach = Math.max(reach, bottom);
  }
  return view.bottom - reach >= MIN_GAP_PX;
}
