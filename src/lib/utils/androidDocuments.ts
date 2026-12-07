import { warn } from "@tauri-apps/plugin-log";

export interface PickedDocument {
  uri: string;
  isDocument?: boolean;
  name?: string;
  size?: number | null;
  mimeType?: string;
}

interface DocumentsBridge {
  beginPick(): void;
  consumePick(): string;
  pickerActive?(): boolean;
}

export function androidPickerActive(): boolean {
  return (
    (
      window as Window & { NostuvaDocuments?: DocumentsBridge }
    ).NostuvaDocuments?.pickerActive?.() ?? false
  );
}

const picked = new WeakMap<Blob, PickedDocument>();
const handledProtectedFiles = new WeakSet<Blob>();

export function handledProtectedFilePick(file: Blob): boolean {
  return handledProtectedFiles.has(file);
}

export function pickedDocument(file: Blob): PickedDocument | undefined {
  return picked.get(file);
}

export function importFileSize(file: File): number {
  const document = picked.get(file);
  if (!document) return file.size;
  const size = document.size;
  return typeof size === "number" && size > 0 ? size : Number.POSITIVE_INFINITY;
}

export interface ProtectedDocumentPick {
  spaceId: string;
  memoryId?: string;
  heads?: string;
  purpose?: "cover";
  files: File[];
}

export function installDocumentPicker(
  onProtectedPick?: (pick: ProtectedDocumentPick) => void,
  onProtectedFailure?: () => void,
  authorizationOf?: (spaceId: string) => string | null,
  trackLocalFiles = false,
): () => void {
  const bridge = (window as Window & { NostuvaDocuments?: DocumentsBridge })
    .NostuvaDocuments;
  if (!bridge && !trackLocalFiles) return () => {};
  let pending: HTMLInputElement | null = null;
  let authorization: string | null = null;
  let protectedSpace: string | undefined;
  function clearPending() {
    pending?.removeEventListener("change", bind);
    pending?.removeEventListener("cancel", clearPending);
    pending = null;
    authorization = null;
    protectedSpace = undefined;
  }
  function begin(event: Event) {
    const target = event.target;
    if (!(target instanceof Element)) return;
    const input =
      target instanceof HTMLInputElement
        ? target
        : target.closest("label")?.control;
    if (!(input instanceof HTMLInputElement) || input.type !== "file") return;
    clearPending();
    protectedSpace = input.dataset.protectedSpaceId;
    if (!bridge && !protectedSpace) return;
    pending = input;
    authorization = protectedSpace
      ? (authorizationOf?.(protectedSpace) ?? null)
      : null;
    input.addEventListener("change", bind);
    input.addEventListener("cancel", clearPending, { once: true });
    bridge?.beginPick();
  }
  function bind(event: Event) {
    if (event.target !== pending || !pending) return;
    const input = pending;
    const spaceId = protectedSpace;
    const authorized =
      !!spaceId &&
      !!authorization &&
      authorizationOf?.(spaceId) === authorization;
    const files = Array.from(input.files ?? []);
    function holdFiles() {
      for (const file of files) handledProtectedFiles.add(file);
    }
    if (spaceId && !authorized) holdFiles();
    clearPending();
    if (!bridge) return;
    try {
      const documents = JSON.parse(bridge.consumePick()) as PickedDocument[];
      if (files.length !== documents.length) {
        if (spaceId) {
          holdFiles();
          if (files.length) onProtectedFailure?.();
        } else
          void warn(
            `Document selection mismatch: ${documents.map(d => d.uri).join(", ")}`,
          );
        return;
      }
      for (const [index, file] of files.entries()) {
        const document = documents[index];
        if (document.uri.startsWith("content://")) picked.set(file, document);
      }
      if (spaceId && !authorized && files.length) {
        onProtectedPick?.({
          spaceId,
          memoryId: input.dataset.protectedMemoryId,
          heads: input.dataset.protectedHeads,
          ...(input.dataset.protectedPurpose === "cover"
            ? { purpose: "cover" }
            : {}),
          files,
        });
      }
    } catch (error) {
      if (spaceId) {
        holdFiles();
        if (files.length) onProtectedFailure?.();
      } else
        void warn(
          `Couldn't read the native document selection: ${String(error)}`,
        );
    }
  }
  document.addEventListener("click", begin, true);
  document.addEventListener("change", bind, true);
  return () => {
    clearPending();
    document.removeEventListener("click", begin, true);
    document.removeEventListener("change", bind, true);
  };
}
