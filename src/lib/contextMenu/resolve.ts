import type { Editor } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import { NodeSelection, TextSelection, type Selection } from "@tiptap/pm/state";
import { invoke } from "@tauri-apps/api/core";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { type as getOsType } from "@tauri-apps/plugin-os";
import { error as logError } from "@tauri-apps/plugin-log";
import { notice } from "$lib/runes/activity.svelte";
import { spelling } from "$lib/settings/spelling.svelte";
import { saveAttachmentCopy } from "$lib/commands/saveCopy";
import { STILL_RESTORING, stillRestoring } from "$lib/runes/restoring.svelte";
import { openExternalUrl } from "$lib/utils/externalLinks";
import { DOCK_SELECTOR } from "$lib/components/Note/dock/dockEdge";
import {
  errorKind,
  forgetMisspelling,
} from "$lib/components/Note/extensions/spellMarks";
import { contextMenu } from "./menuState.svelte";
import type { Block, Clipboard, MenuContext, Run, Spelling } from "./model";
import { pasteWithFormatting, type PlainFallback } from "./paste";
import { keepPriorSelection, meaningfulRange } from "./selection";
import { matchApostrophes, wordAt } from "./words";

export type Point = { x: number; y: number };

type WordCheck = { misspelled: boolean; suggestions: string[] };

const SPELLING_WAIT_MS = 400;

const plainFallback: PlainFallback = {
  enabled: getOsType() === "linux",
  readText: () => readText().catch(() => ""),
};
const ATTACHMENT_SRC =
  /^(?:attachment:\/\/(?:localhost\/)?|http:\/\/attachment\.localhost\/)([0-9a-fA-F]+)/;

function failed(what: string, failure: unknown, sealed: boolean) {
  if (sealed || protectedPage()) {
    void logError(`Context menu: ${what} failed (${errorKind(failure)})`);
    notice.error(`Couldn't ${what}`);
    return;
  }
  void logError(`Context menu: ${what} failed: ${String(failure)}`);
  notice.error(`Couldn't ${what}`, String(failure));
}

function guarded(what: string, run: () => unknown, sealed = false): Run {
  return async () => {
    try {
      await run();
    } catch (failure) {
      failed(what, failure, sealed);
    }
  };
}

async function copyText(text: string, confirm = true) {
  await writeText(text);
  if (confirm) notice.note("Copied");
}

function withTimeout<T>(promise: Promise<T>, ms: number) {
  return Promise.race([
    promise,
    new Promise<null>(resolve => setTimeout(() => resolve(null), ms)),
  ]);
}

export function editorAt(target: Element | null) {
  const dom = target?.closest<HTMLElement & { editor?: Editor }>(
    ".ProseMirror",
  );
  const editor = dom?.editor;
  return editor && !editor.isDestroyed ? editor : null;
}

function select(editor: Editor, selection: Selection) {
  editor.view.dispatch(editor.state.tr.setSelection(selection));
}

function nodeAround(editor: Editor, point: Point | null) {
  const { state } = editor;
  if (!point) {
    const { selection } = state;
    return selection instanceof NodeSelection
      ? { node: selection.node, pos: selection.from }
      : null;
  }
  const hit = editor.view.posAtCoords({ left: point.x, top: point.y });
  if (!hit || hit.inside < 0) return null;
  const node = state.doc.nodeAt(hit.inside);
  return node ? { node, pos: hit.inside } : null;
}

function tableAround(editor: Editor, pos: number) {
  const $pos = editor.state.doc.resolve(pos);
  for (let depth = $pos.depth; depth > 0; depth -= 1) {
    const node = $pos.node(depth);
    if (node.type.name === "table") return node;
  }
  return null;
}

function linkAround(editor: Editor, pos: number, target: Element | null) {
  const mark = editor.state.doc
    .resolve(pos)
    .marks()
    .find(entry => entry.type.name === "link");
  const href =
    mark?.attrs.href ?? target?.closest("a[href]")?.getAttribute("href");
  return typeof href === "string" && href ? href : null;
}

function deleting(editor: Editor, label: string, change: () => boolean) {
  return () => {
    if (!change()) return;
    const after = editor.state.doc;
    notice.undo(label, async () => {
      if (!editor.isDestroyed && editor.state.doc === after)
        editor.commands.undo();
    });
  };
}

