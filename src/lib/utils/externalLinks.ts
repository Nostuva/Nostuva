import { openUrl } from "@tauri-apps/plugin-opener";
import { error as logError } from "@tauri-apps/plugin-log";
import { notice } from "$runes";

const EXTERNAL_PROTOCOLS = new Set(["http:", "https:", "mailto:", "tel:"]);

export async function openExternalUrl(href: string): Promise<void> {
  let url: URL;
  try {
    url = new URL(href);
  } catch {
    notice.error("Can't open this kind of link");
    return;
  }
  if (!EXTERNAL_PROTOCOLS.has(url.protocol)) {
    notice.error("Can't open this kind of link");
    return;
  }
  try {
    await openUrl(url.href);
  } catch {
    void logError("Could not open an external link in its system application");
    notice.error("Could not open link");
  }
}

function handleLinkClick(event: MouseEvent) {
  if (
    event.defaultPrevented ||
    (event.button !== 0 && !(event.type === "auxclick" && event.button === 1))
  )
    return;
  const anchor = event
    .composedPath()
    .find(target => target instanceof HTMLAnchorElement) as
    HTMLAnchorElement | undefined;
  if (!anchor?.href || anchor.hasAttribute("download")) return;
  let url: URL;
  try {
    url = new URL(anchor.href);
  } catch {
    event.preventDefault();
    event.stopImmediatePropagation();
    notice.error("Can't open this kind of link");
    return;
  }
  const current = new URL(window.location.href);
  if (url.protocol === current.protocol && url.host === current.host) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  void openExternalUrl(url.href);
}

export function installExternalLinks(): () => void {
  window.addEventListener("click", handleLinkClick, true);
  window.addEventListener("auxclick", handleLinkClick, true);
  return () => {
    window.removeEventListener("click", handleLinkClick, true);
    window.removeEventListener("auxclick", handleLinkClick, true);
  };
}
