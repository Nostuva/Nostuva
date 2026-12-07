const pressed = new Set<number>();
const tracked = new WeakSet<object>();

export function trackPressedPointers(target: Document) {
  if (tracked.has(target)) return;
  tracked.add(target);
  const release = (event: Event) =>
    pressed.delete((event as PointerEvent).pointerId);
  target.addEventListener(
    "pointerdown",
    event => pressed.add(event.pointerId),
    true,
  );
  target.addEventListener("pointerup", release, true);
  target.addEventListener("pointercancel", release, true);
}

export function pressedPointerIds(): Set<number> {
  return new Set(pressed);
}

if (typeof document !== "undefined") trackPressedPointers(document);
