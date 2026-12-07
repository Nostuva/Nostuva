import type { SurgeKind } from "./surge.svelte";

export type AboutMark = "checking" | "available" | "installing" | "current";

export interface Reading {
  place: string;
  hover: string;
  producers: Record<string, boolean>;
  models: number;
  syncAt: number;
  wifi: { network: string; only: boolean } | null;
  lifted: string[];
  gone: string[];
  confirm: string | null;
  exporting: boolean;
  verifying: boolean;
  unfolding: boolean;
  about: AboutMark;
}

export interface Trigger {
  kind: SurgeKind;
  place: string;
  id: string;
  on: boolean;
}

const fresh = (now: string[], before: string[]) =>
  now.find(id => !before.includes(id));

export function detectSurge(before: Reading, now: Reading): Trigger | null {
  const at = now.place;
  const make = (kind: SurgeKind, id = "", on = true, place = at): Trigger => ({
    kind,
    place,
    id,
    on,
  });

  if (now.place !== before.place) return null;
  if (now.hover && now.hover !== before.hover) {
    return make("place", now.hover, true, now.hover);
  }
  const toggled = Object.keys(now.producers).find(
    id => id in before.producers && now.producers[id] !== before.producers[id],
  );
  if (toggled) return make("analysis", toggled, now.producers[toggled]);
  if (before.models >= 0 && now.models > before.models) return make("models");
  if (now.syncAt !== before.syncAt) return make("sync");
  if (
    before.wifi &&
    now.wifi &&
    (now.wifi.network !== before.wifi.network ||
      now.wifi.only !== before.wifi.only)
  ) {
    return make("net", "", now.wifi.only);
  }
  const lifted = fresh(now.lifted, before.lifted);
  if (lifted) return make("restore", lifted);
  if (now.confirm && now.confirm !== before.confirm) {
    return make("ask", now.confirm);
  }
  const gone = fresh(now.gone, before.gone);
  if (gone) return make("gone", gone);
  if (
    (now.exporting && !before.exporting) ||
    (now.verifying && !before.verifying)
  ) {
    return make("export");
  }
  if (now.unfolding && !before.unfolding) return make("unfold");
  if (now.about !== before.about) return make("check", now.about);
  return null;
}
