export const COMPOSER_HANDOFF_MS = 10_000;

let heldAt: number | null = null;

export function holdComposerFocus(now = performance.now()) {
  heldAt = now;
}

export function releaseComposerFocus() {
  heldAt = null;
}

export function takeComposerFocus(now = performance.now()): boolean {
  const at = heldAt;
  heldAt = null;
  return at !== null && now - at <= COMPOSER_HANDOFF_MS;
}
