import { uiPreferences } from "$lib/runes/uiPreferences.svelte";
import {
  SAVE_PULSE_MIN_MS,
  nextCountMode,
  toggleFocus,
  type FocusState,
} from "./writingSpace";
import type { PanelSection } from "./panel/panelState";
import type { SaveState } from "./dock/status";

type HeaderChange = (apply: () => void) => void;

let dockMinimized = $state(false);
let headerShown = $state(true);
let saveState = $state<SaveState>("saved");
let savePulse = $state(false);

let headerChange: HeaderChange | null = null;
let beforeFocus: FocusState | null = null;
let pulseTimer: ReturnType<typeof setTimeout> | null = null;

function clearPulseTimer() {
  if (pulseTimer === null) return;
  clearTimeout(pulseTimer);
  pulseTimer = null;
}

function applyHeader(next: boolean, alongside?: () => void) {
  if (next === headerShown && !alongside) return;
  const commit = () => {
    headerShown = next;
    alongside?.();
  };
  if (headerChange) headerChange(commit);
  else commit();
}

export const writingSpace = {
  get countMode() {
    return uiPreferences.get("writingSpace").countMode;
  },
  rotateCount() {
    const prefs = uiPreferences.get("writingSpace");
    uiPreferences.set("writingSpace", {
      ...prefs,
      countMode: nextCountMode(prefs.countMode),
    });
  },
  get dockMinimized() {
    return dockMinimized;
  },
  setDockMinimized(next: boolean) {
    dockMinimized = next;
  },
  toggleDock() {
    dockMinimized = !dockMinimized;
  },
  get headerShown() {
    return headerShown;
  },
  toggleHeader() {
    applyHeader(!headerShown);
  },
  enterNote() {
    headerShown = true;
    dockMinimized = false;
    beforeFocus = null;
  },
  get panelSection() {
    return uiPreferences.get("writingSpace").panelSection;
  },
  setPanelSection(next: PanelSection) {
    const prefs = uiPreferences.get("writingSpace");
    if (next === prefs.panelSection) return;
    uiPreferences.set("writingSpace", { ...prefs, panelSection: next });
  },
  registerHeaderChange(handler: HeaderChange) {
    headerChange = handler;
    return () => {
      if (headerChange === handler) headerChange = null;
    };
  },
  toggleFocusMode() {
    const toggled = toggleFocus({ headerShown, dockMinimized }, beforeFocus);
    beforeFocus = toggled.before;
    applyHeader(toggled.next.headerShown, () => {
      dockMinimized = toggled.next.dockMinimized;
    });
  },
  get saveState() {
    return saveState;
  },
  get savePulse() {
    return savePulse;
  },
  setSaveState(next: SaveState) {
    saveState = next;
    if (next !== "saved") {
      clearPulseTimer();
      savePulse = true;
      return;
    }
    if (!savePulse || pulseTimer !== null) return;
    pulseTimer = setTimeout(() => {
      pulseTimer = null;
      savePulse = false;
    }, SAVE_PULSE_MIN_MS);
  },
  reset() {
    clearPulseTimer();
    savePulse = false;
    saveState = "saved";
  },
};
