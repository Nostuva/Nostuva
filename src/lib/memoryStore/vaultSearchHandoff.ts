import { onProtectedWipe } from "$lib/utils/protectedMedia";

interface Waiting {
  spaceId: string;
  epoch: number;
  text: string;
}

let waiting: Waiting | null = null;

onProtectedWipe(() => {
  waiting = null;
});

export function searchVaultNext(spaceId: string, epoch: number, text: string) {
  waiting = { spaceId, epoch, text };
}

export function takeVaultSearch(spaceId: string, epoch: number): string {
  const found = waiting;
  waiting = null;
  return found && found.spaceId === spaceId && found.epoch === epoch
    ? found.text
    : "";
}
