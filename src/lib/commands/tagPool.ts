import { invoke } from "@tauri-apps/api/core";

export type TagPoolEntry = {
  name: string;
  key: string;
  added_by: "user" | "auto";
  count: number;
};

export async function listTagPool(
  prefix: string,
  limit: number,
): Promise<TagPoolEntry[]> {
  return invoke("list_tag_pool", { prefix, limit });
}
