import { WAITING_FOR_WIFI } from "../network/copy";
import type { ModelDownloadProgress } from "../commands/models";

export interface ModelStatusInput {
  waiting: boolean;
  downloading: boolean;
  progress: ModelDownloadProgress | null;
  error: string | null;
  filesNeeded: number;
}

export function progressPercent(
  progress: ModelDownloadProgress | null,
): number | null {
  if (
    !progress ||
    progress.total_bytes === null ||
    progress.total_bytes === 0
  ) {
    return null;
  }
  return Math.round((progress.bytes_written / progress.total_bytes) * 100);
}

export function modelStatusText(input: ModelStatusInput): string {
  const { progress } = input;
  const percent = progressPercent(progress);
  const suffix = percent === null ? "" : ` (${percent}%)`;
  if (input.waiting) return WAITING_FOR_WIFI;
  if (input.downloading && progress)
    return `Downloading ${progress.file}${suffix}`;
  if (input.error && progress) {
    return `Paused at ${progress.file}${suffix}. Tap Retry, or come back to the app.`;
  }
  if (input.error) return input.error;
  if (input.downloading) return "Starting the download";
  return "";
}
