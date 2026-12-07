import { invoke } from "@tauri-apps/api/core";

export function saveDiagnostics(): Promise<boolean> {
  return invoke<boolean>("save_diagnostics", {});
}

export function openLogsFolder(): Promise<void> {
  return invoke<void>("open_logs_folder", {});
}

export function getCrashReporting(): Promise<boolean> {
  return invoke<boolean>("get_crash_reporting", {});
}

export function setCrashReporting(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_crash_reporting", { enabled });
}

export function reportWebviewFailure(
  kind: string,
  frames: { source: string; line: number; column: number }[],
): Promise<void> {
  return invoke<void>("report_webview_failure", { kind, frames });
}
