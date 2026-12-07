import { invoke } from "@tauri-apps/api/core";
import type {
  CreateLinkInput,
  LinkMemory,
  UpdateLinkInput,
} from "$lib/types/links";

export function getLinkMemory(memoryId: string): Promise<LinkMemory> {
  return invoke("get_link_memory", { memoryId });
}

export async function updateLinkMemory(
  input: UpdateLinkInput,
): Promise<LinkMemory> {
  const result = await invoke<LinkMemory>("update_link_memory", { input });
  if (import.meta.env.DEV) {
    const probe = (
      globalThis as typeof globalThis & {
        __nostuvaLinkReplyProbe?: (memoryId: string) => Promise<void>;
      }
    ).__nostuvaLinkReplyProbe;
    if (probe) await probe(input.memoryId);
  }
  return result;
}

export async function requestLinkCapture(
  memoryId: string,
): Promise<LinkMemory> {
  const result = await invoke<LinkMemory>("request_link_capture", { memoryId });
  if (import.meta.env.DEV) {
    const probe = (
      globalThis as typeof globalThis & {
        __nostuvaLinkReplyProbe?: (memoryId: string) => Promise<void>;
      }
    ).__nostuvaLinkReplyProbe;
    if (probe) await probe(memoryId);
  }
  return result;
}

export function createLinkMemory(input: CreateLinkInput): Promise<LinkMemory> {
  return invoke("create_link_memory", { input });
}

export function getLinkFetchingEnabled(): Promise<boolean> {
  return invoke("get_link_fetching_enabled");
}

export function setLinkFetchingEnabled(enabled: boolean): Promise<void> {
  return invoke("set_link_fetching_enabled", { enabled });
}

export function setLinkCaptureContext(
  online: boolean,
  foreground: boolean,
): Promise<void> {
  return invoke("set_link_capture_context", { online, foreground });
}

export interface ProtectedLinkCapabilities {
  pageDetails: boolean;
  screenshots: boolean;
}

export interface ProtectedLinkCaptureResult {
  stored: boolean;
  projected: boolean;
  disabledReason: import("$lib/types/links").LinkDisabledReason | null;
}

export function protectedLinkCapabilities(): Promise<ProtectedLinkCapabilities> {
  return invoke("protected_link_capabilities");
}

export function captureProtectedLink(
  spaceId: string,
  memoryId: string,
  epoch: number,
): Promise<ProtectedLinkCaptureResult> {
  return invoke("capture_protected_link", { spaceId, memoryId, epoch });
}
