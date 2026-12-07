import type { Editor } from "@tiptap/core";
import type { NoteCounts } from "./dock/status";
import {
  sectionToShow,
  spotToShow,
  type NoteSpot,
  type PanelRequest,
  type PanelSection,
} from "./panel/panelState";
import { writingSpace } from "./writingSpace.svelte";

interface CharacterCountStorage {
  words: () => number;
  characters: () => number;
}

export interface PanelClose {
  keyboard: boolean;
}

export interface SpotRequest {
  spot: NoteSpot;
  nonce: number;
}

function measure(editor: Editor): NoteCounts {
  const storage = editor.storage.characterCount as CharacterCountStorage;
  return { words: storage.words(), characters: storage.characters() };
}

let editor = $state.raw<Editor | null>(null);
let counts = $state<NoteCounts>({ words: 0, characters: 0 });
let panelOpen = $state(false);
let panelExpanded = $state(false);
let spotRequest = $state<SpotRequest | null>(null);
let spacesVersion = $state(0);
let awaitingSave = $state(false);
let spotNonce = 0;
let closeRequest: PanelClose = { keyboard: true };

function refreshCounts() {
  if (!editor || editor.isDestroyed) return;
  counts = measure(editor);
  awaitingSave = true;
}

export const noteChrome = {
  get editor() {
    return editor;
  },
  get counts() {
    return counts;
  },
  get awaitingSave() {
    return awaitingSave;
  },
  handedToPersistence() {
    awaitingSave = false;
  },
  get panelOpen() {
    return panelOpen;
  },
  get panelSection(): PanelSection {
    return writingSpace.panelSection;
  },
  get panelExpanded() {
    return panelExpanded;
  },
  setPanelExpanded(next: boolean) {
    panelExpanded = next;
  },
  get spotRequest() {
    return spotRequest;
  },
  get spacesVersion() {
    return spacesVersion;
  },
  get closeRequest() {
    return closeRequest;
  },
  attach(next: Editor) {
    editor = next;
    counts = measure(next);
    awaitingSave = false;
    next.on("update", refreshCounts);
    return () => {
      next.off("update", refreshCounts);
      if (editor === next) editor = null;
    };
  },
  openPanel(request?: PanelRequest) {
    writingSpace.setPanelSection(
      sectionToShow(request, writingSpace.panelSection),
    );
    const spot = spotToShow(request);
    spotRequest = spot ? { spot, nonce: (spotNonce += 1) } : null;
    panelOpen = true;
  },
  closePanel(close: PanelClose = { keyboard: true }) {
    if (!panelOpen) return;
    closeRequest = close;
    panelOpen = false;
    panelExpanded = false;
    spotRequest = null;
  },
  togglePanel() {
    if (panelOpen) this.closePanel();
    else this.openPanel();
  },
  showSection(section: PanelSection) {
    writingSpace.setPanelSection(section);
    spotRequest = null;
  },
  spacesChanged() {
    spacesVersion += 1;
  },
};
