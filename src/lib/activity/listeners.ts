import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { error as logError } from "@tauri-apps/plugin-log";
import { getSyncStatus, type SyncStatus } from "$lib/commands/sync";
import { listRunningActivity } from "$lib/commands/activity";
import { activity } from "$lib/runes/activity.svelte";
import { createBackgroundActivity } from "./background";
import {
  percentOf,
  stageLabel,
  type BackupProgress,
} from "$lib/utils/backupProgress";
import type { NetworkState } from "$lib/commands/network";

export async function startActivityListeners() {
  const unlisteners: UnlistenFn[] = [];
  const settled = new Set<string>();
  let hydrating = true;
  let syncRevision = 0;
  const background = createBackgroundActivity(activity);
  try {
    unlisteners.push(
      await listen<{ job_id: string }>("enrichment:running", ({ payload }) => {
        settled.delete(payload.job_id);
        background.startAnalysis(payload.job_id);
      }),
    );
    unlisteners.push(
      await listen<{ job_id: string; memory_id: string; status: string }>(
        "enrichment:progress",
        ({ payload }) => {
          if (hydrating) settled.add(payload.job_id);
          background.settleAnalysis(
            payload.job_id,
            payload.status,
            payload.memory_id,
          );
        },
      ),
    );
    unlisteners.push(
      await listen<{ job_id: string }>(
        "enrichment:cancelled",
        ({ payload }) => {
          if (hydrating) settled.add(payload.job_id);
          background.settleAnalysis(payload.job_id, "cancelled");
        },
      ),
    );
    unlisteners.push(
      await listen<SyncStatus>("sync:status", ({ payload }) => {
        syncRevision++;
        background.sync(payload);
      }),
    );
    unlisteners.push(await listen("sync:applied", background.syncApplied));
    unlisteners.push(
      await listen<BackupProgress>("backup:progress", ({ payload }) => {
        const percent = percentOf(payload);
        for (const job of activity.work.filter(job => job.kind === "backup")) {
          activity.startWork(
            job.id,
            "backup",
            `${job.label.split(" · ")[0]} · ${stageLabel(payload.stage)}`,
            percent === null ? null : percent / 100,
          );
        }
      }),
    );
    unlisteners.push(
      await listen<NetworkState>("network:state", ({ payload }) => {
        if (payload.waiting.includes("modelDownload"))
          activity.finishWork("models");
      }),
    );
    const revision = syncRevision;
    const [running, status] = await Promise.all([
      listRunningActivity(),
      getSyncStatus(),
    ]);
    for (const job of running)
      if (!settled.has(job.id)) background.startAnalysis(job.id, job.startedAt);
    if (revision === syncRevision) background.sync(status);
  } catch (error) {
    void logError(`Activity listeners could not start: ${String(error)}`);
  } finally {
    hydrating = false;
    settled.clear();
  }
  return () => {
    unlisteners.forEach(unlisten => unlisten());
    background.dispose();
  };
}
