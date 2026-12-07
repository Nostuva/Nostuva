let receivedRevision = $state(0);
let revisions = $state<Record<string, number>>({});

export function linkRevision(memoryId: string): number {
  return receivedRevision + (revisions[memoryId] ?? 0);
}

export function linkChanged(memoryId: string) {
  revisions[memoryId] = (revisions[memoryId] ?? 0) + 1;
}

export function linksReceived() {
  receivedRevision += 1;
}
