export type BackupStage =
  | "snapshot"
  | "checking"
  | "packing"
  | "verifying"
  | "matching"
  | "encrypting"
  | "saving";

export interface BackupProgress {
  stage: BackupStage;
  done: number;
  total: number;
}

const LABELS: Record<BackupStage, string> = {
  snapshot: "Copying the database",
  checking: "Checking attachments",
  packing: "Packing files",
  verifying: "Verifying the archive",
  matching: "Matching files to the database",
  encrypting: "Encrypting",
  saving: "Saving the backup",
};

export const PROTECTED_SPACES_NEED_PASSWORD =
  "You have protected spaces. Enter a backup password to export them.";

export function stageLabel(stage: BackupStage): string {
  return LABELS[stage];
}

export function stagesFor(encrypted: boolean): BackupStage[] {
  return (Object.keys(LABELS) as BackupStage[]).filter(
    stage => encrypted || stage !== "encrypting",
  );
}

export function percentOf(progress: BackupProgress): number | null {
  if (progress.total <= 0) return null;
  return Math.min(100, Math.floor((progress.done / progress.total) * 100));
}

export function describeProgress(
  progress: BackupProgress,
  encrypted: boolean,
): string {
  const stages = stagesFor(encrypted);
  const step = stages.indexOf(progress.stage) + 1;
  const percent = percentOf(progress);
  const where = `Step ${step} of ${stages.length}`;
  const label = stageLabel(progress.stage);
  return percent === null
    ? `${where} · ${label}…`
    : `${where} · ${label} · ${percent}%`;
}

export function exportFailureNeedsPassword(message: string): boolean {
  return message === PROTECTED_SPACES_NEED_PASSWORD;
}
