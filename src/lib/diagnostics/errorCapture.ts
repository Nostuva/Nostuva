export interface WebviewFailure {
  kind: "error" | "unhandledrejection";
  message: string;
  source: string;
  line: number;
  column: number;
  stack: string;
}

export const WEBVIEW_ERROR_LIMIT = 20;
export const WEBVIEW_ERROR_WINDOW_MS = 60_000;

function text(value: unknown): string {
  if (value instanceof Error) return value.message.slice(0, 8192);
  if (typeof value === "string") return value.slice(0, 8192);
  if (value === null || typeof value !== "object") return String(value);
  return "Non-Error object rejection";
}

export function describeFailure(
  kind: WebviewFailure["kind"],
  value: unknown,
  source = "",
  line = 0,
  column = 0,
): WebviewFailure {
  const stack =
    (value instanceof Error ? value.stack : undefined)?.slice(0, 16_384) ??
    "Stack unavailable";
  const location = stack.match(
    /(?:@|\(|\s)((?:https?|tauri|file|asset):[^\s()]+):(\d+):(\d+)\)?/,
  );
  return {
    kind,
    message: text(value),
    source: (
      (source === "undefined" ? "" : source) ||
      location?.[1] ||
      "unavailable"
    ).slice(0, 2048),
    line: line || Number(location?.[2] ?? 0),
    column: column || Number(location?.[3] ?? 0),
    stack,
  };
}

export function createErrorReporter(
  write: (message: string) => Promise<void>,
  now: () => number = () => performance.now(),
): (failure: WebviewFailure) => void {
  let emitted: number[] = [];
  let summaryAt = -Infinity;
  function safelyWrite(message: string) {
    try {
      void write(message).catch(() => {});
    } catch {}
  }
  return function report(failure) {
    const time = now();
    emitted = emitted.filter(at => time - at < WEBVIEW_ERROR_WINDOW_MS);
    if (emitted.length < WEBVIEW_ERROR_LIMIT) {
      emitted.push(time);
      safelyWrite(`Webview failure ${JSON.stringify(failure)}`);
    } else if (time - summaryAt >= WEBVIEW_ERROR_WINDOW_MS) {
      summaryAt = time;
      safelyWrite(
        "Webview error rate limit reached: further errors suppressed until the one-minute budget recovers",
      );
    }
  };
}

export function installErrorCapture(
  target: Window,
  report: (failure: WebviewFailure) => void,
): () => void {
  function onError(event: ErrorEvent) {
    if (!event.message) return;
    report(
      describeFailure(
        "error",
        event.error ?? event.message,
        event.filename,
        event.lineno,
        event.colno,
      ),
    );
  }
  function onRejection(event: PromiseRejectionEvent) {
    report(describeFailure("unhandledrejection", event.reason));
  }
  target.addEventListener("error", onError);
  target.addEventListener("unhandledrejection", onRejection);
  return function dispose() {
    target.removeEventListener("error", onError);
    target.removeEventListener("unhandledrejection", onRejection);
  };
}
