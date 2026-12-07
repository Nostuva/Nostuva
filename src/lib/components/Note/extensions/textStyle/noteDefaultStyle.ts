import { Extension, type Editor } from "@tiptap/core";
import {
  DEFAULT_STYLE_KEYS,
  mergeDefaultStyle,
  sanitizeDefaultStyle,
  sameDefaultStyle,
  type DefaultStyle,
  type DefaultStylePatch,
} from "./defaultStyle";

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    noteDefaultStyle: {
      setNoteDefaultStyle: (patch: DefaultStylePatch) => ReturnType;
      clearNoteDefaultStyle: () => ReturnType;
    };
  }
}

export function getNoteDefaultStyle(editor: Editor): DefaultStyle {
  return sanitizeDefaultStyle(editor.state.doc.attrs);
}

export const NoteDefaultStyle = Extension.create({
  name: "noteDefaultStyle",

  addGlobalAttributes() {
    return [
      {
        types: ["doc"],
        attributes: Object.fromEntries(
          DEFAULT_STYLE_KEYS.map(key => [
            key,
            { default: null, rendered: false },
          ]),
        ),
      },
    ];
  },

  addStorage() {
    return {};
  },

  addCommands() {
    return {
      setNoteDefaultStyle:
        patch =>
        ({ state, tr, dispatch }) => {
          const current = sanitizeDefaultStyle(state.doc.attrs);
          const next = mergeDefaultStyle(current, patch);
          if (sameDefaultStyle(current, next)) return true;
          if (dispatch) {
            for (const key of DEFAULT_STYLE_KEYS) {
              tr.setDocAttribute(key, next[key] ?? null);
            }
          }
          return true;
        },
      clearNoteDefaultStyle:
        () =>
        ({ commands }) =>
          commands.setNoteDefaultStyle(
            Object.fromEntries(DEFAULT_STYLE_KEYS.map(key => [key, null])),
          ),
    };
  },
});
