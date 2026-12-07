import type { Editor } from "@tiptap/core";
import type { MenuContext, PageActions } from "./model";
import type { MenuAnchor } from "./shell";

export type OpenMenu = {
  anchor: MenuAnchor;
  context: MenuContext;
  restore: () => void;
};

export type EditorHost = {
  replaceImage: (range: { from: number; to: number }) => Promise<void>;
  sealed: boolean;
  opensFilesOutside: boolean;
};

let current = $state.raw<OpenMenu | null>(null);
let editLinkRequest = $state(0);
let pageSource: (() => PageActions) | null = null;
const editorHosts = new WeakMap<Editor, EditorHost>();

export const contextMenu = {
  get current() {
    return current;
  },
  open(menu: OpenMenu) {
    current = menu;
  },
  close(restoreFocus = false) {
    const closing = current;
    current = null;
    if (restoreFocus) closing?.restore();
  },
  page() {
    return pageSource?.() ?? null;
  },
  get editLinkRequest() {
    return editLinkRequest;
  },
  requestLinkEdit() {
    editLinkRequest += 1;
  },
  editorHost(editor: Editor) {
    return editorHosts.get(editor) ?? null;
  },
};

export function registerEditorHost(editor: Editor, host: EditorHost) {
  editorHosts.set(editor, host);
  return () => editorHosts.delete(editor);
}

export function usePageActions(source: () => PageActions) {
  $effect(() => {
    pageSource = source;
    return () => {
      if (pageSource === source) pageSource = null;
    };
  });
}
