import {
  bookmark,
  close,
  columnLeft,
  columnRight,
  copy,
  cut,
  deleteColumn,
  deleteRow,
  download,
  edit,
  externalLink,
  folder,
  headerRow,
  ignore,
  info,
  layers,
  link,
  paste,
  replace,
  rowAbove,
  rowBelow,
  spellCheck,
  trash,
} from "$icons";

export type BlockKind = "table" | "image" | "link" | "file";

export type Run = () => void | Promise<void>;

export type Item = {
  id: string;
  label: string;
  short?: string;
  icon?: string;
  hint?: string;
  danger?: boolean;
  disabled?: boolean;
  checked?: boolean;
  accent?: boolean;
  run: Run;
};

export type Section =
  | { kind: "rows"; items: Item[] }
  | { kind: "grid"; columns: number; items: Item[] };

export type Spelling = {
  word: string;
  suggestions: string[];
  replace: (suggestion: string) => void;
  learn: Run | null;
  ignore: Run;
};

export type Clipboard =
  | {
      kind: "editable";
      hasSelection: boolean;
      cut: Run;
      copy: Run;
      paste: Run;
    }
  | {
      kind: "readonly";
      copySelection: Run | null;
      element: { noun: string; copy: Run } | null;
    };

export type TableActions = {
  headerRow: boolean;
  rowAbove: Run;
  rowBelow: Run;
  deleteRow: Run;
  columnLeft: Run;
  columnRight: Run;
  deleteColumn: Run;
  toggleHeaderRow: Run;
  deleteTable: Run;
};

export type Block =
  | ({ kind: "table" } & TableActions)
  | {
      kind: "image";
      waiting: string | null;
      copy: Run | null;
      save: Run | null;
      replace: Run | null;
      remove: Run | null;
    }
  | {
      kind: "link";
      open: Run;
      copy: Run;
      edit: Run | null;
      remove: Run | null;
    }
  | {
      kind: "file";
      waiting: string | null;
      open: Run | null;
      reveal: Run | null;
      save: Run | null;
      remove: Run | null;
    };

export type PageActions = {
  pinned: boolean;
  togglePin: Run | null;
  spaces: Run | null;
  info: Run;
  trash: Run | null;
};

export type MenuContext = {
  spelling: Spelling | null;
  clipboard: Clipboard | null;
  block: Block | null;
  page: PageActions | null;
};

function item(
  id: string,
  label: string,
  run: Run | null,
  rest: Partial<Item> = {},
): Item {
  return { id, label, run: run ?? (() => {}), disabled: !run, ...rest };
}

function waitingHint(waiting: string | null): Partial<Item> {
  return waiting ? { hint: waiting } : {};
}

function spellingSection(spelling: Spelling): Section[] {
  const replacements = spelling.suggestions.map(suggestion =>
    item(`replace:${suggestion}`, suggestion, () =>
      spelling.replace(suggestion),
    ),
  );
  const guesses = replacements.length
    ? replacements
    : [item("none", "No suggestions", null)];
  return [
    {
      kind: "rows",
      items: [
        ...guesses,
        item("dictionary", "Add to dictionary", spelling.learn, {
          icon: spellCheck,
        }),
        item("ignore", `Ignore “${spelling.word}”`, spelling.ignore, {
          icon: ignore,
        }),
      ],
    },
  ];
}

function clipboardSection(clipboard: Clipboard, mod: string): Section[] {
  if (clipboard.kind === "editable") {
    const disabled = !clipboard.hasSelection;
    return [
      {
        kind: "grid",
        columns: 3,
        items: [
          item("cut", "Cut", clipboard.cut, {
            icon: cut,
            hint: `${mod}X`,
            disabled,
          }),
          item("copy", "Copy", clipboard.copy, {
            icon: copy,
            hint: `${mod}C`,
            disabled,
          }),
          item("paste", "Paste", clipboard.paste, {
            icon: paste,
            hint: `${mod}V`,
          }),
        ],
      },
    ];
  }
  if (clipboard.copySelection) {
    return [
      {
        kind: "rows",
        items: [
          item("copy", "Copy", clipboard.copySelection, {
            icon: copy,
            hint: `${mod}C`,
          }),
        ],
      },
    ];
  }
  if (clipboard.element) {
    const { noun, copy: run } = clipboard.element;
    return [
      {
        kind: "rows",
        items: [item("copy-element", `Copy ${noun}`, run, { icon: copy })],
      },
    ];
  }
  return [];
}

