import type { Editor, Range } from "@tiptap/core";

export interface SlashCommandItem {
  title: string;
  icon: string;
  command: (props: { editor: Editor; range: Range }) => void;
}
