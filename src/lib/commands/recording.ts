import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { VoiceSource } from "$lib/types/voice";

export interface AudioInputDevice {
  id: string;
  name: string;
}

export interface StopVoiceRecordingResult {
  memoryId: string;
  attachmentId: string;
  durationMs: number;
}

export async function listAudioInputDevices(): Promise<AudioInputDevice[]> {
  return invoke("list_audio_input_devices");
}

export interface SealedRecordingTarget {
  spaceId: string;
  epoch: number;
}

export async function startVoiceRecording(options: {
  source: VoiceSource;
  deviceId?: string;
  title?: string;
  sealed?: SealedRecordingTarget;
}): Promise<void> {
  return invoke("start_voice_recording", {
    source: options.source,
    deviceId: options.deviceId,
    title: options.title,
    sealed: options.sealed,
  });
}

export async function pauseVoiceRecording(): Promise<void> {
  return invoke("pause_voice_recording");
}

export async function resumeVoiceRecording(): Promise<void> {
  return invoke("resume_voice_recording");
}

export interface VoiceRecordingLevel {
  peak: number;
  elapsedMs: number;
  paused: boolean;
}

export function onVoiceRecordingLevel(
  handler: (level: VoiceRecordingLevel) => void,
): Promise<UnlistenFn> {
  return listen<VoiceRecordingLevel>("voice-recording-level", event =>
    handler(event.payload),
  );
}

export async function stopVoiceRecording(): Promise<StopVoiceRecordingResult> {
  return invoke("stop_voice_recording");
}

export async function cancelVoiceRecording(): Promise<void> {
  return invoke("cancel_voice_recording");
}
