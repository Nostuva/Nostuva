import { type as getOsType } from "@tauri-apps/plugin-os";
import { isPhonePlatform } from "$lib/utils/emptyState";
import { isShortViewport, nextCompact } from "$lib/utils/formFactor";

const phonePlatform = isPhonePlatform(getOsType());

let narrow = $state(
  typeof window !== "undefined" && nextCompact(false, window.innerWidth),
);

let short = $state(
  typeof window !== "undefined" && isShortViewport(window.innerHeight),
);

if (typeof window !== "undefined") {
  window.addEventListener("resize", () => {
    narrow = nextCompact(narrow, window.innerWidth);
    short = isShortViewport(window.innerHeight);
  });
}

export const formFactor = {
  get compact() {
    return phonePlatform || narrow;
  },
  get short() {
    return short;
  },
};
