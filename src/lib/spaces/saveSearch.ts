import { goto, invalidate } from "$app/navigation";
import {
  saveSearchAsSpace,
  type AutomaticSpaceQuery,
} from "$lib/commands/automaticSpaces";
import { blocksText } from "$lib/search/blocks";

export async function saveSearchAndLand(query: AutomaticSpaceQuery) {
  const space = await saveSearchAsSpace(query, blocksText(query.blocks).trim());
  await invalidate("spaces:list");
  await goto(`/spaces/${space.slug}?new=1`);
}
