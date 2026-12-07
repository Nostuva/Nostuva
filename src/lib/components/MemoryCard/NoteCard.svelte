<script lang="ts">
  import type { JSONContent } from "@tiptap/core";
  import { chipPlainText } from "../Note/menus/chipText";
  import { renderNotePreview, sizePreviewImages } from "../Note/notePreview";
  import {
    cardStyleCss,
    noteDefaultStyleOf,
    resolveDefaultStyle,
  } from "../Note/extensions/textStyle";
  import { writingDefaults } from "$runes";
  import {
    concealVeilsForPreview,
    trackDecoysIn,
  } from "../Note/extensions/veil";
  import type { CardProps } from "./registry";
  import NoteMemory from "../cards/NoteMemory.svelte";
  import TodoMemory from "../cards/TodoMemory.svelte";
  import { todoItemsOf } from "./todoItems";

  let { memory, variant = "compact" }: CardProps = $props();

  const MAX_CHARS = 120;
  const MAX_PREVIEW_NODES = 14;

  interface TruncationState {
    charCount: number;
    nodeCount: number;
    wasTruncated: boolean;
    hasEllipsis: boolean;
  }

  interface TruncationContext {
    insideTableCell: boolean;
  }

  function isTableStructureNode(node: JSONContent): boolean {
    return (
      node.type === "table" ||
      node.type === "tableRow" ||
      node.type === "tableCell" ||
      node.type === "tableHeader"
    );
  }

  function isTableCellNode(node: JSONContent): boolean {
    return node.type === "tableCell" || node.type === "tableHeader";
  }

  function truncateChipNode(
    node: JSONContent,
    state: TruncationState,
  ): JSONContent | null {
    const label = chipPlainText(node) ?? "";
    if (state.charCount >= MAX_CHARS) {
      state.wasTruncated = true;
      return null;
    }
    state.charCount += label.length;
    return node;
  }

  function isRenderableLeaf(node: JSONContent): boolean {
    return (
      node.type === "horizontalRule" ||
      node.type === "image" ||
      node.type === "fileAttachment"
    );
  }

  function shouldPreserveEmptyNode(
    node: JSONContent,
    context: TruncationContext,
  ): boolean {
    return (
      isTableStructureNode(node) ||
      (context.insideTableCell && node.type === "paragraph")
    );
  }

  function shouldContinueForTableShape(
    parent: JSONContent,
    child: JSONContent,
    context: TruncationContext,
  ): boolean {
    if (parent.type === "table") return false;

    return (
      isTableStructureNode(child) ||
      (context.insideTableCell && child.type === "paragraph")
    );
  }

  function truncateTextNode(
    node: JSONContent,
    state: TruncationState,
  ): JSONContent | null {
    const text = node.text ?? "";
    if (!text) return null;

    const remaining = MAX_CHARS - state.charCount;
    if (remaining <= 0) {
      state.wasTruncated = true;
      return null;
    }

    if (text.length <= remaining) {
      state.charCount += text.length;
      return node;
    }

    state.charCount = MAX_CHARS;
    state.wasTruncated = true;
    state.hasEllipsis = true;

    return { ...node, text: `${text.slice(0, remaining).trimEnd()}...` };
  }

  function truncateNode(
    node: JSONContent,
    state: TruncationState,
    context: TruncationContext = { insideTableCell: false },
  ): JSONContent | null {
    if (node.type === "text") return truncateTextNode(node, state);
    if (chipPlainText(node) !== null) return truncateChipNode(node, state);

    const preserveEmptyNode = shouldPreserveEmptyNode(node, context);

    if (state.nodeCount >= MAX_PREVIEW_NODES && !preserveEmptyNode) {
      state.wasTruncated = true;
      return null;
    }

    state.nodeCount += 1;

    if (!node.content || node.content.length === 0) {
      return isRenderableLeaf(node) || preserveEmptyNode ? node : null;
    }

    const content: JSONContent[] = [];
    const childContext = {
      insideTableCell: context.insideTableCell || isTableCellNode(node),
    };

    for (const child of node.content) {
      if (
        node.type === "table" &&
        content.length > 0 &&
        state.nodeCount >= MAX_PREVIEW_NODES
      ) {
        state.wasTruncated = true;
        break;
      }

      if (
        state.charCount >= MAX_CHARS &&
        !shouldContinueForTableShape(node, child, context)
      ) {
        state.wasTruncated = true;
        break;
      }

      const truncatedChild = truncateNode(child, state, childContext);
      if (truncatedChild) {
        content.push(truncatedChild);
      }
    }

    if (content.length === 0 && !isRenderableLeaf(node) && !preserveEmptyNode) {
      return null;
    }

    return { ...node, content };
  }

  function appendEllipsisToNode(node: JSONContent): JSONContent | null {
    if (node.type === "text") {
      const text = node.text ?? "";
      if (!text || text.endsWith("...")) return null;

      return { ...node, text: `${text.trimEnd()}...` };
    }

    if (!node.content) return null;

    for (let index = node.content.length - 1; index >= 0; index -= 1) {
      const child = node.content[index];
      const updatedChild = appendEllipsisToNode(child);

      if (updatedChild) {
        const content = [...node.content];
        content[index] = updatedChild;
        return { ...node, content };
      }
    }

    return null;
  }

  function appendEllipsisToContent(content: JSONContent[]): JSONContent[] {
    for (let index = content.length - 1; index >= 0; index -= 1) {
      const updatedNode = appendEllipsisToNode(content[index]);

      if (updatedNode) {
        const updatedContent = [...content];
        updatedContent[index] = updatedNode;
        return updatedContent;
      }
    }

    return content;
  }

  function truncateContent(body: string | undefined): JSONContent | undefined {
    if (!body) return undefined;

    try {
      const parsed = JSON.parse(body) as JSONContent;
      if (!parsed || parsed.type !== "doc" || !parsed.content) {
        return parsed;
      }

      const state: TruncationState = {
        charCount: 0,
        nodeCount: 0,
        wasTruncated: false,
        hasEllipsis: false,
      };
      const truncatedNodes: JSONContent[] = [];

      for (const node of parsed.content) {
        if (state.charCount >= MAX_CHARS) {
          state.wasTruncated = true;
          break;
        }

        const truncatedNode = truncateNode(node, state);
        if (truncatedNode) {
          truncatedNodes.push(truncatedNode);
        }
      }

      const content =
        state.wasTruncated && !state.hasEllipsis
          ? appendEllipsisToContent(truncatedNodes)
          : truncatedNodes;

      return {
        type: "doc",
        content,
      };
    } catch {
      console.error("Failed to parse note preview content");
      return undefined;
    }
  }

  const TODO_HEIGHTS = { compact: 168, standard: 208 };
  const TODO_REASON_ROOM = 48;

  const todoItems = $derived(todoItemsOf(memory.body));
  const todoHeight = $derived(
    TODO_HEIGHTS[variant] +
      (todoItems?.some(item => item.reason) ? TODO_REASON_ROOM : 0),
  );

  const previewStyle = $derived(
    cardStyleCss(
      resolveDefaultStyle(
        noteDefaultStyleOf(memory.body),
        writingDefaults.current,
      ),
    ),
  );

  const previewHtml = $derived.by(() => {
    const truncated = truncateContent(memory.body);
    if (!truncated) return "";
    try {
      return renderNotePreview(concealVeilsForPreview(truncated));
    } catch {
      return "";
    }
  });
</script>

{#if todoItems}
  <TodoMemory
    {variant}
    height={todoHeight}
    title={memory.title ?? ""}
    items={todoItems}
  />
{:else}
  <NoteMemory {variant} title={memory.title}>
    {#if previewHtml}
      <div
        class="rich-text rich-text--card"
        style={previewStyle}
        use:trackDecoysIn={previewHtml}
        {@attach sizePreviewImages(previewHtml)}
      >
        {@html previewHtml}
      </div>
    {:else if !memory.title}
      <p class="nk-body">Empty note</p>
    {/if}
  </NoteMemory>
{/if}
