import { SvelteSet } from "svelte/reactivity";

export class MemorySelection {
  active = $state(false);
  ids = new SvelteSet<string>();
  #anchor: string | null = null;

  get count() {
    return this.ids.size;
  }

  has(id: string) {
    return this.active && this.ids.has(id);
  }

  begin(id: string) {
    this.active = true;
    this.ids.add(id);
    this.#anchor = id;
  }

  toggleMode() {
    if (this.active) this.clear();
    else this.active = true;
  }

  toggle(id: string) {
    this.active = true;
    if (this.ids.has(id)) this.ids.delete(id);
    else this.ids.add(id);
    this.#anchor = id;
    if (this.ids.size === 0) this.clear();
  }

  range(orderedIds: string[], id: string) {
    const from = this.#anchor ? orderedIds.indexOf(this.#anchor) : -1;
    const to = orderedIds.indexOf(id);
    if (from === -1 || to === -1) {
      this.toggle(id);
      return;
    }
    const [start, end] = from < to ? [from, to] : [to, from];
    for (const memoryId of orderedIds.slice(start, end + 1)) {
      this.ids.add(memoryId);
    }
    this.active = true;
  }

  selectAll(orderedIds: string[]) {
    if (orderedIds.length === 0) return;
    for (const id of orderedIds) this.ids.add(id);
    this.#anchor = orderedIds[0];
    this.active = true;
  }

  clear() {
    this.active = false;
    this.ids.clear();
    this.#anchor = null;
  }
}
