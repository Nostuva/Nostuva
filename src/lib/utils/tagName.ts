export function normalizeTagName(raw: string): string {
  return raw.trim().replace(/^#/, "").trim();
}

export function tagKey(name: string): string {
  return name.normalize("NFC").toLowerCase();
}

export function uniqueTagsByKey(names: Iterable<string>): string[] {
  const byKey = new Map<string, string>();
  for (const name of names) {
    const key = tagKey(name);
    if (!byKey.has(key)) byKey.set(key, name);
  }
  return [...byKey.values()];
}
