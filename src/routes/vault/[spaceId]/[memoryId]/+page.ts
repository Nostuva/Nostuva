import { redirect } from "@sveltejs/kit";
import { sessionMemoryDetail, sessionSpaceView } from "$lib/commands";
import { recallMemoryList } from "$lib/utils/memoryListContext";
import { sessionSpaces } from "$runes";
import { neighboursIn, resolveMemoryList } from "$lib/utils/memoryNeighbours";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ params, depends }) => {
  depends(`vault:memory:${params.memoryId}`);
  const authorization = sessionSpaces.authorization(params.spaceId);
  if (!authorization) redirect(302, "/");
  try {
    const [detail, space] = await Promise.all([
      sessionMemoryDetail(params.spaceId, params.memoryId),
      sessionSpaceView(params.spaceId).catch(() => null),
    ]);
    if (!sessionSpaces.stillAuthorized(params.spaceId, authorization))
      throw new Error("relocked while loading");
    const url = `/vault/${params.spaceId}`;
    const recalled = recallMemoryList();
    const known = recalled?.url === url ? recalled : null;
    const list = resolveMemoryList(
      known,
      params.memoryId,
      space && {
        source: "vault",
        url,
        ids: space.memories.map(card => card.id),
      },
      ["vault"],
    );
    const { previous, next } = neighboursIn(list, params.memoryId);
    const neighbourCards = (space?.memories ?? []).filter(
      card => card.id === previous || card.id === next,
    );
    return {
      detail,
      spaceId: params.spaceId,
      list,
      epoch: space?.epoch ?? null,
      neighbourCards,
    };
  } catch {
    redirect(302, `/vault/${params.spaceId}`);
  }
};
