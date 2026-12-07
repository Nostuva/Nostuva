import { SvelteMap } from "svelte/reactivity";

class SessionSpaces extends SvelteMap<string, string> {
  #relocks = new Map<string, number>();
  #clears = 0;

  delete(spaceId: string): boolean {
    this.#relocks.set(spaceId, (this.#relocks.get(spaceId) ?? 0) + 1);
    return super.delete(spaceId);
  }

  clear(): void {
    this.#clears += 1;
    super.clear();
  }

  relockMark(spaceId: string): string {
    return `${this.#clears}:${this.#relocks.get(spaceId) ?? 0}`;
  }

  authorization(spaceId: string): string | null {
    return this.has(spaceId) ? this.relockMark(spaceId) : null;
  }

  stillAuthorized(spaceId: string, authorization: string): boolean {
    return this.authorization(spaceId) === authorization;
  }

  dropIfUnchanged(spaceId: string, authorization: string) {
    if (this.stillAuthorized(spaceId, authorization)) this.delete(spaceId);
  }
}

// Maps space_id → slug for spaces unlocked via password prompt in this session.
// Keys are removed when the space is relocked or the app closes (in-memory only).
export const sessionSpaces = new SessionSpaces();

// Maps space_id → Set<memory_id> for session-unlocked spaces.
// Populated by the space detail page so that navigation guards can tell whether
// a memory detail page belongs to an unlocked space context.
export const sessionSpaceMemoryIds = new SvelteMap<string, Set<string>>();

export const spaceSettings = $state({
  showSettings: false,
});
