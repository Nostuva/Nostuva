import { FrameStream, type StreamSlice } from "$lib/scene/room/stream";
import { duckClip, eventFrames, type GardenScene } from "./garden";
import type { DuckEntry } from "./pack";
import type { DuckImage } from "./renderer";

const EVENT_AHEAD = 30;
const SLEEP_AHEAD = 12;
const EMPTY: StreamSlice = { offset: 0, length: 0 };

interface Track {
  event: FrameStream;
  sleep: FrameStream;
  eventEntries: (DuckEntry | undefined)[];
  sleepEntries: (DuckEntry | undefined)[];
}

export function duckTracks(
  scene: GardenScene,
  entries: readonly DuckEntry[],
): Map<string, { event: DuckEntry[]; sleep: DuckEntry[] }> {
  const tracks = new Map<string, { event: DuckEntry[]; sleep: DuckEntry[] }>();
  for (const entry of entries) {
    const track = tracks.get(entry.duck) ?? {
      event: Array(eventFrames(scene)),
      sleep: Array(scene.ducks.sleep_frames),
    };
    if (entry.clip === "sleep") track.sleep[entry.frame] = entry;
    else {
      const offset = entry.clip === "settle" ? scene.ducks.arrival_frames : 0;
      track.event[offset + entry.frame] = entry;
    }
    tracks.set(entry.duck, track);
  }
  return tracks;
}

export function duckImage(bitmap: ImageBitmap, entry: DuckEntry): DuckImage {
  const { box, line, height, contact, roll, bow } = entry;
  return { bitmap, box, line, height, contact, roll, bow };
}

export class Ducks {
  private readonly tracks: Track[] = [];

  constructor(
    private readonly scene: GardenScene,
    blob: Blob,
    entries: readonly DuckEntry[],
  ) {
    for (const { event, sleep } of duckTracks(scene, entries).values()) {
      const slices = (list: DuckEntry[], count: number) =>
        Array.from({ length: count }, (_, i) => list[i] ?? EMPTY);
      this.tracks.push({
        event: new FrameStream(blob, slices(event, event.length), {
          loop: false,
          ahead: EVENT_AHEAD,
          concurrency: 3,
          premultiply: true,
        }),
        sleep: new FrameStream(blob, slices(sleep, sleep.length), {
          loop: true,
          ahead: SLEEP_AHEAD,
          concurrency: 2,
          premultiply: true,
        }),
        eventEntries: event,
        sleepEntries: sleep,
      });
    }
  }

  get failed(): boolean {
    return this.tracks.some(track => track.event.failed || track.sleep.failed);
  }

  seek(duckFrame: number): void {
    const resting = duckFrame >= eventFrames(this.scene);
    for (const track of this.tracks) {
      track.event.seek(Math.max(0, Math.min(duckFrame, track.event.count - 1)));
      const sleep = resting ? (duckClip(this.scene, duckFrame)?.image ?? 0) : 0;
      track.sleep.seek(sleep);
    }
  }

  images(duckFrame: number): DuckImage[] | null {
    const at = duckClip(this.scene, duckFrame);
    if (!at) return [];
    const images: DuckImage[] = [];
    for (const track of this.tracks) {
      const sleeping = at.clip === "sleep";
      const index = sleeping ? at.image : duckFrame;
      const entry = (sleeping ? track.sleepEntries : track.eventEntries)[index];
      if (!entry) continue;
      const bitmap = (sleeping ? track.sleep : track.event).frame(index);
      if (!bitmap) return null;
      images.push(duckImage(bitmap, entry));
    }
    return images;
  }

  readyAhead(): number {
    return Math.min(...this.tracks.map(track => track.event.readyAhead()));
  }

  close(): void {
    for (const track of this.tracks) {
      track.event.close();
      track.sleep.close();
    }
  }
}