function blockSection(block: Block): Section[] {
  switch (block.kind) {
    case "table":
      return [
        {
          kind: "grid",
          columns: 3,
          items: [
            item("row-above", "Row above", block.rowAbove, { icon: rowAbove }),
            item("row-below", "Row below", block.rowBelow, { icon: rowBelow }),
            item("delete-row", "Delete row", block.deleteRow, {
              icon: deleteRow,
              danger: true,
            }),
          ],
        },
        {
          kind: "grid",
          columns: 3,
          items: [
            item("column-left", "Column left", block.columnLeft, {
              icon: columnLeft,
            }),
            item("column-right", "Column right", block.columnRight, {
              icon: columnRight,
            }),
            item("delete-column", "Delete column", block.deleteColumn, {
              icon: deleteColumn,
              danger: true,
            }),
          ],
        },
        {
          kind: "rows",
          items: [
            item("header-row", "Header row", block.toggleHeaderRow, {
              icon: headerRow,
              checked: block.headerRow,
            }),
            item("delete-table", "Delete table", block.deleteTable, {
              icon: trash,
              danger: true,
            }),
          ],
        },
      ];
    case "image":
      return [
        {
          kind: "rows",
          items: [
            item("copy-image", "Copy image", block.copy, {
              icon: copy,
              ...waitingHint(block.waiting),
            }),
            item("save-image", "Save image as…", block.save, {
              icon: download,
              ...waitingHint(block.waiting),
            }),
            item("replace-image", "Replace…", block.replace, { icon: replace }),
            item("remove-image", "Remove image", block.remove, {
              icon: close,
              danger: true,
            }),
          ],
        },
      ];
    case "link":
      return [
        {
          kind: "rows",
          items: [
            item("open-link", "Open link", block.open, { icon: externalLink }),
            item("copy-link", "Copy link address", block.copy, { icon: link }),
            item("edit-link", "Edit link…", block.edit, { icon: edit }),
            item("remove-link", "Remove link", block.remove, {
              icon: close,
              danger: true,
            }),
          ],
        },
      ];
    case "file":
      return [
        {
          kind: "rows",
          items: [
            item("open-file", "Open file", block.open, {
              icon: externalLink,
              ...waitingHint(block.waiting),
            }),
            item("reveal-file", "Show in folder", block.reveal, {
              icon: folder,
              ...waitingHint(block.waiting),
            }),
            item("save-file", "Save a copy…", block.save, {
              icon: download,
              ...waitingHint(block.waiting),
            }),
            item("remove-file", "Remove file", block.remove, {
              icon: close,
              danger: true,
            }),
          ],
        },
      ];
  }
}

function pageSection(page: PageActions): Section[] {
  return [
    {
      kind: "grid",
      columns: 4,
      items: [
        item("pin", page.pinned ? "Unpin" : "Pin", page.togglePin, {
          icon: bookmark,
          accent: page.pinned,
        }),
        item("spaces", "Spaces", page.spaces, { icon: layers }),
        item("info", "Info", page.info, { icon: info }),
        item("trash", "Move to Trash", page.trash, {
          short: "Trash",
          icon: trash,
          danger: true,
        }),
      ],
    },
  ];
}

export function menuGroups(context: MenuContext, mod: string): Section[][] {
  return [
    context.spelling ? spellingSection(context.spelling) : [],
    context.clipboard ? clipboardSection(context.clipboard, mod) : [],
    context.block ? blockSection(context.block) : [],
    context.page ? pageSection(context.page) : [],
  ].filter(group => group.length > 0);
}
