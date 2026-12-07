import { createLinkMemory } from "$lib/commands/links";
import type { LinkMemory } from "$lib/types/links";
import { focusedTextEntry, isTextEntry } from "$lib/utils/focus";
import { layerStack } from "$lib/utils/layerStack";
import { savableUrl } from "$lib/links/savableUrl";

export interface LibraryLinkPasteOptions {
  spaceId?: () => string | undefined;
  onSaved: (link: LinkMemory) => void | Promise<void>;
  onError: (error: unknown, retry: () => Promise<void>) => void;
}

export function installLibraryLinkPaste(options: LibraryLinkPasteOptions) {
  function paste(event: ClipboardEvent) {
    if (
      event.defaultPrevented ||
      layerStack.size ||
      focusedTextEntry() ||
      event
        .composedPath()
        .some(node => node instanceof Element && isTextEntry(node)) ||
      event.clipboardData?.files.length
    )
      return;
    const url = savableUrl(event.clipboardData?.getData("text/plain") ?? "");
    if (!url) return;
    event.preventDefault();
    const input = {
      url,
      spaceId: options.spaceId?.(),
      requestId: crypto.randomUUID(),
    };
    async function save() {
      const link = await createLinkMemory(input);
      await options.onSaved(link);
    }
    void save().catch(error => options.onError(error, save));
  }

  document.addEventListener("paste", paste);
  return function stopLibraryLinkPaste() {
    document.removeEventListener("paste", paste);
  };
}
