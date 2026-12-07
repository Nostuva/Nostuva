export type PlaceId =
  | "writing"
  | "display"
  | "analysis"
  | "privacy"
  | "devices"
  | "backup"
  | "trash"
  | "about";

export interface Place {
  id: PlaceId;
  label: string;
  href: string;
  description: string;
}

export const SETTINGS_INDEX = "/settings";

export const PLACES: readonly Place[] = [
  {
    id: "writing",
    label: "Writing",
    href: "/settings/writing",
    description: "How your notes read. The page shows each change.",
  },
  {
    id: "display",
    label: "Display",
    href: "/settings/display",
    description:
      "The library grid, picture lights and the scenes behind notes and counters.",
  },
  {
    id: "analysis",
    label: "Analysis",
    href: "/settings/analysis",
    description: "On-device analysis, and Cloud AI if you turn it on.",
  },
  {
    id: "privacy",
    label: "Privacy",
    href: "/settings/privacy",
    description: "What your photos keep, and what leaves this device.",
  },
  {
    id: "devices",
    label: "Devices",
    href: "/settings/devices",
    description: "Sync between your own devices, end to end encrypted.",
  },
  {
    id: "backup",
    label: "Backup",
    href: "/settings/backup",
    description: "Your whole library in one file, and back again.",
  },
  {
    id: "trash",
    label: "Trash",
    href: "/settings/trash",
    description: "Deleted memories stay 30 days, then they're gone for good.",
  },
  {
    id: "about",
    label: "About",
    href: "/settings/about",
    description: "Version, updates and diagnostics.",
  },
];

export function placeById(id: PlaceId): Place {
  return PLACES.find(place => place.id === id)!;
}

export function placeHref(id: PlaceId, anchor?: string): string {
  const base = placeById(id).href;
  return anchor ? `${base}#${anchor}` : base;
}
