import { redirect } from "@sveltejs/kit";
import { sessionSpaceView, sessionTrashList } from "$lib/commands";
import { sessionSpaces } from "$runes";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ params, depends }) => {
  depends("vault:space");
  depends("vault:trash");
  const authorization = sessionSpaces.authorization(params.spaceId);
  if (!authorization) redirect(302, "/");
  const loaded = await Promise.all([
    sessionSpaceView(params.spaceId),
    sessionTrashList(params.spaceId),
  ]).catch(() => null);
  if (!loaded) {
    sessionSpaces.dropIfUnchanged(params.spaceId, authorization);
    redirect(302, "/");
  }
  if (!sessionSpaces.stillAuthorized(params.spaceId, authorization))
    redirect(302, "/");
  const [space, trashed] = loaded;
  return { space, trashed };
};
