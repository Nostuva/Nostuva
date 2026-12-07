export const SPACE_BACKDROPS = [
  { id: "field", label: "Cards", still: null },
  { id: "coast", label: "Coast", still: "spaces/scenes/coast.jpg" },
  { id: "library", label: "Library", still: "spaces/scenes/library.jpg" },
  { id: "kelp", label: "Kelp forest", still: "spaces/scenes/kelp.jpg" },
  { id: "station", label: "Station", still: "spaces/scenes/station.jpg" },
  { id: "wagon", label: "Wagon", still: "spaces/scenes/wagon.jpg" },
] as const;

export type SpaceBackdrop = (typeof SPACE_BACKDROPS)[number]["id"];

export function spaceBackdrop(value: string | null | undefined): SpaceBackdrop {
  return SPACE_BACKDROPS.find(item => item.id === value)?.id ?? "field";
}
