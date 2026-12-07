<script lang="ts">
  import { registerEditorHost } from "$lib/contextMenu/menuState.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import {
    SpellMarks,
    recheckSpelling,
    type Ranges,
  } from "./extensions/spellMarks";
  import { spelling } from "$lib/settings/spelling.svelte";
  import { protectedFilePick } from "$lib/runes/protectedFilePick.svelte";
  import { onMount, tick } from "svelte";
  import { warn } from "@tauri-apps/plugin-log";
  import { createLowlight, all } from "lowlight";
  import type { JSONContent } from "@tiptap/core";
  import { Selection } from "@tiptap/pm/state";
  import { inBlankBlock, linkForSelection } from "./dock/commands";

  import { Editor } from "@tiptap/core";
  import CodeBlockLowlight from "@tiptap/extension-code-block-lowlight";
  import { Placeholder, CharacterCount, UndoRedo } from "@tiptap/extensions";

  import { invalidate } from "$app/navigation";
  import { ingestFiles, ingestPaths } from "$lib/commands";
  import { reviewImport, type ImportReview } from "$lib/privacy/reviewImport";
  import {
    attachmentUrl,
    type DropPoint,
    parseInvokeError,
    isDisplayableImage,
    pathBasename,
    readClipboardContent,
    registerFileDropHandler,
  } from "$lib/utils";
  import { memoryStore } from "$lib/memoryStore";
  import { receiveNoteFiles } from "$lib/memoryStore/noteFileIntake";
  import { notice, taskSelection, writingDefaults } from "$runes";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
  import {
    createSlashCommandsExtension,
    type BlockInsertion,
  } from "./slashCommands";
  import DatePickerLayer from "./DatePickerLayer.svelte";
  import { DateMenu } from "./menus/dateMenu";
  import { TagMenu } from "./menus/tagMenu";
  import { createTagBinding } from "./menus/tagBinding";
  import { TagChipSync } from "./menus/tagSync";
  import { DateChipView, TagChipView } from "./menus/chipNodeViews.svelte";
  import type { DatePickRequest } from "./menus/types";
  import { FileAttachmentExtension } from "./FileAttachmentExtension.svelte";
  import { BlockHandles } from "./blocks/blockHandles";
  import { ClickBelow } from "./blocks/clickBelow";
  import BlockInspect, {
    type InspectRequest,
  } from "./blocks/BlockInspect.svelte";
  import "./blocks/blocks.css";
  import { keyboardShortcutsExtension } from "./keyboardShortcuts";
  import { createTaskCompletionTracker } from "./taskCompletionTracker";
  import { createTaskItemNodeView } from "./TaskItemNodeView.svelte";
  import {
    createEditorImageExtension,
    createSharedNoteExtensions,
  } from "./tiptapExtensions";
  import EditorDock from "./dock/EditorDock.svelte";
  import {
    caretScrollDelta,
    DOCK_SELECTOR,
    dockTopEdge,
    overlapUnderDock,
    scrollParentOf,
  } from "./dock/dockEdge";
  import {
    defaultStyleCss,
    getNoteDefaultStyle,
    resolveDefaultStyle,
    withLineWidthDefault,
    sameDefaultStyle,
    type DefaultStyle,
  } from "./extensions/textStyle";
  import "./extensions/columns/columns.css";
  import "./extensions/table/tableControls.css";

  interface Props {
    autosave?: boolean;
    /** Initial content. Changes after mount are ignored. */
    content?: string | JSONContent;
    editable?: boolean;
    memoryId?: string;
    onSave?: (content: JSONContent) => void;
    onSaveSettled?: () => void;
    onManualSave?: () => void | Promise<void>;
    onImmersive?: () => void;
    onHeader?: () => void;
    onToolbar?: () => void;
    scrollMode?: "self" | "page";
    onEditorReady?: (editor: Editor, isEmpty: boolean) => void;
    registerFlush?: (flush: () => void) => (() => void) | undefined;
    onEmptyChange?: (isEmpty: boolean) => void;
    placeholder?: string;
    className?: string;
    showToolbar?: boolean;
    lineWidthDefault?: number;
  }

  const lowlight = createLowlight(all);
  const AUTOSAVE_DELAY_MS = 1000;
  const TAG_SUGGESTION_LIMIT = 8;

  let {
    autosave = true,
    content,
    editable = true,
    memoryId,
    onSave,
    onSaveSettled,
    onManualSave,
    onImmersive,
    onHeader,
    onToolbar,
    scrollMode = "self",
    onEditorReady,
    registerFlush,
    onEmptyChange,
    placeholder = "What's on your mind?",
    className = "",
    showToolbar = true,
    lineWidthDefault,
  }: Props = $props();

  const store = memoryStore();

  let element: HTMLDivElement | undefined;
  let root: HTMLDivElement | undefined;

  let editorRef: Editor | null = $state(null);
  let noteDefaultStyle = $state<DefaultStyle>({});
  const defaultStyle = $derived(
    defaultStyleCss(
      withLineWidthDefault(
        resolveDefaultStyle(noteDefaultStyle, writingDefaults.current),
        lineWidthDefault,
      ),
    ),
  );
  let isEditorEmpty = true;
  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let lastEmittedSnapshot = "";

  const completionTracker = createTaskCompletionTracker(() => editorRef);

  function stringifyContent(value: JSONContent | undefined): string {
    return value ? JSON.stringify(value) : "";
  }

  function clearSaveTimer() {
    if (saveTimer !== null) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
  }

  function parseContent(
    raw: string | JSONContent | undefined,
  ): JSONContent | undefined {
    if (!raw) return undefined;

    if (typeof raw === "string") {
      try {
        return JSON.parse(raw) as JSONContent;
      } catch {
        void warn(`Failed to parse editor content: ${raw.length} characters`);
        return undefined;
      }
    }

    return raw;
  }

  function syncEmptyState(editor: Editor) {
    const nextIsEmpty = editor.isEmpty;
    if (nextIsEmpty === isEditorEmpty) return;

    isEditorEmpty = nextIsEmpty;
    onEmptyChange?.(nextIsEmpty);
  }

  function emitAutosave(editor: Editor) {
    if (!autosave || !onSave || editor.isDestroyed) return;

    const nextContent = editor.getJSON();
    const nextSnapshot = JSON.stringify(nextContent);

    if (nextSnapshot !== lastEmittedSnapshot) {
      lastEmittedSnapshot = nextSnapshot;
      onSave(nextContent);
    }
    onSaveSettled?.();
  }

  function scheduleAutosave(editor: Editor) {
    if (!autosave || !onSave) return;

    clearSaveTimer();

    saveTimer = setTimeout(() => {
      saveTimer = null;
      emitAutosave(editor);
    }, AUTOSAVE_DELAY_MS);
  }

  type EmbedSource = File | { path: string };

  async function embedFileIntoEditor(
    source: EmbedSource,
    options: {
      editor?: Editor | null;
      range?: { from: number; to: number };
      requireExistingMemory?: boolean;
      insertBelow?: BlockInsertion;
      reviewed?: ImportReview;
    } = {},
  ) {
    const editor = options.editor ?? editorRef;
    if (!editor) return;

    const fileName =
      source instanceof File ? source.name : pathBasename(source.path);

    if (options.requireExistingMemory && !memoryId) {
      const knownMimeType = source instanceof File ? source.type : "";
      if (isDisplayableImage(knownMimeType)) {
        notice.error(
          "Save the note first",
          "Images need a saved note to belong to, so locked spaces can encrypt them.",
        );
        return;
      }
    }

    const reviewed =
      options.reviewed ??
      (await reviewImport(
        source instanceof File ? { files: [source] } : { paths: [source.path] },
      ));
    if (reviewed.skipped > 0) return;

    const result = await store.embedFile(memoryId, source, reviewed);

    if (options.insertBelow?.doc === editor.state.doc) {
      const { state, view } = editor;
      view.dispatch(
        state.tr.setSelection(options.insertBelow.selection.resolve(state.doc)),
      );
    }
    const chain = editor.chain().focus();
    if (options.insertBelow) {
      inBlankBlock(chain, editor);
    } else if (options.range) {
      chain.deleteRange(options.range);
    }

    if (isDisplayableImage(result.mimeType)) {
      chain.setImage({ src: attachmentUrl(result.attachmentId) }).run();
      return;
    }

    chain
      .setFileAttachment({
        attachmentId: result.attachmentId,
        fileName,
        fileSize: result.byteSize,
        mimeType: result.mimeType,
      })
      .run();
  }

  async function handleFilePaste(): Promise<boolean> {
    const { files, paths } = await readClipboardContent();
    return handleIncomingFiles(files, paths);
  }

  function placeCaretAt(editor: Editor, point: DropPoint) {
    const hit = editor.view.posAtCoords({ left: point.x, top: point.y });
    if (!hit) return;
    const { state, view } = editor;
    const target = Selection.near(state.doc.resolve(hit.pos));
    view.dispatch(state.tr.setSelection(target));
  }

  async function handleIncomingFiles(
    files: File[],
    paths: string[],
    dropPoint?: DropPoint,
  ): Promise<boolean> {
    if (files.length + paths.length === 0 || !editorRef) return false;

    try {
      if (isEditorEmpty && store.allows("newMemoriesFromDrop")) {
        await ingestFiles({ files, createMemory: true });
        await ingestPaths({ paths, createMemory: true });
        await invalidate("memories:list");
        return true;
      }

      const review = await reviewImport({ files, paths });
      const sources: EmbedSource[] = [
        ...review.files,
        ...review.paths.map(path => ({ path })),
      ];
      if (dropPoint) placeCaretAt(editorRef, dropPoint);
      for (const source of sources) {
        try {
          await embedFileIntoEditor(source, {
            reviewed: { ...review, skipped: 0 },
          });
        } catch (error) {
          const fileName =
            source instanceof File ? source.name : pathBasename(source.path);
          notice.error(
            store.sealed
              ? "Couldn't add a file to the note"
              : `Couldn't add "${fileName}" to the note`,
            store.sealed ? undefined : parseInvokeError(error).details,
          );
        }
      }

      return true;
    } catch (error) {
      const appError = parseInvokeError(error);
      notice.error("Couldn't add the pasted files", appError.details);
      return true;
    }
  }

  const IMAGE_ACCEPT =
    "image/png,image/jpeg,image/gif,image/webp,image/bmp,image/svg+xml,image/tiff,image/avif";

  function pickSingleFile(accept?: string): Promise<File | null> {
    return new Promise(resolve => {
      const input = document.createElement("input");
      input.type = "file";
      if (accept) input.accept = accept;
      input.style.display = "none";

      function cleanup() {
        input.onchange = null;
        input.oncancel = null;
        input.remove();
      }

      input.onchange = () => {
        const file = input.files?.[0] ?? null;
        cleanup();
        resolve(file);
      };
      input.oncancel = () => {
        cleanup();
        resolve(null);
      };

      store.markPicker(input, memoryId);
      document.body.appendChild(input);
      input.click();
    });
  }

  async function handleSlashInlineImageInsert(
    editor: Editor,
    range: { from: number; to: number },
    insertBelow?: BlockInsertion,
  ) {
    try {
      const file = await pickSingleFile(IMAGE_ACCEPT);
      if (!file) return;

      await embedFileIntoEditor(file, {
        editor,
        range,
        requireExistingMemory: true,
        insertBelow,
      });
    } catch (error) {
      if (protectedFilePick.pending) return;
      const appError = parseInvokeError(error);
      notice.error("Couldn't add the image", appError.details);
    }
  }

  async function handleSlashFileInsert(
    editor: Editor,
    range: { from: number; to: number },
    insertBelow?: BlockInsertion,
  ) {
    try {
      const file = await pickSingleFile();
      if (!file) return;

      await embedFileIntoEditor(file, {
        editor,
        range,
        requireExistingMemory: true,
        insertBelow,
      });
    } catch (error) {
      if (protectedFilePick.pending) return;
      const appError = parseInvokeError(error);
      notice.error("Couldn't add the file", appError.details);
    }
  }

  let datePickRequest = $state<DatePickRequest | null>(null);

  // WebKit never re-checks text a note opens with, so Linux and macOS draw marks from the Rust checker instead.
  const ownSpellMarks = ["linux", "macos"].includes(getOsType());

  $effect(() => {
    void spelling.enabled;
    void spelling.language;
    if (!editorRef) return;
    editorRef.view.updateState(editorRef.state);
    if (ownSpellMarks) recheckSpelling(editorRef.view);
  });

  interface InspectReturn {
    scroller: HTMLElement | null;
    scrollTop: number;
    doc: Editor["state"]["doc"];
    selection: Selection;
    focused: boolean;
  }

  let inspectRequest = $state<InspectRequest | null>(null);
  let inspectReturn: InspectReturn | null = null;

  function openInspect(request: InspectRequest) {
    const editor = editorRef;
    if (!editor) return;
    const scroller = scrollParentOf(editor.view.dom) ?? editor.view.dom;
    inspectReturn = {
      scroller,
      scrollTop: scroller.scrollTop,
      doc: editor.state.doc,
      selection: editor.state.selection,
      focused: editor.view.hasFocus(),
    };
    inspectRequest = request;
  }

  async function closeInspect() {
    inspectRequest = null;
    const back = inspectReturn;
    inspectReturn = null;
    await tick();
    const editor = editorRef;
    if (!back || !editor || editor.isDestroyed) return;
    if (editor.state.doc === back.doc) {
      editor.view.dispatch(editor.state.tr.setSelection(back.selection));
    }
    if (back.focused) editor.view.focus();
    if (back.scroller) back.scroller.scrollTop = back.scrollTop;
    requestAnimationFrame(() => {
      if (back.scroller) back.scroller.scrollTop = back.scrollTop;
    });
  }

  onMount(() => {
    void spelling.load();
    const syncTagChips = memoryId
      ? createTagBinding({
          memoryId,
          store: {
            attach: (id, names) => store.tags.attach(id, names, "chip"),
            detach: (id, names) => store.tags.detach(id, names, "chip"),
          },
          onApplied: () => void store.refresh(memoryId),
          onError: error =>
            void warn(`Couldn't sync tag chips: ${String(error)}`),
        })
      : null;
    const initialContent = parseContent(content);
    lastEmittedSnapshot = stringifyContent(initialContent);

    const editor = new Editor({
      element,
      editable,
      content: initialContent,
      editorProps: {
        attributes: () => ({
          spellcheck: String(
            spelling.enabled &&
              !ownSpellMarks &&
              store.allows("systemSpelling"),
          ),
          autocorrect:
            spelling.enabled && store.allows("systemSpelling") ? "on" : "off",
        }),
        ...(scrollMode === "page"
          ? { handleScrollToSelection: () => true }
          : {}),
        handlePaste: (view, event) => {
          const types = Array.from(event.clipboardData?.types ?? []);

          const href = linkForSelection(
            view.state.selection,
            event.clipboardData?.getData("text/plain") ?? "",
          );
          if (href && editorRef && !editorRef.isActive("codeBlock")) {
            event.preventDefault();
            return editorRef.chain().focus().setLink({ href }).run();
          }

          // Rich HTML paste (copied from another editor/browser) — let
          // ProseMirror parse it natively so formatting is fully preserved.
          if (types.includes("text/html")) return false;

          const text = event.clipboardData?.getData("text/plain") ?? "";
          const hasNativeFiles = (event.clipboardData?.files?.length ?? 0) > 0;
          const hasClipboardImage = types.some(t => t.startsWith("image/"));
          const looksLikeFilePath =
            (text.startsWith("file://") || text.startsWith("/")) &&
            !text.includes("\n") &&
            text.length < 500;

          if (hasNativeFiles || hasClipboardImage) {
            void handleFilePaste();
            return true;
          }

          if (looksLikeFilePath) {
            const { from, to } = view.state.selection;

            void handleFilePaste().then(wasHandled => {
              if (!wasHandled) {
                view.dispatch(view.state.tr.insertText(text, from, to));
              }
            });
            return true;
          }

          return false;
        },
      },
      extensions: [
        ...createSharedNoteExtensions({
          codeBlock: CodeBlockLowlight.configure({
            enableTabIndentation: true,
            tabSize: 4,
            lowlight,
          }),
          image: createEditorImageExtension(openInspect),
          taskItemNodeView: createTaskItemNodeView({
            memoryId,
            tracker: completionTracker,
          }),
        }),
        Placeholder.configure({
          placeholder,
        }),
        CharacterCount,
        UndoRedo,
        ...(editable && ownSpellMarks
          ? [
              SpellMarks.configure({
                check: texts =>
                  invoke<Ranges[]>("spelling_misspellings", { texts }),
                enabled: () => spelling.enabled,
              }),
            ]
          : []),
        createSlashCommandsExtension({
          onInlineImage:
            editable && memoryId
              ? ({ editor, range, insertBelow }) => {
                  void handleSlashInlineImageInsert(editor, range, insertBelow);
                }
              : undefined,
          onFile:
            editable && memoryId
              ? ({ editor, range, insertBelow }) => {
                  void handleSlashFileInsert(editor, range, insertBelow);
                }
              : undefined,
        }),
        FileAttachmentExtension.configure({ onInspect: openInspect }),
        ...(editable ? [BlockHandles, ClickBelow] : []),
        ...(editable
          ? [
              DateMenu.configure({
                onPickDate: request => (datePickRequest = request),
              }),
              TagMenu.configure({
                searchTags: prefix =>
                  store.tags.suggest(prefix, TAG_SUGGESTION_LIMIT),
              }),
            ]
          : []),
        DateChipView.configure({
          onEditDate: request => {
            if (editable) datePickRequest = request;
          },
        }),
        TagChipView.configure({
          getTagColor: name => store.tags.color(name),
        }),
        ...(editable && syncTagChips
          ? [TagChipSync.configure({ onChange: syncTagChips })]
          : []),
        keyboardShortcutsExtension.configure({
          onSave: onManualSave,
          onImmersive,
          onHeader,
          onToolbar,
        }),
      ],
      onUpdate: ({ editor }) => {
        syncEmptyState(editor);
        scheduleAutosave(editor);
      },
      onTransaction: ({ editor, transaction }) => {
        if (!transaction.docChanged) return;
        const next = getNoteDefaultStyle(editor);
        if (!sameDefaultStyle(noteDefaultStyle, next)) noteDefaultStyle = next;
      },
    });

    if (initialContent) {
      lastEmittedSnapshot = stringifyContent(editor.getJSON());
    }
    noteDefaultStyle = getNoteDefaultStyle(editor);

    editorRef = editor;
    isEditorEmpty = editor.isEmpty;
    onEmptyChange?.(editor.isEmpty);
    onEditorReady?.(editor, editor.isEmpty);

    const unregisterHost = registerEditorHost(editor, {
      replaceImage: range => handleSlashInlineImageInsert(editor, range),
      sealed: store.sealed,
      opensFilesOutside: store.allows("openFileOutside"),
    });

    const unregisterFileDrop = registerFileDropHandler({
      target: () => editorRef?.view.dom ?? null,
      onHover: () => {},
      onDrop: (paths, point) => void handleIncomingFiles([], paths, point),
    });

    const unregisterFlush = registerFlush?.(() => {
      clearSaveTimer();
      completionTracker.flush();
      emitAutosave(editor);
    });

    const stopReceiving = memoryId
      ? receiveNoteFiles(memoryId, files => handleIncomingFiles(files, []))
      : null;

    return () => {
      stopReceiving?.();
      unregisterHost();
      unregisterFileDrop();
      unregisterFlush?.();
      clearSaveTimer();

      if (editorRef && !editorRef.isDestroyed) {
        // Land pending completion-counter increments in the final autosave.
        completionTracker.flush();
        emitAutosave(editorRef);
        editorRef.destroy();
      }

      completionTracker.destroy();
      editorRef = null;
    };
  });

  function keepCaretAboveDock(editor: Editor) {
    if (editor.isDestroyed || !editor.isFocused) return;
    const dockTop = dockTopEdge();
    if (dockTop === null) return;
    const { view } = editor;
    const parent = scrollParentOf(view.dom);
    if (parent) {
      parent.scrollTop += overlapUnderDock(
        view.dom.getBoundingClientRect().bottom,
        dockTop,
      );
    }
    const caret = view.coordsAtPos(view.state.selection.head);
    const box = view.dom.getBoundingClientRect();
    view.dom.scrollTop += caretScrollDelta({
      caretTop: caret.top,
      caretBottom: caret.bottom,
      boxTop: box.top,
      boxBottom: box.bottom,
      dockTop,
    });
  }

  $effect(() => {
    const current = editorRef;
    if (scrollMode === "page") return;
    if (!current || current.isDestroyed || keyboardInset.height === 0) return;
    const editor: Editor = current;
    let frame = 0;
    function schedule() {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => keepCaretAboveDock(editor));
    }
    schedule();
    editor.on("selectionUpdate", schedule);
    editor.on("update", schedule);
    editor.on("focus", schedule);
    const dock = root?.querySelector(DOCK_SELECTOR);
    const dockObserver = new ResizeObserver(schedule);
    if (dock) dockObserver.observe(dock);
    return () => {
      cancelAnimationFrame(frame);
      editor.off("selectionUpdate", schedule);
      editor.off("update", schedule);
      editor.off("focus", schedule);
      dockObserver.disconnect();
    };
  });

  // Task multi-select suspends editing so taps toggle selection instead of
  // moving the caret; node-view chrome stays interactive.
  $effect(() => {
    if (!editorRef || editorRef.isDestroyed) return;
    const selectionActive =
      taskSelection.active && !!memoryId && taskSelection.memoryId === memoryId;
    editorRef.setEditable(editable && !selectionActive);
  });
</script>

<div
  bind:this={root}
  class="rich-text flex min-h-0 min-w-0 flex-col gap-2 {className}"
  style={defaultStyle}
>
  <div bind:this={element} class="editor-surface"></div>

  {#if editorRef && editable && showToolbar}
    <EditorDock editor={editorRef} onSave={onManualSave} />
  {/if}
</div>

{#if inspectRequest}
  <BlockInspect request={inspectRequest} onClose={closeInspect} />
{/if}

<DatePickerLayer
  request={datePickRequest}
  onClose={() => (datePickRequest = null)}
/>

<style>
  .editor-surface {
    position: relative;
    isolation: isolate;
    container: note-editor / inline-size;
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1 1 auto;
  }

  .editor-surface :global(.tiptap) {
    width: 100%;
    margin-inline: auto;
  }
</style>
