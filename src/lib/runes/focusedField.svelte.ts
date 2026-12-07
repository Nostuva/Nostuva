import { focusedTextEntry } from "$lib/utils/focus";

let active = $state(false);

function sync() {
  active = focusedTextEntry() !== null;
}

export const focusedField = {
  get active() {
    return active;
  },
  track() {
    sync();
    const settle = () => setTimeout(sync);
    document.addEventListener("focusin", sync);
    document.addEventListener("focusout", settle);
    return () => {
      document.removeEventListener("focusin", sync);
      document.removeEventListener("focusout", settle);
    };
  },
};
