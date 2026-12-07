import { error } from "@tauri-apps/plugin-log";
import type { HandleClientError } from "@sveltejs/kit/hooks";
import {
  createErrorReporter,
  describeFailure,
  installErrorCapture,
} from "$lib/diagnostics/errorCapture";

import {
  createCrashReporter,
  sendWebviewFailure,
} from "$lib/diagnostics/crashCapture";

const logReport = createErrorReporter(error);
const crashReport = createCrashReporter(sendWebviewFailure);
function report(failure: ReturnType<typeof describeFailure>) {
  logReport(failure);
  crashReport(failure);
}
installErrorCapture(window, report);

// Benchmark builds only (VITE_BENCH=1); other builds drop this import.
if (import.meta.env.VITE_BENCH === "1")
  void import("$lib/bench").then(bench => bench.startBench());

export function handleError(input: Parameters<HandleClientError>[0]) {
  if (input.kind === "unknown") report(describeFailure("error", input.error));
}
