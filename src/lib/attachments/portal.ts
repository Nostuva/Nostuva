import type { Attachment } from "svelte/attachments";

export function portal(node: HTMLElement) {
  document.body.appendChild(node);
  return {
    destroy() {
      node.remove();
    },
  };
}

export function portalWhile(active: () => boolean): Attachment<HTMLElement> {
  return node => {
    const home = node.parentNode;
    if (!home || !active()) return;
    const seat = document.createComment("");
    home.insertBefore(seat, node);
    document.body.append(node);
    return () => {
      if (seat.isConnected) seat.replaceWith(node);
      else node.remove();
      seat.remove();
    };
  };
}

export function portalWithin(selector: string): Attachment<HTMLElement> {
  return node => {
    const home = node.parentNode;
    const host = node.closest(selector);
    if (!home || !host || host === home) return;
    const seat = document.createComment("");
    home.insertBefore(seat, node);
    host.append(node);
    return () => {
      if (seat.isConnected) seat.replaceWith(node);
      else node.remove();
      seat.remove();
    };
  };
}