function tableBlock(editor: Editor, table: PMNode): Block {
  const run =
    (
      change: (
        chain: ReturnType<Editor["chain"]>,
      ) => ReturnType<Editor["chain"]>,
    ) =>
    () => {
      change(editor.chain().focus()).run();
    };
  return {
    kind: "table",
    headerRow: table.firstChild?.firstChild?.type.name === "tableHeader",
    rowAbove: run(chain => chain.addRowBefore()),
    rowBelow: run(chain => chain.addRowAfter()),
    deleteRow: deleting(editor, "Row deleted", () =>
      editor.chain().focus().deleteRow().run(),
    ),
    columnLeft: run(chain => chain.addColumnBefore()),
    columnRight: run(chain => chain.addColumnAfter()),
    deleteColumn: deleting(editor, "Column deleted", () =>
      editor.chain().focus().deleteColumn().run(),
    ),
    toggleHeaderRow: run(chain => chain.toggleHeaderRow()),
    deleteTable: deleting(editor, "Table deleted", () =>
      editor.chain().focus().deleteTable().run(),
    ),
  };
}

function removeNode(editor: Editor, pos: number, node: PMNode, label: string) {
  return deleting(editor, label, () => {
    if (editor.state.doc.nodeAt(pos) !== node) return false;
    editor.view.dispatch(editor.state.tr.delete(pos, pos + node.nodeSize));
    editor.view.focus();
    return true;
  });
}

async function saveAttachment(attachmentId: string, name: string) {
  const saved = await saveAttachmentCopy(attachmentId, name);
  if (saved) notice.silent(`Saved ${saved.name ?? name}`);
}

function filesLeave(editor: Editor) {
  return contextMenu.editorHost(editor)?.opensFilesOutside ?? !protectedPage();
}

function imageBlock(editor: Editor, pos: number, node: PMNode): Block {
  const attachmentId =
    String(node.attrs.src ?? "").match(ATTACHMENT_SRC)?.[1] ?? null;
  const editable = editor.isEditable;
  const host = contextMenu.editorHost(editor);
  const name = String(node.attrs.alt || node.attrs.title || "image");
  const waiting = stillRestoring(attachmentId) ? STILL_RESTORING : null;
  const outside = attachmentId !== null && !waiting && filesLeave(editor);
  return {
    kind: "image",
    waiting,
    copy: outside
      ? guarded("copy the image", async () => {
          await invoke("attachments_copy_image", { attachmentId });
          notice.note("Copied");
        })
      : null,
    save: outside
      ? guarded("save the image", () => saveAttachment(attachmentId, name))
      : null,
    replace:
      editable && host
        ? guarded(
            "replace the image",
            () => host.replaceImage({ from: pos, to: pos + node.nodeSize }),
            host.sealed,
          )
        : null,
    remove: editable ? removeNode(editor, pos, node, "Image removed") : null,
  };
}

function fileBlock(editor: Editor, pos: number, node: PMNode): Block {
  const attachmentId = String(node.attrs.attachmentId ?? "");
  const name = String(node.attrs.fileName || "file");
  const waiting = stillRestoring(attachmentId) ? STILL_RESTORING : null;
  const outside = !waiting && filesLeave(editor);
  return {
    kind: "file",
    waiting,
    open: outside
      ? guarded("open the file", () =>
          invoke("attachments_open", { attachmentId }),
        )
      : null,
    reveal: outside
      ? guarded("show the file", () =>
          invoke("attachments_reveal", { attachmentId }),
        )
      : null,
    save: outside
      ? guarded("save a copy", () => saveAttachment(attachmentId, name))
      : null,
    remove: editor.isEditable
      ? removeNode(editor, pos, node, "File removed")
      : null,
  };
}

function linkBlock(editor: Editor, href: string): Block {
  const editable = editor.isEditable;
  const sealed = sealedEditor(editor);
  const hasDock = () => !!document.querySelector(DOCK_SELECTOR);
  return {
    kind: "link",
    open: guarded("open the link", () => openExternalUrl(href), sealed),
    copy: guarded("copy the link", () => copyText(href), sealed),
    edit: editable && hasDock() ? () => contextMenu.requestLinkEdit() : null,
    remove: editable
      ? deleting(editor, "Link removed", () =>
          editor.chain().focus().extendMarkRange("link").unsetLink().run(),
        )
      : null,
  };
}

