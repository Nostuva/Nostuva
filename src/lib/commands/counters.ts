import { invoke } from "@tauri-apps/api/core";
import type { CounterKind } from "$lib/types/counters";

export async function setCounterKind(
  memoryId: string,
  kind: Exclude<CounterKind, "increase_manual">,
): Promise<void> {
  return invoke("set_counter_kind", { memoryId, kind });
}

export async function convertDueCountersNow(): Promise<void> {
  return invoke("convert_due_counters_now");
}

export async function setCounterContinueAsSince(
  memoryId: string,
  enabled: boolean,
): Promise<void> {
  return invoke("set_counter_continue_as_since", { memoryId, enabled });
}
