import { goto } from "$app/navigation";
import { page } from "$app/state";
import { buildSearchUrl } from "$lib/utils/searchUrl";
import { search } from "./search.svelte";

export const COMPOSER_INPUT = '[data-composer] [contenteditable="true"]';

let openComposer: (() => void) | null = null;
let pending = false;

export function registerComposerStart(open: () => void): () => void {
  openComposer = open;
  if (pending) {
    pending = false;
    open();
  }
  return () => {
    if (openComposer === open) openComposer = null;
  };
}

export function startNote() {
  search.cancelPush();
  search.text = "";
  if (openComposer) openComposer();
  else {
    pending = true;
    const scope =
      page.url.pathname === "/" ? page.url.searchParams.get("space") : null;
    void goto(buildSearchUrl([], scope)).finally(() => {
      pending = false;
    });
  }
}
