import type { SyncStatus } from "../commands/sync";
import type { createActivityModel } from "./model";

export const ANALYSIS_IDLE_DELAY = 1500;

type ActivityModel = ReturnType<typeof createActivityModel>;

function scheduleTimeout(callback: () => void, delay: number) {
  return setTimeout(callback, delay) as ReturnType<typeof setTimeout>;
}

export function createBackgroundActivity(
  activity: ActivityModel,
  options: {
    schedule?: (
      callback: () => void,
      delay: number,
    ) => ReturnType<typeof setTimeout>;
    cancel?: (timer: ReturnType<typeof setTimeout>) => void;
  } = {},
) {
  const schedule = options.schedule ?? scheduleTimeout;
  const cancel = options.cancel ?? clearTimeout;
  const running = new Set<string>();
  const analysed = new Set<string>();
  const failed = new Set<string>();
  let analysisTimer: ReturnType<typeof setTimeout> | undefined;
  let syncChanged = false;
  let syncing = false;
  let lastSyncError: string | null = null;

  function finishAnalysisRun() {
    analysisTimer = undefined;
    if (analysed.size)
      activity.silent(
        `${analysed.size} ${analysed.size === 1 ? "memory" : "memories"} analysed`,
      );
    if (failed.size)
      activity.error(
        `Couldn't analyse ${failed.size} ${failed.size === 1 ? "memory" : "memories"}`,
        "Open Analysis to check the models and try again.",
        { label: "Open Analysis", href: "/settings/analysis" },
      );
    analysed.clear();
    failed.clear();
  }

  function cancelAnalysisTimer() {
    if (analysisTimer !== undefined) cancel(analysisTimer);
    analysisTimer = undefined;
  }

  return {
    startAnalysis(id: string, startedAt?: number) {
      cancelAnalysisTimer();
      running.add(id);
      activity.startWork(
        `analysis:${id}`,
        "analysis",
        "Analysing a memory",
        null,
        startedAt,
      );
    },
    settleAnalysis(id: string, status: string, memoryId?: string) {
      running.delete(id);
      activity.finishWork(`analysis:${id}`);
      if (memoryId && status === "completed") analysed.add(memoryId);
      if (memoryId && status === "failed") failed.add(memoryId);
      cancelAnalysisTimer();
      if (!running.size)
        analysisTimer = schedule(finishAnalysisRun, ANALYSIS_IDLE_DELAY);
    },
    syncApplied() {
      if (syncing) syncChanged = true;
    },
    sync(status: Pick<SyncStatus, "state" | "progress" | "error">) {
      if (status.state === "syncing") {
        syncing = true;
        activity.startWork(
          "sync",
          "sync",
          "Syncing memories",
          status.progress?.total
            ? Math.min(1, status.progress.done / status.progress.total)
            : null,
        );
        return;
      }
      activity.finishWork("sync");
      if (
        status.state === "error" &&
        status.error &&
        status.error !== lastSyncError
      ) {
        lastSyncError = status.error;
        activity.error("Couldn't sync memories", status.error, {
          label: "Open Devices",
          href: "/settings/devices",
        });
      }
      if (status.state === "idle") {
        const errors = activity.pendingErrors.filter(
          event => event.title === "Couldn't sync memories",
        );
        const recovered = lastSyncError !== null || errors.length > 0;
        if (syncing && (syncChanged || recovered))
          activity.silent(
            recovered ? "Sync is working again" : "Memories synced",
          );
        lastSyncError = null;
        for (const event of errors) activity.resolve(event.id);
      }
      syncing = false;
      syncChanged = false;
    },
    dispose() {
      cancelAnalysisTimer();
      finishAnalysisRun();
    },
  };
}
