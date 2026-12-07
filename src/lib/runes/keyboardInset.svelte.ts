import { createWindowHold } from "$lib/utils/windowHold";

let height = $state(0);

export const keyboardInset = {
  get height() {
    return height;
  },
  set(next: number) {
    height = next;
  },
};

function keyboardPansWindow(pans: boolean) {
  const bridge = (
    window as unknown as {
      NostuvaInsets?: { keyboardPansWindow?: (pans: boolean) => void };
    }
  ).NostuvaInsets;
  bridge?.keyboardPansWindow?.(pans);
}

export const holdWindowStill = createWindowHold(keyboardPansWindow);
