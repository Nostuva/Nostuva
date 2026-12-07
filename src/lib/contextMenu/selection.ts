export function meaningfulRange(before: Range | null) {
  return before && !before.collapsed && before.toString().trim()
    ? before
    : null;
}

export function keepPriorSelection(range: Range | null, live = getSelection()) {
  live?.removeAllRanges();
  if (range) live?.addRange(range);
}
