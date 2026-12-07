export const TRASH_RETENTION_DAYS = 30;
const DAY_MS = 86_400_000;

function memories(count: number): string {
  return count === 1 ? "1 memory" : `${count} memories`;
}

export function daysLeft(deletedAt: number, now: number): number {
  const elapsedDays = Math.floor(Math.max(0, now - deletedAt) / DAY_MS);
  return Math.max(0, TRASH_RETENTION_DAYS - elapsedDays);
}

export function daysLeftText(days: number): string {
  if (days === 0) return "Deletes today";
  return days === 1 ? "1 day left" : `${days} days left`;
}

export function daysLeftLabel(deletedAt: number, now: number): string {
  return daysLeftText(daysLeft(deletedAt, now));
}

export const trashCopy = {
  page: {
    title: "Trash",
    intro: "Deleted memories stay 30 days, then they're gone for good.",
    emptyHeading: "Trash is empty.",
    emptyLine: "Memories you delete show up here for 30 days.",
    restore: "Restore",
    deleteNow: "Delete now",
    emptyTrash: "Empty trash",
    encrypted: "Content is encrypted",
  },
  moveToTrash: {
    heading: "Delete memory",
    helper:
      "Move this memory to Trash. It stays there for 30 days, then it's deleted for good.",
    question: "Move this memory to Trash?",
    confirm: "Move to Trash",
    busy: "Moving…",
    infoSheetLine: "Move to Trash? Stays there for 30 days.",
    noteLine: "Move this note to Trash? Stays there for 30 days.",
    bulkLine(count: number): string {
      return count === 1
        ? "Move this memory to Trash? Stays there for 30 days."
        : `Move ${count} memories to Trash? Stays there for 30 days.`;
    },
    bulkError(count: number): string {
      return `Couldn't move ${count === 1 ? "this memory" : "these memories"} to Trash. Try again.`;
    },
    cancel: "Cancel",
    sheetQuestion(count: number): string {
      return count === 1
        ? "Move this memory to Trash?"
        : `Move ${count} memories to Trash?`;
    },
    sheetLine(count: number): string {
      return `${count === 1 ? "It stays" : "They stay"} there for 30 days, then ${count === 1 ? "it's" : "they're"} deleted for good.`;
    },
  },
  vault: {
    intro:
      "Memories you delete here stay encrypted for 30 days, then they're deleted for good. Trash is readable only while this space is unlocked.",
    spaceLinkAria(count: number): string {
      return count === 0
        ? "Open trash"
        : `Open trash, ${count === 1 ? "1 memory" : `${count} memories`}`;
    },
  },
  toasts: {
    movedTitle(count: number): string {
      return count === 1
        ? "Moved to Trash"
        : `${count} memories moved to Trash`;
    },
    viewTrash: "View trash",
    restored(count: number): string {
      return count === 1 ? "Memory restored" : `${count} memories restored`;
    },
    deletedForGood(count: number): string {
      return count === 1
        ? "Memory deleted for good"
        : `${count} memories deleted for good`;
    },
    emptied: "Trash emptied",
    restoreFailed: "Couldn't restore. Try again.",
    deleteFailed: "Couldn't delete. Try again.",
    emptyFailed: "Couldn't empty trash. Try again.",
    loadFailed: "Couldn't load the trash. Try again.",
  },
  confirm: {
    deleteQuestion(count: number): string {
      return count === 1
        ? "Delete this memory for good?"
        : `Delete ${count} memories for good?`;
    },
    deleteLine: "This can't be undone.",
    deleteConfirm: "Delete now",
    deleteBusy: "Deleting…",
    emptyQuestion: "Empty trash?",
    emptyLine(count: number): string {
      return `${memories(count)} will be deleted for good. This can't be undone.`;
    },
    emptyConfirm: "Empty trash",
    emptyBusy: "Emptying…",
    cancel: "Cancel",
  },
  selection: {
    selected(count: number): string {
      return `${count} selected`;
    },
  },
};