async function checkWord(word: string) {
  return withTimeout(
    invoke<WordCheck>("spelling_check_word", { word }),
    SPELLING_WAIT_MS,
  ).catch(failure => {
    void logError(
      `Context menu: spelling check failed (${errorKind(failure)})`,
    );
    return null;
  });
}

async function spellingAt(
  editor: Editor,
  pos: number,
): Promise<Spelling | null> {
  if (!spelling.enabled) return null;
  const $pos = editor.state.doc.resolve(pos);
  const parent = $pos.parent;
  if (!parent.isTextblock || parent.type.spec.code) return null;
  const text = parent.textBetween(0, parent.content.size, undefined, "￼");
  const found = wordAt(text, $pos.parentOffset);
  if (!found) return null;
  const check = await checkWord(found.word);
  if (!check?.misspelled) return null;
  const from = $pos.start() + found.from;
  const to = $pos.start() + found.to;
  select(editor, TextSelection.create(editor.state.doc, from, to));
  const doc = editor.state.doc;
  const word = found.word;
  const sealed = sealedEditor(editor);
  function onWord(run: () => Promise<void>) {
    return async () => {
      if (editor.state.doc === doc)
        select(editor, TextSelection.create(doc, from, to));
      editor.view.focus();
      try {
        await run();
      } catch (failure) {
        void logError(
          `Context menu: dictionary update failed (${errorKind(failure)})`,
        );
        notice.error("Couldn't update the dictionary");
      }
    };
  }
  return {
    word,
    suggestions: check.suggestions.map(guess => matchApostrophes(word, guess)),
    replace: suggestion => {
      if (editor.state.doc !== doc) return;
      editor.view.dispatch(editor.state.tr.insertText(suggestion, from, to));
      editor.view.focus();
    },
    learn: sealed
      ? null
      : onWord(async () => {
          await invoke("spelling_learn_word", { word });
          forgetMisspelling(editor.view, word);
          notice.note(`Added “${word}” to your dictionary`);
        }),
    ignore: onWord(async () => {
      if (!sealed) await invoke("spelling_ignore_word", { word });
      forgetMisspelling(editor.view, word);
    }),
  };
}

function sealedEditor(editor: Editor) {
  return contextMenu.editorHost(editor)?.sealed ?? protectedPage();
}

function protectedPage() {
  return location.pathname.startsWith("/vault");
}

function editorClipboard(editor: Editor): Clipboard {
  const editable = editor.isEditable;
  const hasSelection = !editor.state.selection.empty;
  const native = (command: "cut" | "copy") => () => {
    editor.view.focus();
    if (!document.execCommand(command))
      failed(
        command === "cut" ? "cut" : "copy",
        "the WebView refused",
        sealedEditor(editor),
      );
  };
  if (!editable) {
    return {
      kind: "readonly",
      copySelection: hasSelection ? native("copy") : null,
      element: null,
    };
  }
  return {
    kind: "editable",
    hasSelection,
    cut: native("cut"),
    copy: native("copy"),
    paste: guarded("paste", () =>
      pasteWithFormatting(
        () => editor.view.focus(),
        text => editor.view.pasteText(text),
        plainFallback,
      ),
    ),
  };
}

