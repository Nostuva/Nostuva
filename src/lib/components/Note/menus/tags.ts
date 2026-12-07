import {
  normalizeTagName,
  tagKey,
  uniqueTagsByKey,
} from "../../../utils/tagName";
import { editorMenuCopy } from "./copy";
import type { MenuEntry } from "./types";

export type TagRow =
  { kind: "existing"; name: string } | { kind: "create"; name: string };

export function buildTagRows(
  rawQuery: string,
  existingNames: readonly string[],
): TagRow[] {
  const rows: TagRow[] = uniqueTagsByKey(existingNames).map(name => ({
    kind: "existing",
    name,
  }));

  const query = normalizeTagName(rawQuery);
  if (!query) return rows;

  const queryKey = tagKey(query);
  const alreadyExists = rows.some(row => tagKey(row.name) === queryKey);
  if (!alreadyExists) rows.push({ kind: "create", name: query });

  return rows;
}

export function tagsMatchingPrefix(
  names: Iterable<string>,
  rawQuery: string,
): string[] {
  const prefixKey = tagKey(normalizeTagName(rawQuery));
  return [...names].filter(name => tagKey(name).startsWith(prefixKey));
}

export function tagRowEntry(row: TagRow): MenuEntry {
  return row.kind === "create"
    ? {
        id: `create:${row.name}`,
        title: editorMenuCopy.tag.create(row.name),
        icon: "+",
      }
    : { id: `tag:${row.name}`, title: `#${row.name}`, icon: "#" };
}

export function tagMenuHint(
  rows: readonly TagRow[],
  rawQuery: string,
): string | null {
  const hasExisting = rows.some(row => row.kind === "existing");
  if (normalizeTagName(rawQuery)) {
    return hasExisting ? null : editorMenuCopy.tag.noMatches;
  }
  return hasExisting
    ? editorMenuCopy.tag.typeToFind
    : editorMenuCopy.tag.noTagsYet;
}
