import type { AnyExtension, CommandProps } from "@tiptap/core";
import Subscript from "@tiptap/extension-subscript";
import Superscript from "@tiptap/extension-superscript";
import TextAlign from "@tiptap/extension-text-align";
import { TextStyleKit } from "@tiptap/extension-text-style";
import { CardFontSize } from "./cardFontSize";
import { ClearFormatting } from "./clearFormatting";
import { PaletteHighlight } from "./highlight";
import { NoteDefaultStyle } from "./noteDefaultStyle";

function exclusiveScript<T extends typeof Subscript | typeof Superscript>(
  mark: T,
  rival: string,
): T {
  const label = mark.name === "subscript" ? "Subscript" : "Superscript";
  return mark.extend({
    excludes: rival,
    addCommands() {
      return {
        [`set${label}`]:
          () =>
          ({ chain }: CommandProps) =>
            chain().unsetMark(rival).setMark(this.name).run(),
        [`toggle${label}`]:
          () =>
          ({ chain, editor }: CommandProps) =>
            editor.isActive(this.name)
              ? chain().unsetMark(this.name).run()
              : chain().unsetMark(rival).setMark(this.name).run(),
        [`unset${label}`]:
          () =>
          ({ commands }: CommandProps) =>
            commands.unsetMark(this.name),
      };
    },
  }) as T;
}

export const TEXT_ALIGNMENTS = ["left", "center", "right", "justify"] as const;

export type TextAlignment = (typeof TEXT_ALIGNMENTS)[number];

export function createTextStyleExtensions({
  card = false,
}: { card?: boolean } = {}): AnyExtension[] {
  return [
    TextStyleKit.configure(card ? { fontSize: false } : {}),
    ...(card ? [CardFontSize] : []),
    exclusiveScript(Subscript, "superscript"),
    exclusiveScript(Superscript, "subscript"),
    PaletteHighlight,
    TextAlign.configure({
      types: ["heading", "paragraph"],
      alignments: [...TEXT_ALIGNMENTS],
    }),
    NoteDefaultStyle,
    ClearFormatting,
  ];
}

export {
  cardStyleCss,
  defaultStyleCss,
  defaultStyleVars,
  noteDefaultStyleOf,
  resolveDefaultStyle,
  resolveProperty,
  sameDefaultStyle,
  sanitizeDefaultStyle,
  FULL_LINE_WIDTH,
  NOTE_PAGE_LINE_WIDTH,
  withLineWidthDefault,
  STYLE_LIMITS,
  TODAYS_LOOK,
  type DefaultStyle,
  type DefaultStyleKey,
  type DefaultStylePatch,
} from "./defaultStyle";
export { getNoteDefaultStyle } from "./noteDefaultStyle";
export { clearFormattingTransaction } from "./clearFormatting";
export {
  FONTS,
  fontById,
  fontByStack,
  installBundledFonts,
  type FontEntry,
} from "./fonts";
export {
  HIGHLIGHT_ALPHA,
  highlightFill,
  isHexColour,
  palette,
  paletteEntryFor,
  type PaletteColour,
} from "./palette";
export {
  CUSTOM_SIZE_PX,
  SIZE_STEPS,
  cardSizeValue,
  clampCustomSize,
  customSizeValue,
  isCustomSize,
  sizeStepFor,
  type SizeStep,
} from "./sizes";
