import { invoke } from "@tauri-apps/api/core";

export type FrontendOperation =
  "dashboard_paint" | "search_results" | "memory_open";

export interface TraceStatus {
  active: boolean;
  remainingMs: number;
  bufferedBytes: number;
  capacityBytes: number;
}

export function getTraceStatus(): Promise<TraceStatus> {
  return invoke<TraceStatus>("get_trace_status", {});
}

export function setTraceMode(active: boolean): Promise<TraceStatus> {
  return invoke<TraceStatus>("set_trace_mode", { active });
}

export function recordFrontendTiming(
  operation: FrontendOperation,
  elapsedMs: number,
): Promise<void> {
  return invoke<void>("record_frontend_timing", { operation, elapsedMs });
}
