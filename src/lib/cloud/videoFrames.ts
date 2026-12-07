import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { warn } from "@tauri-apps/plugin-log";
import { attachmentUrl } from "$lib/utils/attachmentUrl";
import { captureVideoFrames } from "$lib/utils/videoPoster";

/** Cloud AI sees a video as this many stills, never the file (4 to 8). */
const FRAME_COUNT = 6;

interface AwaitingVideo {
  memoryId: string;
  attachmentId: string;
}

let running: Promise<void> | null = null;
let again = false;

async function captureWaiting() {
  // A hidden WebView (Android in the background) can't decode video; this runs again on return.
  while (!document.hidden) {
    const waiting = await invoke<AwaitingVideo[]>(
      "cloud_videos_awaiting_frames",
    );
    if (waiting.length === 0) return;
    for (const video of waiting) {
      if (document.hidden) return;
      let frames: string[];
      try {
        frames = await captureVideoFrames(
          attachmentUrl(video.attachmentId),
          FRAME_COUNT,
        );
      } catch (error) {
        void warn(`Cloud AI frames for ${video.memoryId}: ${String(error)}`);
        if (!document.hidden)
          await invoke("fail_cloud_video_frames", { memoryId: video.memoryId });
        continue;
      }
      try {
        await invoke("save_cloud_video_frames", {
          memoryId: video.memoryId,
          frames,
        });
      } catch (error) {
        void warn(`Cloud AI frames for ${video.memoryId}: ${String(error)}`);
        // Full (at most 20 videos wait): a finished job brings the next pass. Otherwise this
        // video stopped waiting (Trash, a protected space) and the next one goes on.
        if (String(error).includes("Too many")) return;
      }
    }
  }
}

function captureSoon() {
  if (running) {
    again = true;
    return;
  }
  running = captureWaiting()
    .catch(error => void warn(`Cloud AI frames: ${String(error)}`))
    .finally(() => {
      running = null;
      if (again) {
        again = false;
        captureSoon();
      }
    });
}

function onVisible() {
  if (!document.hidden) captureSoon();
}

let afterJob: ReturnType<typeof setTimeout> | undefined;

/** A finished cloud job frees room for the next waiting videos. */
function onCloudProgress(event: { payload: { job_type?: string } }) {
  if (event.payload?.job_type !== "vlm_tagging") return;
  clearTimeout(afterJob);
  afterJob = setTimeout(captureSoon, 2000);
}

/** Captures stills for videos whose cloud job waits on them: now, when Rust queues more, after a cloud job, and on return to the app. */
export function installCloudVideoFrames(): () => void {
  captureSoon();
  const stops = [
    listen("enrichment:cloud-frames-needed", captureSoon),
    listen("enrichment:progress", onCloudProgress),
  ];
  document.addEventListener("visibilitychange", onVisible);
  return () => {
    clearTimeout(afterJob);
    document.removeEventListener("visibilitychange", onVisible);
    for (const stop of stops) void stop.then(unlisten => unlisten());
  };
}
