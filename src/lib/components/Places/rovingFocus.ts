import type { Attachment } from "svelte/attachments";
import { on } from "svelte/events";

const STEPS: Record<string, number> = { ArrowDown: 1, ArrowUp: -1 };

export const rovingFocus: Attachment<HTMLElement> = container =>
  on(container, "keydown", event => {
    const step = STEPS[event.key];
    if (!step) return;
    const items = [...container.querySelectorAll<HTMLElement>("a, button")];
    const next =
      items[items.indexOf(document.activeElement as HTMLElement) + step];
    if (!next) return;
    event.preventDefault();
    next.focus();
  });
