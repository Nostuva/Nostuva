import { flushSync } from "svelte";
import type { SearchModel } from "./search.svelte";
import type { PanelName } from "./types";

export const shellUi = $state({
  panel: null as PanelName | null,
  hidden: false,
  dockAway: false,
  condensed: false,
  titleRows: 0,
  docks: 0,
  lift: 0,
  densityNote: "",
  searchFocused: false,
  searchOpen: false,
});

export function togglePanel(name: PanelName) {
  shellUi.panel = shellUi.panel === name ? null : name;
}

export function closePanel() {
  shellUi.panel = null;
}

export function revealDockSearch() {
  shellUi.searchOpen = true;
  flushSync();
}

export function foldDockSearch(search?: SearchModel) {
  search?.dismissPassword();
  shellUi.searchOpen = false;
}
