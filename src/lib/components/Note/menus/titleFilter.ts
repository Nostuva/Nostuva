export function filterByTitle<T extends { title: string }>(
  items: readonly T[],
  query: string,
): T[] {
  const needle = query.trim().toLowerCase();
  return items.filter(item => item.title.toLowerCase().includes(needle));
}
