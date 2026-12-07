import type { Attachment } from "svelte/attachments";
import { layerStack, type LayerKind } from "../utils/layerStack";
import { clickOutside, type ClickOutsideExclude } from "./clickOutside";
import { pressedPointerIds } from "./pressedPointers";

export type DismissReason = "outside" | "escape";

export type DismissableOptions = {
  onDismiss: (reason: DismissReason) => void;
  exclude?: ClickOutsideExclude;
  kind?: LayerKind;
};

export function dismissable(
  options: DismissableOptions,
): Attachment<HTMLElement> {
  return node => {
    const openedUnderPress = pressedPointerIds();
    const removeLayer = layerStack.push(options.kind ?? "menu", () =>
      options.onDismiss("escape"),
    );
    const removeOutside = clickOutside<PointerEvent>({
      event: "pointerup",
      onOutside: event => {
        if (!openedUnderPress.has(event.pointerId))
          options.onDismiss("outside");
      },
      exclude: options.exclude,
    })(node);
    const forgetPress = (event: Event) =>
      openedUnderPress.delete((event as PointerEvent).pointerId);
    document.addEventListener("pointerup", forgetPress, true);
    document.addEventListener("pointercancel", forgetPress, true);
    return () => {
      removeLayer();
      removeOutside?.();
      document.removeEventListener("pointerup", forgetPress, true);
      document.removeEventListener("pointercancel", forgetPress, true);
    };
  };
}
