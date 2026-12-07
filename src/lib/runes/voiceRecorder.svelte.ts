import { invalidate } from "$app/navigation";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { error as logError } from "@tauri-apps/plugin-log";
import {
  type SealedRecordingTarget,
  cancelVoiceRecording,
  onVoiceRecordingLevel,
  pauseVoiceRecording,
  resumeVoiceRecording,
  startVoiceRecording,
  stopVoiceRecording,
} from "$lib/commands/recording";
import { needsDiscardConfirmation, pushLevel } from "$lib/utils/voice";
import { notice } from "./activity.svelte";

export const WAVEFORM_CAPACITY = 90;

type Phase = "idle" | "starting" | "recording" | "paused" | "saving";

function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  return error instanceof Error ? error.message : "Voice recording failed";
}

function createVoiceRecorder() {
  let phase = $state<Phase>("idle");
  let levels = $state<number[]>([]);
  let elapsedMs = $state(0);
  let confirmingDiscard = $state(false);
  let sealed: SealedRecordingTarget | undefined;
  let unlisten: UnlistenFn | null = null;

  async function listenForLevels() {
    unlisten = await onVoiceRecordingLevel(level => {
      elapsedMs = level.elapsedMs;
      if (!level.paused)
        levels = pushLevel(levels, level.peak, WAVEFORM_CAPACITY);
    });
  }

  function stopListening() {
    unlisten?.();
    unlisten = null;
  }

  function reset() {
    stopListening();
    phase = "idle";
    levels = [];
    elapsedMs = 0;
    confirmingDiscard = false;
    sealed = undefined;
  }

  async function begin(target?: SealedRecordingTarget) {
    if (phase !== "idle") return;
    phase = "starting";
    levels = [];
    elapsedMs = 0;
    sealed = target;
    try {
      await listenForLevels();
      await startVoiceRecording({ source: "microphone", sealed: target });
      phase = "recording";
    } catch (error) {
      const message = errorMessage(error);
      logError(`Voice recording could not start: ${message}`);
      reset();
      notice.error("Couldn't start recording", message, {
        label: "Retry",
        run: () => begin(target),
      });
    }
  }

  async function togglePause() {
    try {
      if (phase === "recording") {
        await pauseVoiceRecording();
        phase = "paused";
      } else if (phase === "paused") {
        await resumeVoiceRecording();
        phase = "recording";
      }
    } catch (error) {
      notice.error(errorMessage(error));
    }
  }

  async function stop() {
    if (phase !== "recording" && phase !== "paused") return;
    phase = "saving";
    confirmingDiscard = false;
    const target = sealed;
    try {
      await stopVoiceRecording();
      reset();
      await invalidate(target ? "vault:space" : "memories:list");
      notice.silent("Voice note saved");
    } catch (error) {
      const message = errorMessage(error);
      logError(`Voice recording could not be saved: ${message}`);
      reset();
      notice.error("Couldn't save the voice note", message);
    }
  }

  async function discard() {
    stopListening();
    try {
      await cancelVoiceRecording();
    } catch (error) {
      logError(
        `Voice recording could not be cancelled: ${errorMessage(error)}`,
      );
    }
    reset();
  }

  function requestCancel() {
    if (phase !== "recording" && phase !== "paused") return;
    if (needsDiscardConfirmation(elapsedMs)) {
      confirmingDiscard = true;
      return;
    }
    void discard();
  }

  function keepRecording() {
    confirmingDiscard = false;
  }

  function forgetSealed(spaceId?: string) {
    if (!sealed || (spaceId && sealed.spaceId !== spaceId)) return;
    reset();
  }

  return {
    get phase() {
      return phase;
    },
    get open() {
      return phase !== "idle";
    },
    get levels() {
      return levels;
    },
    get elapsedMs() {
      return elapsedMs;
    },
    get confirmingDiscard() {
      return confirmingDiscard;
    },
    begin,
    togglePause,
    stop,
    requestCancel,
    confirmDiscard: discard,
    keepRecording,
    forgetSealed,
  };
}

export const voiceRecorder = createVoiceRecorder();
