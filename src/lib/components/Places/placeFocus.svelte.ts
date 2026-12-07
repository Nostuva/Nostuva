import type { PlaceId } from "$lib/settings/places";

export const HOVER_REST_MS = 120;
export const TOUCH_HOLD_MS = 200;

let hovered = $state<PlaceId | null>(null);
let pressed = $state(false);
let pending: ReturnType<typeof setTimeout> | undefined;

function cancelPending() {
  clearTimeout(pending);
  pending = undefined;
}

export const placeFocus = {
  get hovered() {
    return hovered;
  },

  set hovered(place: PlaceId | null) {
    cancelPending();
    hovered = place;
  },

  get pressed() {
    return pressed;
  },

  set pressed(down: boolean) {
    pressed = down;
  },

  rest(place: PlaceId) {
    cancelPending();
    if (hovered === place) return;
    pending = setTimeout(() => (hovered = place), HOVER_REST_MS);
  },

  press(place: PlaceId) {
    cancelPending();
    hovered = place;
    pressed = true;
  },

  hold(place: PlaceId) {
    cancelPending();
    pending = setTimeout(() => {
      hovered = place;
      pressed = true;
    }, TOUCH_HOLD_MS);
  },

  release() {
    cancelPending();
    pressed = false;
  },

  clear() {
    cancelPending();
    hovered = null;
    pressed = false;
  },
};