export async function editorMenu(
  editor: Editor,
  target: Element | null,
  point: Point | null,
  before: Selection,
): Promise<{ context: MenuContext; restore: () => void } | null> {
  const { state, view } = editor;
  if (state.doc !== before.$anchor.doc) before = state.selection;
  else select(editor, before);
  const restore = () => {
    if (!editor.isDestroyed) editor.view.focus();
  };
  const page = contextMenu.page();

  const around = nodeAround(editor, point);
  if (around?.node.type.name === "image") {
    select(editor, NodeSelection.create(state.doc, around.pos));
    return {
      context: {
        spelling: null,
        clipboard: null,
        block: imageBlock(editor, around.pos, around.node),
        page,
      },
      restore,
    };
  }
  if (around?.node.type.name === "fileAttachment") {
    select(editor, NodeSelection.create(state.doc, around.pos));
    return {
      context: {
        spelling: null,
        clipboard: null,
        block: fileBlock(editor, around.pos, around.node),
        page,
      },
      restore,
    };
  }

  const hit = point
    ? view.posAtCoords({ left: point.x, top: point.y })?.pos
    : before.head;
  const pos = hit ?? before.head;
  const insideSelection =
    !before.empty && pos >= before.from && pos <= before.to;
  let misspelling: Spelling | null = null;
  if (!insideSelection) {
    select(editor, TextSelection.near(editor.state.doc.resolve(pos)));
    if (editor.isEditable) misspelling = await spellingAt(editor, pos);
  }

  const href = linkAround(editor, pos, target);
  const table = tableAround(editor, pos);
  const block = href
    ? linkBlock(editor, href)
    : table
      ? tableBlock(editor, table)
      : null;
  return {
    context: {
      spelling: misspelling,
      clipboard: editorClipboard(editor),
      block,
      page,
    },
    restore,
  };
}

function rangeContains(range: Range, point: Point) {
  return Array.from(range.getClientRects()).some(
    rect =>
      point.x >= rect.left &&
      point.x <= rect.right &&
      point.y >= rect.top &&
      point.y <= rect.bottom,
  );
}

type Field = HTMLInputElement | HTMLTextAreaElement;

function textField(target: Element | null): Field | null {
  const field = target?.closest("input, textarea");
  if (field instanceof HTMLTextAreaElement) return field;
  if (
    field instanceof HTMLInputElement &&
    /^(text|search|url|email|tel|)$/.test(field.type)
  ) {
    return field;
  }
  return null;
}

function fieldMenu(field: Field): {
  context: MenuContext;
  restore: () => void;
} {
  const start = field.selectionStart ?? 0;
  const end = field.selectionEnd ?? start;
  const reselect = () => {
    field.focus();
    field.setSelectionRange(start, end);
  };
  const native = (command: "cut" | "copy") => () => {
    reselect();
    document.execCommand(command);
  };
  const editable = !field.readOnly && !field.disabled;
  const clipboard: Clipboard = editable
    ? {
        kind: "editable",
        hasSelection: end > start,
        cut: native("cut"),
        copy: native("copy"),
        paste: guarded("paste", () =>
          pasteWithFormatting(
            reselect,
            text => {
              field.setRangeText(text, start, end, "end");
              field.dispatchEvent(
                new InputEvent("input", {
                  bubbles: true,
                  inputType: "insertFromPaste",
                  data: text,
                }),
              );
            },
            plainFallback,
          ),
        ),
      }
    : {
        kind: "readonly",
        copySelection: end > start ? native("copy") : null,
        element: null,
      };
  return {
    context: {
      spelling: null,
      clipboard,
      block: null,
      page: contextMenu.page(),
    },
    restore: reselect,
  };
}

export function readonlyMenu(
  target: Element | null,
  point: Point | null,
  before: Range | null,
  opener: HTMLElement | null,
): { context: MenuContext; restore: () => void } {
  const field = textField(target);
  if (field) return fieldMenu(field);

  const range = meaningfulRange(before);
  const reselect = () => keepPriorSelection(range);
  reselect();
  const insideSelection = !!range && (!point || rangeContains(range, point));
  const restore = () => {
    opener?.focus({ preventScroll: true });
    reselect();
  };

  let clipboard: Clipboard | null = null;
  if (insideSelection) {
    clipboard = {
      kind: "readonly",
      copySelection: () => {
        reselect();
        if (!document.execCommand("copy"))
          void guarded("copy", () => copyText(range!.toString(), false))();
      },
      element: null,
    };
  } else {
    const label = target?.closest<HTMLElement>("[data-copy]");
    const text = label
      ? (label.dataset.copyValue ?? label.textContent ?? "").trim()
      : "";
    if (label && text) {
      clipboard = {
        kind: "readonly",
        copySelection: null,
        element: {
          noun: label.dataset.copy!,
          copy: guarded("copy", () => copyText(text)),
        },
      };
    }
  }
  return {
    context: {
      spelling: null,
      clipboard,
      block: null,
      page: contextMenu.page(),
    },
    restore,
  };
}
