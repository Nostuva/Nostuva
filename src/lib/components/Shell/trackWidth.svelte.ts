import { widen } from "./motion";

export function trackWidth(
  root: () => HTMLElement | undefined,
  inner: () => HTMLElement | undefined,
  key: () => unknown,
  ms = 240,
) {
  let before: DOMRect | undefined;

  $effect.pre(() => {
    key();
    before = root()?.getBoundingClientRect();
  });

  $effect(() => {
    key();
    const box = root();
    const content = inner();
    if (box && content && before)
      widen(box, content, before, box.getBoundingClientRect(), ms);
    before = undefined;
  });
}
