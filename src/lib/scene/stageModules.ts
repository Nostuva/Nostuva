let room: Promise<
  typeof import("$lib/components/MemoryDetail/backgrounds/RoomStage.svelte")
> | null = null;
let garden: Promise<
  typeof import("$lib/components/MemoryDetail/backgrounds/GardenStage.svelte")
> | null = null;

export function loadRoomStage() {
  return (room ??=
    import("$lib/components/MemoryDetail/backgrounds/RoomStage.svelte"));
}

export function loadGardenStage() {
  return (garden ??=
    import("$lib/components/MemoryDetail/backgrounds/GardenStage.svelte"));
}

export function lazyModule<T>(load: () => Promise<T>) {
  let pending: Promise<T> | null = null;
  let loaded: T | null = null;
  return {
    load(): Promise<T> {
      return (pending ??= load().then(
        module => (loaded = module),
        error => {
          pending = null;
          throw error;
        },
      ));
    },
    loaded: () => loaded,
  };
}

const documentDetail = lazyModule(
  () => import("$lib/components/MemoryDetail/DocumentDetail.svelte"),
);

export const loadDocumentDetail = documentDetail.load;

export function loadedDocumentDetail() {
  return documentDetail.loaded()?.default ?? null;
}
