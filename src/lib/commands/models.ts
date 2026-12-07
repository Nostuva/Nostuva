import { invoke } from "@tauri-apps/api/core";

export interface ModelFileStatus {
  name: string;
  present: boolean;
  size_bytes: number | null;
  download_bytes: number | null;
}

export interface ModelGroupStatus {
  name: string;
  files: ModelFileStatus[];
  all_present: boolean;
}

export interface ModelDownloadProgress {
  file: string;
  bytes_written: number;
  total_bytes: number | null;
}

export interface ModelDownloadState {
  requested: boolean;
  active: boolean;
  progress: ModelDownloadProgress | null;
  error: string | null;
}

export function getModelDownloadState(): Promise<ModelDownloadState> {
  return invoke("get_model_download_state");
}

export function getModelStatus(): Promise<ModelGroupStatus[]> {
  return invoke("get_model_status");
}

export function ensureModels(): Promise<void> {
  return invoke("ensure_models");
}

export function forceRedownloadModels(): Promise<void> {
  return invoke("force_redownload_models");
}

export function cancelModelDownload(): Promise<void> {
  return invoke("cancel_model_download");
}
