import { flushSync, mount, unmount } from "svelte";
import type { NodeViewRenderer } from "@tiptap/core";
import TaskItemNode from "./TaskItemNode.svelte";
import type { TaskItemState } from "./tiptapExtensions";
import type { TaskCompletionTracker } from "./taskCompletionTracker";

const TASK_STATE_CYCLE: Record<TaskItemState, TaskItemState> = {
  pending: "completed",
  completed: "canceled",
  canceled: "pending",
};

export function createTaskItemNodeView(options: {
  memoryId?: string;
  tracker: TaskCompletionTracker;
}): NodeViewRenderer {
  return ({ node, editor, getPos }) => {
    const dom = document.createElement("li");
    dom.setAttribute("data-type", "taskItem");

    const contentDOM = document.createElement("div");
    contentDOM.classList.add("task-item-content");

    const currentAttrs = $state({
      id: (node.attrs.id ?? null) as string | null,
      state: (node.attrs.state ?? "pending") as TaskItemState,
      comment: (node.attrs.comment ?? null) as string | null,
      completedCount: (node.attrs.completedCount ?? 0) as number,
    });

    function syncDomAttrs() {
      dom.setAttribute("data-task-state", currentAttrs.state);
      dom.setAttribute(
        "data-checked",
        String(currentAttrs.state === "completed"),
      );
      if (currentAttrs.id) dom.setAttribute("data-task-id", currentAttrs.id);
    }
    syncDomAttrs();

    function currentNode() {
      const pos = getPos();
      if (typeof pos !== "number") return null;
      const found = editor.state.doc.nodeAt(pos);
      if (!found || found.type.name !== "taskItem") return null;
      return { pos, node: found };
    }

    function cycleState() {
      setState(TASK_STATE_CYCLE[currentAttrs.state] ?? "pending");
    }

    function deleteTask() {
      const found = currentNode();
      if (!found) return;
      editor
        .chain()
        .focus()
        .deleteRange({ from: found.pos, to: found.pos + found.node.nodeSize })
        .run();
    }

    function setState(next: TaskItemState) {
      const found = currentNode();
      if (!found) return;
      const previous = (found.node.attrs.state ?? "pending") as TaskItemState;
      editor.view.dispatch(
        editor.state.tr.setNodeMarkup(found.pos, undefined, {
          ...found.node.attrs,
          state: next,
          checked: next === "completed",
        }),
      );
      if (found.node.attrs.id) {
        options.tracker.onStateChange(found.node.attrs.id, previous, next);
      }
    }

    function setComment(comment: string | null) {
      const found = currentNode();
      if (!found) return;
      if ((found.node.attrs.comment ?? null) === comment) return;
      editor.view.dispatch(
        editor.state.tr.setNodeMarkup(found.pos, undefined, {
          ...found.node.attrs,
          comment,
        }),
      );
    }

    const component = mount(TaskItemNode, {
      target: dom,
      props: {
        get id() {
          return currentAttrs.id;
        },
        get taskState() {
          return currentAttrs.state;
        },
        get comment() {
          return currentAttrs.comment;
        },
        get completedCount() {
          return currentAttrs.completedCount;
        },
        memoryId: options.memoryId ?? null,
        contentEl: contentDOM,
        isEditable: () => editor.isEditable,
        onCycle: cycleState,
        onSetState: setState,
        onDelete: deleteTask,
        onSetComment: setComment,
      },
    });
    // ProseMirror must find contentDOM in the node view when it places the caret.
    flushSync();

    return {
      dom,
      contentDOM,
      update(updatedNode) {
        if (updatedNode.type.name !== "taskItem") return false;
        currentAttrs.id = updatedNode.attrs.id ?? null;
        currentAttrs.state = updatedNode.attrs.state ?? "pending";
        currentAttrs.comment = updatedNode.attrs.comment ?? null;
        currentAttrs.completedCount = updatedNode.attrs.completedCount ?? 0;
        syncDomAttrs();
        return true;
      },
      // Chrome (checkbox, pill, comment box) mutates outside ProseMirror.
      ignoreMutation(mutation) {
        return !contentDOM.contains(mutation.target);
      },
      // Let chrome elements receive their own events (button clicks, typing
      // in the comment box) instead of ProseMirror.
      stopEvent(event) {
        const target = event.target;
        return (
          target instanceof Node &&
          dom.contains(target) &&
          !contentDOM.contains(target)
        );
      },
      destroy() {
        unmount(component);
      },
    };
  };
}
