import { getDb } from "$lib/db";
import {
  selectOpenPage,
  type OpenPageSelection,
  type SourceIdentity,
} from "./source";

export async function readOpenPage(
  previous: readonly SourceIdentity[] = [],
): Promise<OpenPageSelection> {
  return selectOpenPage(await getDb(), previous);
}
