export type Random = ReturnType<typeof createRandom>;

export function hashString(text: string) {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    hash = Math.imul(hash ^ text.charCodeAt(i), 0x01000193);
  }
  return hash >>> 0;
}

export function createRandom(seed: number) {
  let state = seed | 0;
  function next() {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  }
  return {
    next,
    int(min: number, max: number) {
      return min + Math.floor(next() * (max - min + 1));
    },
    chance(probability: number) {
      return next() < probability;
    },
    pick<T>(list: readonly T[]) {
      return list[Math.floor(next() * list.length)];
    },
    shuffle<T>(list: T[]) {
      for (let i = list.length - 1; i > 0; i--) {
        const j = Math.floor(next() * (i + 1));
        [list[i], list[j]] = [list[j], list[i]];
      }
      return list;
    },
    sample<T>(list: readonly T[], size: number) {
      const copy = [...list];
      for (let i = 0; i < size; i++) {
        const j = i + Math.floor(next() * (copy.length - i));
        [copy[i], copy[j]] = [copy[j], copy[i]];
      }
      return copy.slice(0, size);
    },
  };
}

function greatestCommonDivisor(a: number, b: number): number {
  return b === 0 ? a : greatestCommonDivisor(b, a % b);
}

function scatter(ordinal: number, size: number, salt: number) {
  let stride = Math.max(1, Math.round(size * 0.6180339887));
  while (greatestCommonDivisor(stride, size) !== 1) stride++;
  return (ordinal * stride + salt) % size;
}

export function compose(
  label: string,
  pools: readonly (readonly string[])[],
  ordinal: number,
) {
  const size = pools.reduce((total, pool) => total * pool.length, 1);
  if (ordinal >= size)
    throw new Error(`Seed content pool exhausted at ordinal ${ordinal}`);
  let index = scatter(ordinal, size, hashString(label));
  return pools.map(pool => {
    const value = pool[index % pool.length];
    index = Math.floor(index / pool.length);
    return value;
  });
}

export function fill(template: string, values: Record<string, string>) {
  return template.replace(
    /\{(\w+)\}/g,
    (placeholder, name: string) => values[name] ?? placeholder,
  );
}

export function upperFirst(text: string) {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function lowerFirst(text: string) {
  return text.charAt(0).toLowerCase() + text.slice(1);
}

export function slug(text: string) {
  return text
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
}
