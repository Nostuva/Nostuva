// Benchmark runner. Loaded only when the frontend is built with VITE_BENCH=1
// (see src/hooks.client.ts) and run only when the `bench` Rust feature hands it a plan.
import { invoke } from "@tauri-apps/api/core";
import { frameWhen, startFrames } from "./frames";
import { CardWatch } from "./readiness";
import { Runner } from "./runner";
import type { BenchPlan } from "./types";

function epoch(at: number) {
  return performance.timeOrigin + at;
}

function progress(entry: Record<string, unknown>) {
  void invoke("bench_progress", {
    entry: { ...entry, epochMs: Date.now() },
  }).catch(() => {});
}

async function watchCold(watch: CardWatch) {
  let firstCardAt: number | null = null;
  let openingGoneAt: number | null = null;
  const readyAt = await frameWhen(now => {
    if (openingGoneAt === null) {
      const opening = document.querySelector("[data-opening]");
      const phase = opening?.getAttribute("data-opening");
      if (!opening || phase === "leaving" || phase === "done")
        openingGoneAt = now;
    }
    if (location.pathname !== "/") return false;
    if (firstCardAt === null && watch.anyReady(now)) firstCardAt = now;
    return watch.allReady(now) && openingGoneAt !== null;
  }, 120_000);
  return {
    navigationStartEpochMs: Math.round(performance.timeOrigin),
    firstCardReadyMs: firstCardAt === null ? null : Math.round(firstCardAt),
    openingGoneMs: openingGoneAt === null ? null : Math.round(openingGoneAt),
    dashboardReadyMs: readyAt === null ? null : Math.round(readyAt),
    dashboardReadyEpochMs: readyAt === null ? null : Math.round(epoch(readyAt)),
  };
}

export async function startBench() {
  startFrames();
  const watch = new CardWatch();
  const cold = watchCold(watch);
  const plan = await invoke<BenchPlan | null>("bench_plan").catch(() => null);
  if (!plan) return;
  const started = Date.now();
  const coldResult = await cold;
  const coldWithLaunch = {
    ...coldResult,
    launchToNavigationStartMs:
      coldResult.navigationStartEpochMs - plan.launchedAtEpochMs,
    launchToDashboardReadyMs:
      coldResult.dashboardReadyEpochMs === null
        ? null
        : coldResult.dashboardReadyEpochMs - plan.launchedAtEpochMs,
  };
  progress({ type: "cold", ...coldWithLaunch });
  const runner = new Runner(plan, watch, progress);
  let hiddenCount = 0;
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") hiddenCount++;
  });
  const watchdog = new Promise<void>(resolve =>
    setTimeout(() => {
      runner.out.errors.push(`watchdog: stopped after ${plan.maxMinutes} min`);
      resolve();
    }, plan.maxMinutes * 60_000),
  );
  await Promise.race([
    runner.run().catch(error => {
      runner.out.errors.push(`run: ${String(error)}`);
    }),
    watchdog,
  ]);
  const result = {
    schema: 1,
    runId: plan.runId,
    repetition: plan.repetition,
    commit: __NOSTUVA_COMMIT__,
    startedEpochMs: started,
    finishedEpochMs: Date.now(),
    environment: {
      userAgent: navigator.userAgent,
      innerWidth,
      innerHeight,
      devicePixelRatio,
      hiddenCount,
      visibility: document.visibilityState,
      requestVideoFrameCallback:
        "requestVideoFrameCallback" in HTMLVideoElement.prototype,
    },
    cold: coldWithLaunch,
    ...runner.out,
  };
  await invoke("bench_finish", { result });
}
