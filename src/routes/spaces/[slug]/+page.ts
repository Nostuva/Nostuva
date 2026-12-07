import { redirect } from "@sveltejs/kit";
import { getSpace, listSpaces, listTagsByPrefix } from "$lib/db";
import { settleMemoryWrites } from "$lib/utils/memoryWrites";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ params, depends }) => {
  depends("space:detail");
  depends("spaces:list");
  const slug = params.slug;

  try {
    await settleMemoryWrites();
    const loadedAt = Date.now();
    const [space, allTags, spaces] = await Promise.all([
      getSpace(slug),
      listTagsByPrefix("", 200),
      listSpaces(),
    ]);
    return { space, allTags, spaces, loadedAt };
  } catch {
    redirect(302, "/");
  }
};
