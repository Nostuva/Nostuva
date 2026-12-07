import type { AutomaticSpaceQuery } from "../commands/automaticSpaces";
export type SpaceEditorDraft = {
  query: AutomaticSpaceQuery;
  text: string;
  restored: string[];
};
const drafts = new Map<string, SpaceEditorDraft>();
export function keepSpaceEditorDraft(id: string, draft: SpaceEditorDraft) {
  drafts.set(id, draft);
}
export function takeSpaceEditorDraft(id: string) {
  const draft = drafts.get(id);
  drafts.delete(id);
  return draft;
}
