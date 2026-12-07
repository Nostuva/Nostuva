<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import type { ChainedCommands, Editor } from "@tiptap/core";
  import type { Mark, Slice } from "@tiptap/pm/model";
  import { TextSelection } from "@tiptap/pm/state";
  import { notice } from "$runes";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { formFactor } from "$lib/runes/formFactor.svelte";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
  import { noteChrome } from "../noteChrome.svelte";
  import { contextMenu } from "$lib/contextMenu/menuState.svelte";
  import { openExternalUrl } from "$lib/utils/externalLinks";
  import { writingSpace } from "../writingSpace.svelte";
  import { dockFormOf, reduceDock, type DockAction } from "../writingSpace";
  import {
    customSizeValue,
    highlightFill,
    type TextAlignment,
  } from "../extensions/textStyle";
  import { sizePx } from "../extensions/textStyle/sizes";
  import {
    ALIGNMENT_LABELS,
    blockChoices,
    BLOCK_LABELS,
    canMoveUnit,
    CODE_LANGUAGES,
    currentBlock,
    inBlankBlock,
    moveImageIntoColumns,
    moveUnit,
    normalizeUrl,
    type BlockChoice,
    type BlockKind,
    type UploadSource,
  } from "./commands";
  import { MAX_COLUMNS, MIN_COLUMNS } from "../extensions/columns/widths";
  import { createDockContext } from "./dockContext.svelte";
  import {
    desktopTools,
    dockGroups,
    dockRows,
    MOUSE_METRICS,
    TABLE_GROUP_STARTS,
    TOUCH_METRICS,
    type ToolId,
  } from "./plan";
  import { icons, type IconName } from "./icons";
  import DockButton from "./DockButton.svelte";
  import DockColourPanel from "./DockColourPanel.svelte";
  import DockLayoutPanel from "./DockLayoutPanel.svelte";
  import DockMenu, { type DockMenuItem } from "./DockMenu.svelte";
  import DockScroller from "./DockScroller.svelte";
  import DockSizePanel from "./DockSizePanel.svelte";
  import NoteFigure from "./NoteFigure.svelte";
  import { uploadHandlers } from "../slashCommands";
  import { readArea, TOP_GAP } from "./visibleArea";

  const COLLAPSE_MS = 220;
  const LINK_FIELD_GAP = 10;

  type MenuId =
    "block" | "size" | "colour" | "highlight" | "align" | "language" | "layout";

  interface Props {
    editor: Editor;
    onSave?: () => void | Promise<void>;
    onOpenPanel?: () => void;
    panelOpen?: boolean;
  }

  const BASE_SIZE_PX = 16;

  const BLOCK_ICONS: Record<BlockKind, IconName> = {
    text: "text",
    h1: "heading",
    h2: "heading",
    h3: "heading",
    bullet: "listBullet",
    ordered: "listNumber",
    task: "listTask",
    quote: "quote",
    code: "codeBlock",
  };

  const ALIGN_ICONS: Record<TextAlignment, IconName> = {
    left: "alignLeft",
    center: "alignCenter",
    right: "alignRight",
    justify: "alignJustify",
  };

  const POPUP_LABELS: Record<MenuId, string> = {
    block: "Block type",
    size: "Text size",
    colour: "Text colour",
    highlight: "Highlight",
    align: "Line alignment",
    language: "Code language",
    layout: "Column layout",
  };

  let { editor, onSave, onOpenPanel, panelOpen = false }: Props = $props();

  const dock = untrack(() => createDockContext(editor));
  const context = $derived(dock.current);

  let root = $state<HTMLElement>();
  let dockElement = $state<HTMLElement>();
  let openMenu = $state<MenuId | null>(null);
  let linkDraft = $state<string | null>(null);
  let linkInput = $state<HTMLInputElement>();

  let expanded = $state(false);
  let collapsing = $state(false);
  let collapseTimer: ReturnType<typeof setTimeout> | null = null;
  let selectionHidden = $state(false);

  const stacked = $derived(formFactor.compact);
  const form = $derived(dockFormOf({ minimized: false, expanded }));
  const minimized = $derived(writingSpace.dockMinimized);
  const showStatus = $derived(noteChrome.editor === editor);
  const touch = $derived(stacked);
  const metrics = $derived(touch ? TOUCH_METRICS : MOUSE_METRICS);
  const contextKind = $derived(context.kinds[0] ?? null);
  const rows = $derived(
    dockRows({
      kinds: context.kinds,
      layer: context.layer,
    }),
  );
  const panelInToolbar = $derived(!!onOpenPanel && !writingSpace.headerShown);
  const showPanelButton = $derived(rows.panel && panelInToolbar);
  const hasSecond = $derived(rows.second.length > 0 || showPanelButton);
  const secondOpen = $derived(
    hasSecond && (rows.selecting ? !selectionHidden : form === "full"),
  );
  const mainKey = $derived(rows.main.join());
  const secondKey = $derived(rows.second.join());
  const groups = $derived(dockGroups(contextKind));

  $effect(() => {
    if (!rows.selecting) selectionHidden = false;
  });

  const block = $derived.by(() => {
    void context;
    return currentBlock(editor);
  });

  const listMoves = $derived(context.listActions);
  const unitMoves = $derived.by(() => {
    void context;
    return { up: canMoveUnit(editor, -1), down: canMoveUnit(editor, 1) };
  });

  const sizeState = $derived.by(() => {
    void context;
    const raw = context.marks.fontSize;
    const base =
      parseFloat(getComputedStyle(editor.view.dom).fontSize) || BASE_SIZE_PX;
    const px = raw ? sizePx(raw, base) : null;
    return { px: Math.round(px ?? base), custom: !!raw };
  });

  function taskOrList() {
    return listMoves.itemType ?? "listItem";
  }

  function caretInEmptyBlock(): boolean {
    const { selection } = editor.state;
    return (
      selection.empty &&
      selection.$from.parent.isTextblock &&
      selection.$from.parent.content.size === 0
    );
  }

  function hasSoftKeyboard(): boolean {
    return window.matchMedia("(pointer: coarse)").matches;
  }

  // Where focusing the editor raises an on-screen keyboard, a command only does it when the editor already holds focus, a keyboard is already up for another field (the link or size input) or the command leaves an empty block to type in.
  function run(
    command: (chain: ChainedCommands) => ChainedCommands,
    typing = false,
  ) {
    const soft = hasSoftKeyboard();
    const holdsFocus = !soft || editor.isFocused || keyboardInset.height > 0;
    command(holdsFocus ? editor.chain().focus() : editor.chain()).run();
    if (typing && soft && !editor.isFocused && caretInEmptyBlock()) {
      editor.commands.focus();
    }
  }

  let lastInset = untrack(() => keyboardInset.height);
  $effect(() => {
    const height = keyboardInset.height;
    const closed = lastInset > 0 && height === 0;
    lastInset = height;
    if (!closed || !showStatus) return;
    // The panel closes the keyboard on purpose and keeps the editor focused; give it a moment to say so.
    const dom = editor.view.dom;
    const resumed = ["pointerdown", "focusin", "keydown"];
    const timer = setTimeout(() => {
      const held = dom.getAttribute("inputmode") === "none";
      if (editor.isFocused && !noteChrome.panelOpen && !held) {
        editor.commands.blur();
      }
    }, 150);
    function cancel() {
      clearTimeout(timer);
    }
    for (const type of resumed) dom.addEventListener(type, cancel, true);
    return () => {
      cancel();
      for (const type of resumed) dom.removeEventListener(type, cancel, true);
    };
  });

  let colourPanel = $state<DockColourPanel>();
  let pickerStart: {
    anchor: number;
    head: number;
    slice: Slice;
    marks: readonly Mark[] | null;
  } | null = null;

  function beginPicker() {
    const { selection, doc, storedMarks } = editor.state;
    pickerStart = {
      anchor: selection.anchor,
      head: selection.head,
      slice: doc.slice(selection.from, selection.to),
      marks: storedMarks,
    };
  }

  function revertPicker() {
    const start = pickerStart;
    if (!start) return;
    const { state, view } = editor;
    const from = Math.min(start.anchor, start.head);
    const to = Math.max(start.anchor, start.head);
    const tr = state.tr;
    if (from === to) tr.setStoredMarks(start.marks);
    else {
      tr.replace(from, to, start.slice);
      tr.setSelection(TextSelection.create(tr.doc, start.anchor, start.head));
    }
    view.dispatch(tr);
  }

  function closeMenu() {
    openMenu = null;
  }

  function moveDock(action: DockAction) {
    expanded = reduceDock({ minimized: false, expanded }, action).expanded;
  }

  $effect(() => {
    if (!minimized) return;
    openMenu = null;
    linkDraft = null;
  });

  function keepLinkFieldInView(node: HTMLElement) {
    node.style.setProperty("transition", "none", "important");
    let frame = 0;
    function fit() {
      const dockBox = node.parentElement?.getBoundingClientRect();
      if (dockBox) {
        const rowHeight =
          node
            .closest(".dock-limit")
            ?.querySelector(".status-row")
            ?.getBoundingClientRect().height ?? 0;
        const wouldTop =
          dockBox.top - rowHeight - LINK_FIELD_GAP - node.offsetHeight;
        const over = wouldTop < readArea(true).top + TOP_GAP;
        if (over !== node.classList.contains("over")) {
          node.classList.toggle("over", over);
        }
      }
      frame = requestAnimationFrame(fit);
    }
    fit();
    return () => cancelAnimationFrame(frame);
  }

  function toggleToolbar() {
    collapsing = true;
    if (collapseTimer) clearTimeout(collapseTimer);
    collapseTimer = setTimeout(() => (collapsing = false), COLLAPSE_MS);
    writingSpace.setDockMinimized(!writingSpace.dockMinimized);
  }

  function toggleSecondRow() {
    closeMenu();
    if (rows.selecting) {
      selectionHidden = !selectionHidden;
      return;
    }
    moveDock(expanded ? "collapse" : "expand");
  }

  function trigger(id: MenuId) {
    return root?.querySelector<HTMLElement>(`[data-dock="${id}"]`) ?? null;
  }

  function toggleMenu(id: MenuId) {
    linkDraft = null;
    openMenu = openMenu === id ? null : id;
  }

  function pick(
    command: (chain: ChainedCommands) => ChainedCommands,
    typing = false,
  ) {
    run(command, typing);
    closeMenu();
  }

  useLayer(
    "menu",
    () => linkDraft !== null,
    () => closeLinkField(getOsType() !== "android"),
  );

  let seenLinkRequest = contextMenu.editLinkRequest;

  $effect(() => {
    const request = contextMenu.editLinkRequest;
    if (request === seenLinkRequest) return;
    seenLinkRequest = request;
    untrack(openLinkField);
  });

  function openLinkField() {
    openMenu = null;
    linkDraft = context.linkHref ?? "";
  }

  function closeLinkField(restoreFocus = true) {
    linkDraft = null;
    if (restoreFocus) editor.commands.focus();
  }

  function applyLink() {
    const href = normalizeUrl(linkDraft ?? "");
    if (!href) {
      notice.error(
        "That link doesn't look right",
        "Enter a full web address, like https://example.com.",
      );
      return;
    }
    run(chain => chain.extendMarkRange("link").setLink({ href }));
    linkDraft = null;
  }

  function removeLink() {
    run(chain => chain.extendMarkRange("link").unsetLink());
    linkDraft = null;
  }

  function openLink() {
    if (context.linkHref) {
      void openExternalUrl(context.linkHref);
    }
  }

  const blockList = $derived.by(() => {
    const uploads = uploadHandlers(editor);
    return blockChoices({ image: !!uploads.image, file: !!uploads.file });
  });

  function isCurrentBlock(choice: BlockChoice): boolean {
    if (choice.how.kind !== "turn") return false;
    if (choice.columns) return context.columns?.count === choice.columns;
    return block === choice.id;
  }

  const blockItems = $derived<DockMenuItem[]>(
    blockList.map(choice => ({
      id: choice.id,
      label: choice.title,
      glyph: choice.icon,
      checked: isCurrentBlock(choice),
    })),
  );

  const alignItems = $derived<DockMenuItem[]>(
    (Object.keys(ALIGNMENT_LABELS) as TextAlignment[]).map(alignment => ({
      id: alignment,
      label: ALIGNMENT_LABELS[alignment],
      icon: ALIGN_ICONS[alignment],
      checked: context.align === alignment,
    })),
  );

  const languageItems = $derived<DockMenuItem[]>(
    CODE_LANGUAGES.map(language => ({
      id: language.value,
      label: language.label,
      checked: context.codeLanguage === language.value,
    })),
  );

  const languageLabel = $derived(
    CODE_LANGUAGES.find(language => language.value === context.codeLanguage)
      ?.label ?? "Plain text",
  );

  function startUpload(source: UploadSource) {
    closeMenu();
    const handler = uploadHandlers(editor)[source];
    if (!handler) return;
    const at = editor.state.selection.from;
    handler({
      editor,
      range: { from: at, to: at },
      insertBelow: {
        selection: editor.state.selection.getBookmark(),
        doc: editor.state.doc,
      },
    });
  }

  function pickBlock(id: string) {
    const choice = blockList.find(candidate => candidate.id === id);
    if (!choice) return;
    const { how } = choice;
    if (how.kind === "upload") startUpload(how.source);
    else if (how.kind === "insert") {
      pick(chain => how.apply(inBlankBlock(chain, editor)), true);
    } else pick(chain => how.apply(chain), true);
  }

  function pickAlign(id: string) {
    pick(chain => chain.setTextAlign(id as TextAlignment));
  }

  function pickLanguage(id: string) {
    pick(chain => chain.updateAttributes("codeBlock", { language: id }));
  }

  function applySize(px: number) {
    const size = customSizeValue(px);
    if (size) run(chain => chain.setFontSize(size));
  }

  const menuSpecs: Record<
    "block" | "align" | "language",
    { label: string; items: DockMenuItem[]; pick: (id: string) => void }
  > = {
    block: {
      label: POPUP_LABELS.block,
      get items() {
        return blockItems;
      },
      pick: pickBlock,
    },
    align: {
      label: POPUP_LABELS.align,
      get items() {
        return alignItems;
      },
      pick: pickAlign,
    },
    language: {
      label: POPUP_LABELS.language,
      get items() {
        return languageItems;
      },
      pick: pickLanguage,
    },
  };

  function focusEditor() {
    editor.commands.focus();
  }

  function enabledItems(): HTMLElement[] {
    if (!root) return [];
    return [...root.querySelectorAll<HTMLElement>("[data-dock-item]")].filter(
      item =>
        !(item as HTMLButtonElement).disabled && !item.closest('[role="menu"]'),
    );
  }

  function syncTabStops() {
    const items = enabledItems();
    const current = items.find(item => item.tabIndex === 0) ?? items[0];
    for (const item of items) item.tabIndex = item === current ? 0 : -1;
  }

  function handleKeydown(event: KeyboardEvent) {
    const target = event.target as HTMLElement;
    if (event.key === "Escape") {
      if (openMenu) {
        event.preventDefault();
        event.stopPropagation();
        const id = openMenu;
        if (id === "colour" || id === "highlight") colourPanel?.cancel();
        openMenu = null;
        trigger(id)?.focus();
      } else if (linkDraft === null) {
        event.preventDefault();
        focusEditor();
      }
      return;
    }
    if (target.tagName === "INPUT") return;
    const menu = target.closest<HTMLElement>('[role="menu"]');
    const items = menu
      ? [...menu.querySelectorAll<HTMLElement>("[data-menu-item]")]
      : enabledItems();
    const index = items.indexOf(target);
    if (index < 0) return;
    const forward = menu ? ["ArrowDown", "ArrowRight"] : ["ArrowRight"];
    const backward = menu ? ["ArrowUp", "ArrowLeft"] : ["ArrowLeft"];
    let next = -1;
    if (forward.includes(event.key)) next = (index + 1) % items.length;
    else if (backward.includes(event.key))
      next = (index - 1 + items.length) % items.length;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = items.length - 1;
    if (next < 0) return;
    event.preventDefault();
    items[next].focus();
  }

  function handleFocusin(event: FocusEvent) {
    const target = event.target as HTMLElement;
    if (!target.matches("[data-dock-item]")) return;
    for (const item of enabledItems()) item.tabIndex = item === target ? 0 : -1;
  }

  async function openPopupMenu(id: MenuId, event: MouseEvent) {
    toggleMenu(id);
    if (event.detail !== 0 || !openMenu) return;
    await tick();
    root?.querySelector<HTMLElement>('[role="menu"] [data-menu-item]')?.focus();
  }

  $effect(() => {
    void mainKey;
    void secondKey;
    void secondOpen;
    void stacked;
    queueMicrotask(syncTabStops);
  });

  const linkOpen = $derived(linkDraft !== null);

  $effect(() => {
    if (linkOpen && linkInput) {
      queueMicrotask(() => {
        linkInput?.focus();
        linkInput?.select();
      });
    }
  });

  onMount(() => () => dock.destroy());
