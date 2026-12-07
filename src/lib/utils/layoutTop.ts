export function translateYOf(translate: string): number {
  const [, y] = translate.trim().split(/\s+/);
  return Number.parseFloat(y ?? "") || 0;
}

export function layoutTop(offsetTop: number, translate: string): number {
  return offsetTop + translateYOf(translate);
}

export function layoutTopOf(element: HTMLElement): number {
  return layoutTop(element.offsetTop, getComputedStyle(element).translate);
}
