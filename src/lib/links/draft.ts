import type { LinkMemory } from "$lib/types/links";

export interface LinkDraft {
  url: string;
  title: string;
  description: string;
}

export function linkDraft(link: LinkMemory): LinkDraft {
  return {
    url: link.sourceUrl,
    title: link.title ?? "",
    description: link.description ?? "",
  };
}

export function rebaseLinkDraft(
  baseline: LinkMemory,
  draft: LinkDraft,
  current: LinkMemory,
): LinkDraft {
  const before = linkDraft(baseline);
  const after = linkDraft(current);
  return {
    url: draft.url === before.url ? after.url : draft.url,
    title: draft.title === before.title ? after.title : draft.title,
    description:
      draft.description === before.description
        ? after.description
        : draft.description,
  };
}
