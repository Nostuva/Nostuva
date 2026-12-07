import { markInputRule } from "@tiptap/core";
import Highlight, { inputRegex } from "@tiptap/extension-highlight";
import { normalizeHex } from "./colorMath";
import { highlightFill, palette } from "./palette";
import { HIGHLIGHT_CHORD } from "../../chords";

function lastColourOf(storage: { lastColor: string | null }): string {
  return (
    storage.lastColor ?? palette().find(colour => colour.id === "amber")!.hex
  );
}

function colourFromStyle(element: HTMLElement): string | null {
  const background = element.style.backgroundColor;
  const channels = /rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)/.exec(background);
  if (!channels) return normalizeHex(background);
  const [, red, green, blue] = channels;
  return normalizeHex(
    `#${[red, green, blue]
      .map(channel => Number(channel).toString(16).padStart(2, "0"))
      .join("")}`,
  );
}

export const PaletteHighlight = Highlight.extend({
  addStorage() {
    return { lastColor: null as string | null };
  },

  addAttributes() {
    return {
      color: {
        default: null,
        parseHTML: (element: HTMLElement) =>
          normalizeHex(element.getAttribute("data-color") ?? "") ??
          colourFromStyle(element),
        renderHTML: (attributes: { color?: string | null }) => {
          const fill = attributes.color
            ? highlightFill(attributes.color)
            : null;
          if (!fill) return {};
          return {
            "data-color": attributes.color,
            style: `background-color: ${fill}; color: inherit`,
          };
        },
      },
    };
  },

  addCommands() {
    const parent = this.parent?.() ?? {};
    const remember = (attributes?: { color?: string | null }) => {
      const colour = attributes?.color ? normalizeHex(attributes.color) : null;
      if (colour) this.storage.lastColor = colour;
    };
    return {
      ...parent,
      setHighlight: attributes => props => {
        remember(attributes);
        return parent.setHighlight!(attributes)(props);
      },
      toggleHighlight: attributes => props => {
        remember(attributes);
        return parent.toggleHighlight!(attributes)(props);
      },
    };
  },

  addKeyboardShortcuts() {
    return {
      [HIGHLIGHT_CHORD]: () =>
        this.editor.isActive(this.name)
          ? this.editor.commands.unsetHighlight()
          : this.editor.commands.setHighlight({
              color: lastColourOf(this.storage),
            }),
    };
  },

  addInputRules() {
    return [
      markInputRule({
        find: inputRegex,
        type: this.type,
        getAttributes: () => ({ color: lastColourOf(this.storage) }),
      }),
    ];
  },
});
