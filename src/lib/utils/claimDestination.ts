export async function claimDestination<Page>(
  id: string,
  preloaded: Map<string, Page>,
  preloading: Map<string, Promise<Page | null>>,
  claim: ((page: Page) => Promise<unknown>) | undefined,
  stillCurrent: () => boolean,
): Promise<boolean> {
  const page = preloaded.get(id) ?? (await preloading.get(id)) ?? null;
  if (page && claim) await claim(page);
  return stillCurrent();
}
