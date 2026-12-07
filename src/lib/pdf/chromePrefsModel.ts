export type ArmableTool = "text" | "pen" | "highlight" | "shape";

export interface Prefs {
  dockHidden: boolean;
  lastTool: ArmableTool | null;
}

const TOOLS: readonly ArmableTool[] = ["text", "pen", "highlight", "shape"];

export function sanitizePrefs(raw: unknown): Prefs {
  const value =
    raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  const lastTool = TOOLS.find(tool => tool === value.lastTool) ?? null;
  return { dockHidden: value.dockHidden === true, lastTool };
}
