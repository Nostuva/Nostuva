import type { MotionLevel } from "./types";

export type RoomSceneId = "room";

export const ROOM_SCENE: RoomSceneId = "room";

export function parseScene(_value: string | null | undefined): RoomSceneId {
  return ROOM_SCENE;
}

export const MOTION_LEVELS: readonly MotionLevel[] = ["full", "calm", "still"];

export interface SceneSettingsValues {
  enabled: boolean;
  motion: MotionLevel;
}

export const SCENE_SETTING_DEFAULTS: SceneSettingsValues = {
  enabled: true,
  motion: "full",
};

export function parseMotion(value: string | null): MotionLevel {
  return (
    MOTION_LEVELS.find(level => level === value) ??
    SCENE_SETTING_DEFAULTS.motion
  );
}
