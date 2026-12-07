<script lang="ts">
  import type { Editor } from "@tiptap/core";
  import type { Selection } from "@tiptap/pm/state";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import { error as logError } from "@tauri-apps/plugin-log";
  import ContextMenu from "./ContextMenu.svelte";
  import { contextMenu } from "./menuState.svelte";
  import { menuGroups } from "./model";
  import { editorAt, editorMenu, readonlyMenu, type Point } from "./resolve";
  import type { MenuAnchor } from "./shell";

  const os = getOsType();
  const desktop = os === "linux" || os === "macos" || os === "windows";
  const mod = os === "macos" ? "⌘" : "Ctrl+";
  const KEYBOARD_ECHO_MS = 300;
  const POINTER_RECENT_MS = 1000;

  type Before = {
    target: Element | null;
    editor: Editor | null;
    selection: Selection | null;
    range: Range | null;
  };

  let pointerType = "mouse";
  let pointerDownAt = -Infinity;
  let before: Before | null = null;
  let keyboardOpenedAt = 0;
  let opening = 0;

  const groups = $derived(
    contextMenu.current ? menuGroups(contextMenu.current.context, mod) : [],
  );

  function snapshot(target: Element | null): Before {
    const editor = editorAt(target);
    const selection = getSelection();
    return {
      target,
      editor,
      selection: editor?.state.selection ?? null,
      range: selection?.rangeCount
        ? selection.getRangeAt(0).cloneRange()
        : null,
    };
  }

  function onPointerDown(event: PointerEvent) {
    pointerType = event.pointerType || "mouse";
    pointerDownAt = performance.now();
    if (event.button === 2 || (os === "macos" && event.ctrlKey)) {
      before = snapshot(event.target as Element);
    }
  }

  function keyboardPoint(target: Element | null): Point {
    const editor = editorAt(target);
    if (editor) {
      const caret = editor.view.coordsAtPos(editor.state.selection.head);
      return { x: caret.left, y: caret.bottom };
    }
    const rect = (target as HTMLElement | null)?.getBoundingClientRect();
    return rect
      ? { x: rect.left + Math.min(rect.width / 2, 24), y: rect.bottom }
      : { x: window.innerWidth / 2, y: window.innerHeight / 3 };
  }

  async function open(target: Element | null, point: Point | null) {
    const ticket = (opening += 1);
    const opener =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    const prior = before?.target === target ? before : snapshot(target);
    before = null;
    try {
      const editor = editorAt(target);
      const resolved =
        editor && prior.selection && prior.editor === editor
          ? await editorMenu(editor, target, point, prior.selection)
          : editor
            ? await editorMenu(editor, target, point, editor.state.selection)
            : readonlyMenu(target, point, prior.range, opener);
      if (ticket !== opening || !resolved) return;
      const { context } = resolved;
      if (
        !context.spelling &&
        !context.clipboard &&
        !context.block &&
        !context.page
      ) {
        return;
      }
      const at = point ?? keyboardPoint(target);
      const anchor: MenuAnchor = {
        x: at.x,
        y: at.y,
        origin: point ? "mouse" : "keyboard",
      };
      contextMenu.open({ anchor, context, restore: resolved.restore });
    } catch (failure) {
      void logError(`Context menu could not open: ${String(failure)}`);
    }
  }

  function onContextMenu(event: MouseEvent) {
    if (!desktop || event.defaultPrevented) return;
    if (pointerType === "touch" || pointerType === "pen") return;
    if (import.meta.env.DEV && event.shiftKey) return;
    event.preventDefault();
    if (performance.now() - keyboardOpenedAt < KEYBOARD_ECHO_MS) return;
    const fromKeyboard = performance.now() - pointerDownAt > POINTER_RECENT_MS;
    const target = fromKeyboard
      ? document.activeElement
      : (event.target as Element);
    void open(
      target,
      fromKeyboard ? null : { x: event.clientX, y: event.clientY },
    );
  }

  function onKeyDown(event: KeyboardEvent) {
    if (!desktop || event.defaultPrevented) return;
    const opens =
      event.key === "ContextMenu" || (event.shiftKey && event.key === "F10");
    if (!opens || (event.target as Element | null)?.closest(".context-menu")) {
      return;
    }
    event.preventDefault();
    keyboardOpenedAt = performance.now();
    void open(document.activeElement, null);
  }
</script>

<svelte:window
  onpointerdowncapture={onPointerDown}
  oncontextmenu={onContextMenu}
  onkeydown={onKeyDown}
/>

{#if contextMenu.current && groups.length}
  <ContextMenu
    {groups}
    anchor={contextMenu.current.anchor}
    onClose={restoreFocus => contextMenu.close(restoreFocus)}
  />
{/if}
