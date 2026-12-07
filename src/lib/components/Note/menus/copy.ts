export const editorMenuCopy = {
  date: {
    today: "Today",
    tomorrow: "Tomorrow",
    yesterday: "Yesterday",
    pick: "Date…",
    pickerHeading: "Pick a date",
    closeLabel: "Close date menu",
  },
  tag: {
    noMatches: "No matching tags",
    noTagsYet: "No tags yet. Keep typing to create one.",
    typeToFind: "Type to find a tag",
    create: (query: string) => `Create tag “${query}”`,
    closeLabel: "Close tag menu",
  },
  block: {
    closeLabel: "Close block menu",
  },
  close: "Close",
  escHint: "Esc to close",
  dateChipLabel: (date: string) => `Date: ${date}. Change date.`,
  tagChipLabel: (tag: string) => `Tag: ${tag}`,
};
