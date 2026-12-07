import { asset } from "$app/paths";
import { warn } from "@tauri-apps/plugin-log";
import type { NoteScenePace } from "$lib/runes/noteScenePrefs.svelte";

export const NOTE_SCENE_PLACE = "nostuva.noteScene";

export interface SceneSnapshot {
  seed: number;
  scene: string;
  variant?: string;
  stage?: string;
  remaining: number | null;
}

export interface SceneStats {
  scene: string;
  changing: string | null;
  nextIn: number;
  drawMedian: number;
  drawP95: number;
  fps: number;
}

export interface SceneView {
  width: number;
  height: number;
  ratio: number;
  reducedMotion: boolean;
  active: boolean;
  pace: NoteScenePace;
  unaccelerated: boolean;
}

export interface ScenePlace {
  key?: string;
  pinned?: string;
}

export interface SceneListener {
  attached?(resumed: boolean): void;
  stats?(stats: SceneStats): void;
  failed?(message: string): void;
  rehearsed?(status: unknown): void;
  watched?(status: SceneWatch, catalog?: SceneCatalogEntry[]): void;
}

export interface SceneCatalogEntry {
  id: string;
  variants: string[];
  stages: string[];
}

export interface SceneWatch {
  scene: string;
  variant: string;
  stage: string;
  next: { transition: string; scene: string };
  nextIn: number;
  waiting: string;
  changing: { transition: string; target: string; progress: number } | null;
  speed: number;
  paused: boolean;
  fps: number;
  busyFps: number;
  ratio: number;
  busy: boolean;
}

export interface SceneSteer {
  speed?: number;
  paused?: boolean;
  watching?: boolean;
  fps?: number;
  busyFps?: number;
  ratio?: number;
  jump?: { scene: string; variant?: string; stage?: string; opening?: boolean };
  next?: boolean;
}

export interface Rehearsal {
  jump?: { scene: string; variant?: string; stage?: string; opening?: boolean };
  next?: boolean;
  advance?: number;
}

export interface SceneHandle {
  resize(view: Pick<SceneView, "width" | "height" | "ratio">): void;
  text(message: {
    rects?: Float32Array;
    chrome?: Float32Array;
    scroll: number;
  }): void;
  active(on: boolean): void;
  calm(on: boolean): void;
  pace(pace: NoteScenePace): void;
  rehearse(rehearsal: Rehearsal): void;
  steer(steer: SceneSteer): void;
  detach(): void;
}

let worker: Worker | null = null;
let broken: string | null = null;
let nextToken = 0;
const listeners = new Map<number, SceneListener>();
const places = new Map<number, string>();

export function sceneSupported(): boolean {
  return (
    broken === null &&
    typeof Worker !== "undefined" &&
    typeof OffscreenCanvas !== "undefined" &&
    "transferControlToOffscreen" in HTMLCanvasElement.prototype
  );
}

function log(message: string) {
  void warn(message).catch(() => console.warn(message));
}

function savedSnapshot(place: ScenePlace & { key: string }): SceneSnapshot {
  try {
    const raw = localStorage.getItem(place.key);
    if (raw) return JSON.parse(raw) as SceneSnapshot;
  } catch (error) {
    log(`Note scene: could not read the saved place: ${String(error)}`);
  }
  const fresh = {
    seed: 1 + Math.floor(Math.random() * 2 ** 30),
    scene: place.pinned ?? "coast",
    remaining: null,
  };
  save(place.key, fresh);
  return fresh;
}

function save(key: string | undefined, snapshot: SceneSnapshot | null) {
  if (!key || !snapshot) return;
  try {
    localStorage.setItem(key, JSON.stringify(snapshot));
  } catch (error) {
    log(`Note scene: could not save its place: ${String(error)}`);
  }
}

function breakAll(message: string) {
  broken = message;
  log(`Note scene stopped: ${message}`);
  for (const listener of listeners.values()) listener.failed?.(message);
  worker?.terminate();
  worker = null;
}

