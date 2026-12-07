import { Mark, mergeAttributes } from "@tiptap/core";
import { VEIL_MARK } from "./constants";
import { createVeilPlugin } from "./plugin";
import { applyVeilToggle } from "./toggle";

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    veil: {
      toggleVeil: () => ReturnType;
    };
  }
}

export const Veil = Mark.create({
  name: VEIL_MARK,
  priority: 1000,
  inclusive: false,

  addAttributes() {
    return {
      id: {
        default: null,
        parseHTML: element => element.getAttribute("data-veil"),
        renderHTML: attributes =>
          attributes.id ? { "data-veil": attributes.id } : {},
      },
    };
  },

  parseHTML() {
    return [{ tag: "span[data-veil]" }];
  },

  renderHTML({ HTMLAttributes }) {
    return ["span", mergeAttributes(HTMLAttributes, { class: "nk-veil" }), 0];
  },

  addCommands() {
    return {
      toggleVeil:
        () =>
        ({ state, tr, dispatch }) => {
          if (dispatch) applyVeilToggle(state, tr);
          return true;
        },
    };
  },

  addProseMirrorPlugins() {
    return [createVeilPlugin()];
  },
});
