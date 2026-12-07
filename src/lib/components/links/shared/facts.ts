import type { LinkView } from "./types";

const COMPACT = new Intl.NumberFormat("en", {
  notation: "compact",
  maximumFractionDigits: 1,
});
const FULL = new Intl.NumberFormat("en");

export function compactNumber(value: number): string {
  return COMPACT.format(value);
}

export function fullNumber(value: number): string {
  return FULL.format(value);
}

export function keyFact(link: LinkView): string | undefined {
  if (link.github?.stars !== undefined) return compactNumber(link.github.stars);
  if (link.steam?.reviewPercent !== undefined)
    return `${link.steam.reviewPercent}%`;
  return link.anime?.score;
}

export function hasTrouble(link: LinkView): boolean {
  return link.capture === "failed";
}

export function statusLine(link: LinkView): string | undefined {
  switch (link.capture) {
    case "pending":
      return "Reading the page…";
    case "failed":
      return "Couldn’t capture this page";
    case "off":
      return "Capture is off";
    case "unavailable":
      return "Kept without capture";
    case "manual":
      return "Not captured yet";
    case "replacing":
      return "Replacing capture…";
    default:
      return undefined;
  }
}

export interface FactRow {
  label: string;
  value: string;
}

export function factRows(link: LinkView): FactRow[] {
  const rows: FactRow[] = [];
  const add = (label: string, value: string | undefined) => {
    if (value) rows.push({ label, value });
  };
  const { github, steam, anime } = link;
  if (github) {
    add(
      "Stars",
      github.stars === undefined ? undefined : fullNumber(github.stars),
    );
  }
  if (steam) {
    const reviews = [
      steam.reviewSummary,
      steam.reviewPercent === undefined
        ? undefined
        : `${steam.reviewPercent}%${steam.reviewCount ? ` of ${fullNumber(steam.reviewCount)}` : ""}`,
    ]
      .filter(Boolean)
      .join(" · ");
    add("Reviews", reviews);
    add("Price", steam.price);
    add("Released", steam.releaseDate);
    add("Developer", steam.developer);
  }
  if (anime) {
    add("Score", anime.score);
    add(
      "Episodes",
      anime.episodes === undefined ? undefined : String(anime.episodes),
    );
    add("Studio", anime.studio);
    add("Format", anime.format);
    add("Status", anime.status);
    add("Aired", anime.aired);
  }
  return rows;
}

export function chipList(link: LinkView): string[] {
  return link.steam?.tags ?? link.anime?.genres ?? [];
}

export function domainHue(domain: string): number {
  let hash = 0;
  for (const char of domain) hash = (hash * 31 + char.charCodeAt(0)) % 360;
  return hash;
}

export function aspectOf(link: LinkView): number | undefined {
  return link.image ? link.image.width / link.image.height : undefined;
}

export function clampAspect(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export const CAPTURE_CAPTION = "As the page looked when it was saved";

const SITE_NAMES: Record<string, string> = {
  github: "GitHub",
  steam: "Steam",
  myanimelist: "MyAnimeList",
  wikipedia: "Wikipedia",
};

export function originName(link: LinkView): string {
  return SITE_NAMES[link.site] ?? link.domain;
}
