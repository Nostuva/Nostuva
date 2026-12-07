import { redirect } from "@sveltejs/kit";
import { sessionSpaceView } from "$lib/commands";
import { flushProtectedEdits } from "$lib/utils/protectedFlush";
import { sessionSpaces } from "$runes";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ params, depends }) => {
  depends("vault:space");
  const authorization = sessionSpaces.authorization(params.spaceId);
  if (!authorization) redirect(302, "/");
  await flushProtectedEdits([params.spaceId]);
  const space = await sessionSpaceView(params.spaceId).catch(() => null);
  if (!space) {
    sessionSpaces.dropIfUnchanged(params.spaceId, authorization);
    redirect(302, "/");
  }
  if (!sessionSpaces.stillAuthorized(params.spaceId, authorization))
    redirect(302, "/");
  return { space, authorization };
};
