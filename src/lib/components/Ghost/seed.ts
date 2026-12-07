export function ghostSeed(): number {
  if (import.meta.env.DEV) {
    const fixed = Number(
      new URLSearchParams(window.location.search).get("pseed"),
    );
    if (Number.isFinite(fixed) && fixed > 0) return fixed >>> 0;
  }
  return crypto.getRandomValues(new Uint32Array(1))[0];
}
