import type { JSONContent } from "@tiptap/core";
import { uniqueTagsByKey } from "../../../utils/tagName";
import { TAG_CHIP_NAME } from "./chipNames";

export function collectTagNamesFromJson(content: JSONContent): string[] {
  const names: string[] = [];
  const visit = (node: JSONContent) => {
    if (node.type === TAG_CHIP_NAME && node.attrs?.name) {
      names.push(node.attrs.name as string);
    }
    node.content?.forEach(visit);
  };
  visit(content);
  return uniqueTagsByKey(names);
}