</script>

{#snippet popup(
  id: MenuId,
  icon: IconName | undefined,
  text: string | undefined,
  swatch?: string,
  active?: boolean,
)}
  <DockButton
    {icon}
    {text}
    {swatch}
    {id}
    {active}
    popup
    label={POPUP_LABELS[id]}
    expanded={openMenu === id}
    onclick={event => openPopupMenu(id, event)}
  />
{/snippet}

{#snippet sizeBody()}
  <DockSizePanel
    px={sizeState.px}
    custom={sizeState.custom}
    onApply={applySize}
    onReset={() => run(chain => chain.unsetFontSize())}
    onClose={closeMenu}
  />
{/snippet}

{#snippet textColourBody()}
  <DockColourPanel
    bind:this={colourPanel}
    kind="text"
    current={context.marks.color}
    onPick={hex => run(chain => chain.setColor(hex))}
    onAdjust={hex => editor.chain().setColor(hex).run()}
    onBegin={beginPicker}
    onRevert={revertPicker}
    onClear={() => run(chain => chain.unsetColor())}
    onClose={closeMenu}
  />
{/snippet}

{#snippet highlightBody()}
  <DockColourPanel
    bind:this={colourPanel}
    kind="highlight"
    current={context.marks.highlight ? context.marks.highlightColor : null}
    onPick={hex => run(chain => chain.setHighlight({ color: hex }))}
    onAdjust={hex => editor.chain().setHighlight({ color: hex }).run()}
    onBegin={beginPicker}
    onRevert={revertPicker}
    onClear={() => run(chain => chain.unsetHighlight())}
    onClose={closeMenu}
  />
{/snippet}

{#snippet layoutBody()}
  {#if context.columns}
    <DockLayoutPanel
      count={context.columns.count}
      index={context.columns.index}
      widths={context.columns.widths}
      onWidth={(index, percent) =>
        run(chain => chain.setColumnWidth(index, percent))}
      onWidths={widths => run(chain => chain.setColumnWidths([...widths]))}
      onStep={direction => run(chain => chain.stepToColumn(direction))}
    />
  {/if}
{/snippet}

{#snippet popupLayer()}
  {#if openMenu}
    {@const id = openMenu}
    <span class="popup-host">
      {#if id === "size"}
        <DockMenu
          label={POPUP_LABELS.size}
          anchor={() => trigger(id)}
          content={sizeBody}
          onClose={reason => {
            closeMenu();
            if (reason === "escape") trigger(id)?.focus();
          }}
        />
      {:else if id === "colour"}
        <DockMenu
          label={POPUP_LABELS.colour}
          anchor={() => trigger(id)}
          content={textColourBody}
          onClose={reason => {
            if (reason === "escape") colourPanel?.cancel();
            closeMenu();
            if (reason === "escape") trigger(id)?.focus();
          }}
        />
      {:else if id === "layout"}
        <DockMenu
          label={POPUP_LABELS.layout}
          anchor={() => trigger(id)}
          content={layoutBody}
          onClose={reason => {
            closeMenu();
            if (reason === "escape") trigger(id)?.focus();
          }}
        />
      {:else if id === "highlight"}
        <DockMenu
          label={POPUP_LABELS.highlight}
          anchor={() => trigger(id)}
          content={highlightBody}
          onClose={reason => {
            if (reason === "escape") colourPanel?.cancel();
            closeMenu();
            if (reason === "escape") trigger(id)?.focus();
          }}
        />
      {:else}
        <DockMenu
          label={menuSpecs[id].label}
          items={menuSpecs[id].items}
          wrap={id === "block" && stacked ? 2 : 1}
          anchor={() => trigger(id)}
          onPick={menuSpecs[id].pick}
          onClose={reason => {
            closeMenu();
            if (reason === "escape") trigger(id)?.focus();
          }}
        />
      {/if}
    </span>
  {/if}
{/snippet}

{#snippet tool(id: ToolId)}
  {#if id === "undo"}
    <DockButton
      icon="undo"
      id="undo"
      label="Undo"
      disabled={!context.canUndo}
      onclick={() => run(chain => chain.undo())}
    />
  {:else if id === "redo"}
    <DockButton
      icon="redo"
      id="redo"
      label="Redo"
      disabled={!context.canRedo}
      onclick={() => run(chain => chain.redo())}
    />
  {:else if id === "block"}
    {@render popup(
      "block",
      BLOCK_ICONS[block],
      stacked ? undefined : BLOCK_LABELS[block],
    )}
  {:else if id === "bold"}
    <DockButton
      icon="bold"
      id="bold"
      label="Bold"
      active={context.marks.bold}
      onclick={() => run(chain => chain.toggleBold())}
    />
  {:else if id === "italic"}
    <DockButton
      icon="italic"
      id="italic"
      label="Italic"
      active={context.marks.italic}
      onclick={() => run(chain => chain.toggleItalic())}
    />
  {:else if id === "underline"}
    <DockButton
      icon="underline"
      id="underline"
      label="Underline"
      active={context.marks.underline}
      onclick={() => run(chain => chain.toggleUnderline())}
    />
  {:else if id === "strike"}
    <DockButton
      icon="strike"
      id="strike"
      label="Strikethrough"
      active={context.marks.strike}
      onclick={() => run(chain => chain.toggleStrike())}
    />
  {:else if id === "link"}
    <DockButton
      icon="link"
      id="link"
      label={context.marks.link ? "Edit link" : "Add link"}
      active={context.marks.link}
      onclick={openLinkField}
    />
  {:else if id === "code"}
    <DockButton
      icon="code"
      id="code"
      label="Inline code"
      active={context.marks.code}
      onclick={() => run(chain => chain.toggleCode())}
    />
  {:else if id === "size"}
    {@render popup(
      "size",
      "size",
      undefined,
      context.marks.fontSize ? "var(--nk-cyan)" : undefined,
    )}
  {:else if id === "colour"}
    {@render popup(
      "colour",
      "colour",
      undefined,
      context.marks.color ?? undefined,
    )}
  {:else if id === "highlight"}
    {@render popup(
      "highlight",
      "highlight",
      undefined,
      context.marks.highlightColor
        ? (highlightFill(context.marks.highlightColor) ?? undefined)
        : undefined,
      context.marks.highlight,
    )}
  {:else if id === "spoiler"}
    <DockButton
      icon="veil"
      id="spoiler"
      label="Spoiler"
      active={context.marks.veil}
      onclick={() => run(chain => chain.toggleVeil())}
    />
  {:else if id === "superscript"}
    <DockButton
      icon="superscript"
      id="superscript"
      label="Superscript"
      active={context.marks.superscript}
      onclick={() => run(chain => chain.toggleSuperscript())}
    />
  {:else if id === "subscript"}
    <DockButton
      icon="subscript"
      id="subscript"
      label="Subscript"
      active={context.marks.subscript}
      onclick={() => run(chain => chain.toggleSubscript())}
    />
  {:else if id === "align"}
    {@render popup("align", ALIGN_ICONS[context.align], undefined)}
  {:else if id === "clear"}
    <DockButton
      icon="clear"
      id="clear"
      label="Clear formatting"
      onclick={() => run(chain => chain.clearFormatting())}
    />
  {:else if id === "moveUp"}
    <DockButton
      icon="moveUp"
      id="moveUp"
      label="Move up"
      disabled={!unitMoves.up}
      onclick={() => moveUnit(editor, -1)}
    />
  {:else if id === "moveDown"}
    <DockButton
      icon="moveDown"
      id="moveDown"
      label="Move down"
      disabled={!unitMoves.down}
      onclick={() => moveUnit(editor, 1)}
    />
  {:else if id === "outdent"}
    <DockButton
      icon="outdent"
      id="outdent"
      label="Decrease indentation"
      disabled={!listMoves.outdent}
      onclick={() => run(chain => chain.liftListItem(taskOrList()))}
    />
  {:else if id === "indent"}
    <DockButton
      icon="indent"
      id="indent"
      label="Increase indentation"
      disabled={!listMoves.indent}
      onclick={() => run(chain => chain.sinkListItem(taskOrList()))}
    />
  {:else if id === "rowAbove"}
    <DockButton
      icon="rowAbove"
      id="rowAbove"
      label="Add row above"
      onclick={() => run(chain => chain.addRowBefore())}
    />
  {:else if id === "rowBelow"}
    <DockButton
      icon="rowBelow"
      id="rowBelow"
      label="Add row below"
      onclick={() => run(chain => chain.addRowAfter())}
    />
  {:else if id === "columnLeft"}
    <DockButton
      icon="columnLeft"
      id="columnLeft"
      label="Add column left"
      onclick={() => run(chain => chain.addColumnBefore())}
    />
  {:else if id === "columnRight"}
    <DockButton
      icon="columnRight"
      id="columnRight"
      label="Add column right"
      onclick={() => run(chain => chain.addColumnAfter())}
    />
  {:else if id === "deleteRow"}
    <DockButton
      icon="deleteRow"
      id="deleteRow"
      label="Delete row"
      onclick={() => run(chain => chain.deleteRow())}
    />
  {:else if id === "deleteColumn"}
    <DockButton
      icon="deleteColumn"
      id="deleteColumn"
      label="Delete column"
      onclick={() => run(chain => chain.deleteColumn())}
    />
  {:else if id === "headerRow"}
    <DockButton
      icon="headerRow"
      id="headerRow"
      label="Header row"
      active={context.table?.headerRow}
      onclick={() => run(chain => chain.toggleHeaderRow())}
    />
  {:else if id === "deleteTable"}
    <DockButton
      icon="deleteTable"
      id="deleteTable"
      label="Delete table"
      onclick={() => run(chain => chain.deleteTable())}
    />
  {:else if id === "addColumn"}
    <DockButton
      icon="addColumn"
      id="addColumn"
      label="Add column"
      disabled={(context.columns?.count ?? 0) >= MAX_COLUMNS}
      onclick={() => run(chain => chain.addColumn("after"), true)}
    />
  {:else if id === "removeColumn"}
    <DockButton
      icon="removeColumn"
      id="removeColumn"
      label="Remove column"
      disabled={(context.columns?.count ?? 0) <= MIN_COLUMNS}
      onclick={() => run(chain => chain.removeColumn())}
    />
  {:else if id === "layout"}
    {@render popup("layout", "ratio", stacked ? undefined : "Widths")}
  {:else if id === "unwrap"}
    <DockButton
      icon="unwrap"
      id="unwrap"
      label="Unwrap columns"
      onclick={() => run(chain => chain.unwrapColumns())}
    />
  {:else if id === "language"}
    {@render popup(
      "language",
      stacked ? undefined : "codeBlock",
      languageLabel,
    )}
  {:else if id === "linkOpen"}
    <DockButton
      icon="external"
      id="linkOpen"
      label="Open link"
      onclick={openLink}
    />
  {:else if id === "linkEdit"}
    <DockButton
      icon="edit"
      id="linkEdit"
      label="Edit link"
      onclick={openLinkField}
    />
  {:else if id === "linkRemove"}
    <DockButton
      icon="unlink"
      id="linkUnlink"
      label="Remove link"
      onclick={removeLink}
    />
  {:else if id === "intoColumn"}
    <DockButton
      icon="columns"
      id="intoColumn"
      label="Move into a column"
      disabled={context.image?.inColumns}
      onclick={() => moveImageIntoColumns(editor)}
    />
  {:else if id === "removeImage"}
    <DockButton
      icon="trash"
      id="removeImage"
      label="Remove image"
      onclick={() => run(chain => chain.deleteSelection())}
    />
  {/if}
{/snippet}

{#snippet panelButton()}
  <DockButton
    icon="panelRight"
    id="panel"
    label="Note panel"
    active={panelOpen}
    onclick={onOpenPanel}
  />
{/snippet}

{#snippet saveButton()}
  {#if onSave && !stacked}
    <button
      type="button"
      class="save"
      class:hidden={context.empty}
      disabled={context.empty}
      aria-label="Save note"
      onmousedown={event => event.preventDefault()}
      onclick={onSave}
    >
      Save
    </button>
  {/if}
{/snippet}

{#snippet linkField()}
  {#if linkDraft !== null}
    <div
      class="link-field"
      aria-label="Link editor"
      {@attach keepLinkFieldInView}
    >
      <input
        bind:this={linkInput}
        bind:value={linkDraft}
        type="url"
        inputmode="url"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        placeholder="https://example.com"
        aria-label="Link URL"
        onkeydown={event => {
          if (event.key !== "Enter") return;
          event.preventDefault();
          applyLink();
        }}
      />
      {#if context.marks.link}
        <DockButton
          icon="unlink"
          id="fieldUnlink"
          label="Remove link"
          onclick={removeLink}
        />
      {/if}
      <DockButton
        icon="close"
        id="fieldCancel"
        label="Cancel"
        onclick={() => closeLinkField()}
      />
      <DockButton
        icon="check"
        id="fieldApply"
        label="Apply link"
        active
        onclick={applyLink}
      />
    </div>
  {/if}
{/snippet}

<div class="dock-limit">
  <NoteFigure
    showCount={showStatus}
    hidden={minimized}
    onToggle={toggleToolbar}
  />
  <div class="dock-collapse" class:hidden={minimized} inert={minimized}>
    <div class="dock-clip" class:clipping={minimized || collapsing}>
      <div
        bind:this={root}
        class="dock-host"
        class:stacked
        style:--dock-button="{metrics.button}px"
        style:--dock-label="{metrics.label}px"
      >
        <div
          bind:this={dockElement}
          class="dock"
          role="toolbar"
          aria-label="Editor toolbar"
          tabindex="-1"
          data-layer={context.layer}
          data-second={secondOpen ? "open" : "closed"}
          onkeydown={handleKeydown}
          onfocusin={handleFocusin}
        >
          {@render linkField()}
          {#if stacked}
            {#if secondOpen}
              <div class="row second" data-dock-row="second">
                <DockScroller
                  row="second"
                  resetKey={secondKey}
                  onScrolled={closeMenu}
                >
                  {#each rows.second as id (id)}
                    {#if TABLE_GROUP_STARTS.includes(id)}<span
                        class="rule"
                        aria-hidden="true"
                      ></span>{/if}
                    {@render tool(id)}
                  {/each}
                </DockScroller>
                {#if showPanelButton}
                  {#if rows.second.length > 0}
                    <span class="sep" aria-hidden="true"></span>
                  {/if}
                  {@render panelButton()}
                {/if}
              </div>
            {/if}
            <div class="row main" data-dock-row="main">
              <DockScroller
                row="main"
                resetKey={mainKey}
                onScrolled={closeMenu}
              >
                {#each rows.main as id (id)}
                  {@render tool(id)}
                {/each}
              </DockScroller>
              <span class="sep" aria-hidden="true"></span>
              <span class="trail">
                {@render saveButton()}
                {#if rows.history}
                  {@render tool("undo")}
                  {@render tool("redo")}
                {/if}
                {#if hasSecond}
                  <DockButton
                    icon={secondOpen ? "chevronDown" : "chevronUp"}
                    id="expand"
                    label={secondOpen ? "Fewer controls" : "More controls"}
                    active={secondOpen}
                    onclick={toggleSecondRow}
                  />
                {/if}
              </span>
            </div>
          {:else}
            <div class="row" data-dock-row="main">
              <DockScroller row="main" resetKey={contextKind ?? ""}>
                {#each groups as id, index (id)}
                  {#if index > 0}<span class="rule" aria-hidden="true"
                    ></span>{/if}
                  <div class="group" data-dock-group={id}>
                    {#each desktopTools(id, contextKind) as toolId, toolIndex (toolId)}
                      {#if toolIndex > 0 && TABLE_GROUP_STARTS.includes(toolId)}<span
                          class="rule"
                          aria-hidden="true"
                        ></span>{/if}
                      {@render tool(toolId)}
                    {/each}
                  </div>
                {/each}
              </DockScroller>
              <span class="trail">
                {@render saveButton()}
                {#if panelInToolbar}
                  {@render panelButton()}
                {/if}
              </span>
            </div>
          {/if}
          {@render popupLayer()}
        </div>
      </div>
    </div>
  </div>
</div>

<style>
  .dock-limit {
    --status-row: 32px;
    position: sticky;
    bottom: 0;
    z-index: 1;
    flex: none;
    width: 100%;
    max-width: var(--ns-line-width, none);
    margin-inline: auto;
  }

  .dock-host {
    position: relative;
    display: flex;
    flex: none;
    justify-content: center;
    width: 100%;
    min-width: 0;
    padding-block: 0.5rem 0.75rem;
    color: rgb(255 255 255 / 0.8);
    font-family: var(--font-sans);
    -webkit-user-select: none;
    user-select: none;
  }

  .dock {
    position: relative;
    display: flex;
    flex-direction: column;
    max-width: 100%;
    border: 1px solid var(--nk-hairline);
    border-radius: 14px;
    background: rgb(6 8 12);
  }

  .dock:focus {
    outline: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 6px;
  }

  .group {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    animation: group-in 160ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .rule {
    flex: none;
    width: 1px;
    height: 18px;
    margin-inline: 4px;
    background: rgb(255 255 255 / 0.14);
  }

  .sep {
    position: relative;
    flex: none;
    width: 0;
    height: 20px;
  }

  .sep::before {
    content: "";
    position: absolute;
    inset: 0 auto 0 0;
    width: 1px;
    background: rgb(255 255 255 / 0.14);
  }

  .stacked .dock {
    width: 100%;
  }

  .stacked .row {
    gap: 0;
    padding: 2px;
  }

  .stacked.dock-host {
    padding-block: 0.25rem;
  }

  .trail {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 0;
  }

  .trail .save {
    margin-inline: 0 2px;
  }

  .popup-host {
    position: absolute;
    top: 0;
    z-index: 5;
    width: 0;
    height: 0;
  }

  .dock-collapse {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: 1fr;
    transition:
      grid-template-rows 220ms cubic-bezier(0.16, 1, 0.3, 1),
      opacity 160ms ease;
  }

  .dock-collapse.hidden {
    grid-template-rows: 0fr;
    opacity: 0;
    visibility: hidden;
    transition:
      grid-template-rows 220ms cubic-bezier(0.16, 1, 0.3, 1),
      opacity 160ms ease,
      visibility 0s linear 220ms;
  }

  .dock-clip {
    min-width: 0;
    min-height: 0;
  }

  .dock-clip.clipping {
    overflow: hidden;
  }

  @media (prefers-reduced-motion: reduce) {
    .dock-collapse {
      transition: none;
    }
  }

  .save {
    flex: none;
    min-height: var(--dock-button, 36px);
    padding: 0 14px;
    border: 1px solid rgb(127 208 240 / 0.3);
    border-radius: 999px;
    background: rgb(127 208 240 / 0.08);
    color: var(--nk-cyan-soft);
    font-size: 0.8125rem;
    font-weight: 500;
    transition:
      opacity 200ms ease,
      background-color 200ms ease;
  }

  .save:hover:not(:disabled) {
    background: rgb(127 208 240 / 0.18);
  }

  .save.hidden {
    opacity: 0;
    pointer-events: none;
  }

  .link-field {
    position: absolute;
    right: 0;
    bottom: calc(100% + 10px + var(--status-row, 0px));
    left: 0;
    z-index: 5;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 5px;
    border: 1px solid var(--nk-hairline);
    border-radius: 12px;
    background: rgb(6 8 12);
    animation: group-in 160ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .link-field:global(.over) {
    bottom: 8px;
  }

  .link-field input {
    flex: 1 1 auto;
    min-width: 0;
    height: var(--dock-button, 36px);
    padding: 0 10px;
    border: 0;
    border-radius: 8px;
    background: rgb(255 255 255 / 0.05);
    color: rgb(255 255 255 / 0.9);
    font: inherit;
    font-size: 0.875rem;
    outline: none;
    user-select: text;
  }

  .link-field input:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: -2px;
  }

  .link-field input::placeholder {
    color: rgb(255 255 255 / 0.5);
  }

  @keyframes group-in {
    from {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .group,
    .link-field {
      animation: none;
    }
    .save {
      transition: none;
    }
  }
</style>
