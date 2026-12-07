import {
  getTraceStatus,
  setTraceMode,
  type TraceStatus,
} from "$lib/commands/tracing";
import { notice } from "$runes";

let status = $state<TraceStatus | null>(null);
let saving = $state(false);

export const traceMode = {
  get active() {
    return status?.active ?? false;
  },
  get remainingMinutes() {
    return Math.ceil((status?.remainingMs ?? 0) / 60_000);
  },
  get saving() {
    return saving;
  },
  async refresh() {
    try {
      status = await getTraceStatus();
    } catch {}
  },
  async set(active: boolean) {
    saving = true;
    try {
      status = await setTraceMode(active);
    } catch {
      notice.error("Couldn't change trace mode");
    } finally {
      saving = false;
    }
  },
};
