const SHORT = /^#?([0-9a-f])([0-9a-f])([0-9a-f])$/i;
const FULL = /^#?([0-9a-f]{6})$/i;
const TYPED = /^#[0-9a-f]{6}$/i;

export function normalizeHex(text: string): string | null {
  const value = text.trim();
  const full = FULL.exec(value);
  if (full) return `#${full[1].toLowerCase()}`;
  const short = SHORT.exec(value);
  if (!short) return null;
  return `#${short[1]}${short[1]}${short[2]}${short[2]}${short[3]}${short[3]}`.toLowerCase();
}

export function isCompleteTypedHex(text: string): boolean {
  return TYPED.test(text);
}
