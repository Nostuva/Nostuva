import * as tauri from "../../../node_modules/@tauri-apps/api/core.js";
import { refusedPlainWrite } from "$lib/memoryStore/plainWriteGuard";

export * from "../../../node_modules/@tauri-apps/api/core.js";

export function invoke<T>(
  command: string,
  args?: tauri.InvokeArgs,
  options?: tauri.InvokeOptions,
): Promise<T> {
  return (
    (refusedPlainWrite(command) as Promise<T> | null) ??
    tauri.invoke<T>(command, args, options)
  );
}
