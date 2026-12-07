import { redirect } from "@sveltejs/kit";
import { sessionUnlockedSpaces } from "$lib/commands";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ params }) => {
  const unlocked = await sessionUnlockedSpaces().catch(() => []);
  const space = unlocked.find(
    candidate => candidate.space_id === params.spaceId,
  );
  if (!space) redirect(302, "/");
  return { spaceId: space.space_id, epoch: space.epoch };
};