function route(event: MessageEvent) {
  const data = event.data;
  if (data.type === "report") save(places.get(data.token), data.state);
  if (data.type === "report" && data.stats === null) places.delete(data.token);
  const listener = listeners.get(data.token);
  if (!listener) return;
  if (data.type === "attached") listener.attached?.(data.resumed);
  else if (data.type === "report" && data.stats) listener.stats?.(data.stats);
  else if (data.type === "rehearsed") listener.rehearsed?.(data.status);
  else if (data.type === "watch") listener.watched?.(data.status, data.catalog);
  else if (data.type === "error") breakAll(data.message);
}

function ensureWorker(): Worker {
  if (worker) return worker;
  worker = new Worker(asset("note-scene/worker.js"), { name: "note-scene" });
  worker.onmessage = route;
  worker.onerror = event => {
    event.preventDefault();
    breakAll(event.message || "the scene worker failed to load");
  };
  return worker;
}

function handleFor(
  post: (message: Record<string, unknown>, transfer?: Transferable[]) => void,
  detach: () => void,
): SceneHandle {
  return {
    resize: next => post({ type: "resize", ...next }),
    text: message =>
      post(
        { type: "text", ...message },
        [message.rects?.buffer, message.chrome?.buffer].filter(
          (buffer): buffer is ArrayBuffer => buffer instanceof ArrayBuffer,
        ),
      ),
    active: on => post({ type: "active", active: on }),
    calm: on => post({ type: "calm", calm: on }),
    pace: pace => post({ type: "pace", pace }),
    rehearse: rehearsal => post({ type: "rehearse", ...rehearsal }),
    steer: steer => post({ type: "steer", ...steer }),
    detach,
  };
}

function attachPrivate(
  canvas: HTMLCanvasElement,
  view: SceneView,
  listener: SceneListener,
  pinned: string | undefined,
): SceneHandle {
  const token = 1;
  let own: Worker | null = new Worker(asset("note-scene/worker.js"), {
    name: "protected-scene",
  });
  function stop() {
    own?.terminate();
    own = null;
  }
  function fail() {
    if (!own) return;
    stop();
    log("Protected scene stopped");
    listener.failed?.("");
  }
  own.onmessage = event => {
    if (!own) return;
    const data = event.data;
    if (data.type === "attached") listener.attached?.(data.resumed);
    else if (data.type === "report" && data.stats) listener.stats?.(data.stats);
    else if (data.type === "error") fail();
  };
  own.onerror = event => {
    event.preventDefault();
    fail();
  };
  const offscreen = canvas.transferControlToOffscreen();
  own.postMessage(
    {
      type: "attach",
      token,
      canvas: offscreen,
      saved: {
        seed: 1 + Math.floor(Math.random() * 2 ** 30),
        scene: pinned ?? "coast",
        remaining: null,
      },
      pinned: pinned ?? null,
      private: true,
      ...view,
    },
    [offscreen],
  );
  return handleFor(
    (message, transfer = []) =>
      own?.postMessage({ ...message, token }, transfer),
    stop,
  );
}

export function attachScene(
  canvas: HTMLCanvasElement,
  view: SceneView,
  listener: SceneListener,
  place: ScenePlace = { key: NOTE_SCENE_PLACE },
): SceneHandle {
  // A place without a key is a protected Space: its scene id is sealed, so it never shares the worker, a saved place or the log.
  const key = place.key;
  if (!key) return attachPrivate(canvas, view, listener, place.pinned);
  const token = ++nextToken;
  const target = ensureWorker();
  const offscreen = canvas.transferControlToOffscreen();
  listeners.set(token, listener);
  places.set(token, key);
  target.postMessage(
    {
      type: "attach",
      token,
      canvas: offscreen,
      saved: savedSnapshot({ ...place, key }),
      pinned: place.pinned ?? null,
      ...view,
    },
    [offscreen],
  );
  return handleFor(
    (message, transfer = []) =>
      worker?.postMessage({ ...message, token }, transfer),
    () => {
      worker?.postMessage({ type: "detach", token });
      listeners.delete(token);
    },
  );
}
