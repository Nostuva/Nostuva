export const protectedCopy = {
  moveOut: {
    action: "Move out",
    question(count: number): string {
      return count === 1
        ? "Move this memory out of protection?"
        : `Move ${count} memories out of protection?`;
    },
    line: "They become readable in your library without a password.",
    busy: "Moving…",
    done(count: number): string {
      return count === 1
        ? "Moved out of protection"
        : `${count} memories moved out of protection`;
    },
    failed: "Couldn't move out of protection. Try again.",
  },
  delete: {
    action: "Delete",
  },
};
