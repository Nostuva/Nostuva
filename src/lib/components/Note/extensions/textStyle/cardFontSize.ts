import { Extension } from "@tiptap/core";
import { cardSizeValue } from "./sizes";

export const CardFontSize = Extension.create({
  name: "fontSize",

  addGlobalAttributes() {
    return [
      {
        types: ["textStyle"],
        attributes: {
          fontSize: {
            default: null,
            parseHTML: (element: HTMLElement) => element.style.fontSize || null,
            renderHTML: (attributes: { fontSize?: string | null }) => {
              const value = attributes.fontSize
                ? cardSizeValue(attributes.fontSize)
                : null;
              return value ? { style: `font-size: ${value}` } : {};
            },
          },
        },
      },
    ];
  },
});
