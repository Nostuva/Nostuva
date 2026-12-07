export function nearestTaskControl<
  T extends { getBoundingClientRect(): DOMRect },
>(controls: Iterable<T>, x: number, y: number): T | null {
  let nearest: T | null = null;
  let distance = Infinity;
  for (const control of controls) {
    const rect = control.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) continue;
    const dx = x - rect.x - rect.width / 2;
    const dy = y - rect.y - rect.height / 2;
    if (Math.abs(dx) > 22 || Math.abs(dy) > 22) continue;
    const candidate = dx * dx + dy * dy;
    if (candidate < distance) {
      nearest = control;
      distance = candidate;
    }
  }
  return nearest;
}

export function redirectTaskControl(
  event: MouseEvent,
  selector: string,
): boolean {
  if (event.detail === 0) return false;
  const current = event.currentTarget;
  if (!(current instanceof HTMLElement)) return false;
  const root = current.closest(".ProseMirror");
  if (!root) return false;
  const nearest = nearestTaskControl(
    root.querySelectorAll<HTMLElement>(selector),
    event.clientX,
    event.clientY,
  );
  if (nearest === current) return false;
  nearest?.click();
  return true;
}
