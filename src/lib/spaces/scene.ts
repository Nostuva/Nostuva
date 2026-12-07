export const SPACE_SCENE_PLACE = "nostuva.spaceScene";
export const SPACE_SCENE_GAIN = 2.2;
export const CARD_FIELD_REST_FPS = 15;

export type ScrollingMode = "full" | "calm" | "pause";

const SCROLLING_MODES: readonly ScrollingMode[] = ["full", "calm", "pause"];
const SCROLLING_MODE: ScrollingMode = "pause";
const SCROLLING_OVERRIDE = "nostuva.spaceScene.whileScrolling";

export function scrollingMode(): ScrollingMode {
  if (!import.meta.env.DEV) return SCROLLING_MODE;
  const override = localStorage.getItem(SCROLLING_OVERRIDE);
  return SCROLLING_MODES.includes(override as ScrollingMode)
    ? (override as ScrollingMode)
    : SCROLLING_MODE;
}
