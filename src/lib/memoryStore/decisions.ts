export type ProtectedDecision =
  | { readonly protected: "supported" }
  | { readonly protected: "blocked"; readonly reason: string };

const supported = { protected: "supported" } as const;

function blocked(reason: string) {
  return { protected: "blocked", reason } as const;
}

export const PROTECTED_DECISIONS = {
  edit: supported,
  pin: supported,
  date: supported,
  tags: supported,
  trash: supported,
  counter: supported,
  embedFile: supported,
  info: supported,
  capture: supported,
  resolveConflict: supported,
  moveOut: supported,
  moveToUnlockedSpace: supported,
  restoreFromTrash: supported,
  pdfAnnotate: supported,
  pdfExport: supported,
  copyText: supported,
  reminders: blocked(
    "Owner decision 2026-11-17: reminders and repeat stay hidden inside protected Spaces",
  ),
  spaces: blocked(
    "A plain Space membership would show the memory outside its protection",
  ),
  openFileOutside: blocked(
    "Another app would keep a readable copy (follow-up, owner decision 2026-11-18)",
  ),
  revealFile: blocked("A protected file has no readable file on disk to show"),
  systemSpelling: blocked(
    "The system spellchecker and autocorrect can learn typed words outside the app",
  ),
  dictionary: blocked(
    "A learned word would be stored in the shared dictionary outside the Space",
  ),
  analysis: blocked(
    "Ordinary analysis writes to the plain index (follow-up: private meaning search, owner decision 2026-11-18)",
  ),
  linkScreenshots: blocked(
    "Screenshots run through the plain capture queue (follow-up: private link screenshots, owner decision 2026-11-18)",
  ),
  hiddenTags: blocked(
    "Changing hidden tags after protection is a follow-up (owner decision 2026-11-18)",
  ),
  dashboardVisibility: blocked(
    "Protected members never reach the dashboard; showing them would reveal them",
  ),
  plainSearchHistory: blocked(
    "Protected search text is never stored or sent to the plain search",
  ),
  plainVoiceDetails: blocked(
    "A protected memory has no plain voice row; asking for one would send its id to the plain database",
  ),
  debugPanel: blocked(
    "The developer panel reads plain rows by memory id and copies them to the clipboard",
  ),
  newMemoriesFromDrop: blocked(
    "Drop files on the Space grid to create separate protected memories",
  ),
  saveCopy: supported,
  mediaDetails: supported,
  removeMetadata: blocked(
    "Removing metadata from a protected original is unavailable. Save a copy without metadata.",
  ),
  shareFile: blocked(
    "The share sheet needs a readable temporary file. Save a copy to a destination you choose.",
  ),

  imagePage: supported,
  videoPage: supported,
  filePage: supported,
  voicePage: supported,
  linkPage: supported,
  pdfPage: supported,
  spaceTools: supported,
  bulkActions: supported,
  spaceSettings: supported,
  newSpaceFromSelection: blocked(
    "Creating a Space from selection would move the selection out of protection",
  ),
  removeSpaceMembership: blocked(
    "A protected memory has one placement. Use Move to space to change it",
  ),
  protectSpace: blocked("This Space is already protected"),
  removeProtection: supported,
  deleteSpace: supported,
  spaceImports: supported,
} as const satisfies Record<string, ProtectedDecision>;

export type ProtectedAction = keyof typeof PROTECTED_DECISIONS;

export function protectedAllows(action: ProtectedAction): boolean {
  return PROTECTED_DECISIONS[action].protected === "supported";
}
