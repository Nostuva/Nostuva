import { mount, unmount } from "svelte";
import { goto } from "$app/navigation";
import { emit } from "@tauri-apps/api/event";
import LinkDesignProbe from "./LinkDesignProbe.svelte";
import type { Memory } from "$lib/types";
import LinkCapture from "$lib/components/MemoryDetail/LinkCapture.svelte";
import type { LinkMemory } from "$lib/types/links";
import { attachmentUrl } from "$lib/utils/attachmentUrl";

let current: {
  target: HTMLElement;
  component: ReturnType<typeof mount>;
  clicks: number;
} | null = null;

export async function navigate(path: string) {
  await close();
  await goto(path);
}

export function notify(memoryId: string) {
  return emit("links:changed", { memoryId });
}

export async function close() {
  if (!current) return;
  const previous = current;
  current = null;
  await unmount(previous.component);
  previous.target.remove();
}

export async function show(
  link: LinkMemory,
  attachmentIds: Record<string, string> = {},
  memory?: Memory,
) {
  await close();
  const target = document.createElement("div");
  target.id = "link-capture-proof";
  target.className =
    "fixed inset-0 z-[1000] overflow-auto bg-(--nk-base) p-6 text-white";
  document.body.append(target);
  const entry = {
    target,
    component: {} as ReturnType<typeof mount>,
    clicks: 0,
  };
  const props = {
    link,
    onCapture: () => {
      entry.clicks += 1;
    },
    sourceFor: (hash: string) =>
      attachmentIds[hash] ? attachmentUrl(attachmentIds[hash]) : undefined,
  };
  entry.component = memory
    ? mount(LinkDesignProbe, { target, props: { ...props, memory } })
    : mount(LinkCapture, { target, props });
  current = entry;
  await new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(resolve)),
  );
  return inspect();
}

export function inspect() {
  if (!current) throw new Error("Capture proof is not mounted");
  const target = current.target;
  return {
    width: document.documentElement.clientWidth,
    innerWidth: window.innerWidth,
    height: window.innerHeight,
    kind: target
      .querySelector("[data-link-capture]")
      ?.getAttribute("data-link-capture"),
    text: target.innerText,
    actions: [...target.querySelectorAll("button")]
      .filter(
        button =>
          !button.closest("dialog") && !button.hasAttribute("aria-label"),
      )
      .map(button => ({
        text: button.textContent?.trim(),
        disabled: button.disabled,
      })),
    images: [...target.querySelectorAll("img")]
      .filter(image => image.getClientRects().length > 0)
      .map(image => ({
        width: image.naturalWidth,
        height: image.naturalHeight,
        complete: image.complete,
      })),
    clicks: current.clicks,
    overflow: target.scrollWidth > target.clientWidth,
  };
}
