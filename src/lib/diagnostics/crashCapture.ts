import { reportWebviewFailure } from "../commands/diagnostics";
import type { WebviewFailure } from "./errorCapture";

export interface CrashFrame {
  source: string;
  line: number;
  column: number;
}

export function crashFrames(failure: WebviewFailure): CrashFrame[] {
  const frames: CrashFrame[] = [];
  for (const line of failure.stack.split("\n").slice(0, 64)) {
    if (/^[\w.$]*Error(?::|$)/.test(line)) continue;
    const match = line.match(/(?:@|\(|\s)([^\s()]+):(\d+):(\d+)\)?$/);
    if (match)
      frames.push({
        source: match[1],
        line: Number(match[2]),
        column: Number(match[3]),
      });
  }
  if (!frames.length && failure.source !== "unavailable")
    frames.push({
      source: failure.source,
      line: failure.line,
      column: failure.column,
    });
  return frames.reverse();
}

export function createCrashReporter(
  send: (kind: string, frames: CrashFrame[]) => Promise<void>,
  now: () => number = () => performance.now(),
) {
  let emitted: number[] = [];
  return function report(failure: WebviewFailure) {
    if (
      failure.message ===
        "ResizeObserver loop completed with undelivered notifications." ||
      failure.message === "ResizeObserver loop limit exceeded"
    )
      return;
    const time = now();
    emitted = emitted.filter(at => time - at < 60_000);
    if (emitted.length >= 20) return;
    emitted.push(time);
    void send(
      failure.kind === "error" ? "WebviewError" : "WebviewRejection",
      crashFrames(failure),
    ).catch(() => {});
  };
}

export function sendWebviewFailure(kind: string, frames: CrashFrame[]) {
  return reportWebviewFailure(kind, frames);
}
