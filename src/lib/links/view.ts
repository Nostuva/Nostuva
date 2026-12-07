import type { Memory } from "$lib/types";
import type { LinkMemory } from "$lib/types/links";
import type { Language, LinkView } from "$lib/components/links/shared/types";
import { hostOf, linkSiteOf } from "$lib/components/MemoryCard/linkProps";
import { attachmentUrl } from "$lib/utils/attachmentUrl";
import { captureState } from "./captureState";

const SAVED_DATE = new Intl.DateTimeFormat(undefined, {
  day: "numeric",
  month: "short",
});

const LANGUAGE_COLORS: Record<string, string> = {
  Rust: "#dea584",
  TypeScript: "#3178c6",
  JavaScript: "#f1e05a",
  Python: "#3572a5",
  Go: "#00add8",
  C: "#555555",
  "C++": "#f34b7d",
  Swift: "#f05138",
  Kotlin: "#a97bff",
  Java: "#b07219",
  Shell: "#89e051",
  HTML: "#e34c26",
  CSS: "#563d7c",
  Svelte: "#ff3e00",
  Ruby: "#701516",
};

function record(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

function text(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
}

function count(value: unknown): number | undefined {
  const match = text(value)
    ?.replaceAll(",", "")
    .match(/^(\d+(?:\.\d+)?)\s*([km])?$/i);
  if (!match) return undefined;
  return (
    Number(match[1]) *
    ({ k: 1000, m: 1000000 }[match[2]?.toLowerCase() ?? ""] ?? 1)
  );
}

function list(value: unknown): string[] {
  return [
    ...new Set(
      text(value)
        ?.split(",")
        .map(part => part.trim())
        .filter(Boolean) ?? [],
    ),
  ];
}

function languages(value: unknown): Language[] {
  return list(value).map(item => {
    const match = item.match(/^(.*?)\s+(\d+(?:\.\d+)?)%$/);
    const name = match?.[1] ?? item;
    const share = match ? Number(match[2]) : undefined;
    return {
      name,
      share: share !== undefined && share <= 100 ? share : undefined,
      color: LANGUAGE_COLORS[name] ?? "#8d9caa",
    };
  });
}

export function storedLinkDetails(
  payload: string | undefined,
): Record<string, unknown> {
  try {
    return record(payload ? JSON.parse(payload) : null);
  } catch {
    return {};
  }
}

export function linkView(
  memory: Memory,
  link?: LinkMemory | null,
  tags: string[] = [],
  captureSupported = true,
): LinkView {
  const details = link?.details ?? storedLinkDetails(memory.payload_json);
  const url = link?.sourceUrl ?? memory.source_url ?? "";
  const site = record(details.site);
  const fields = record(site.fields);
  const kind = site.kind;
  const source = record(details.mainImage);
  const image = memory.attachments?.find(
    item => item.content_hash === source.contentHash,
  );
  const state = link ? captureState(link, captureSupported) : undefined;
  const captureKind = captureSupported
    ? state?.kind
    : Array.isArray(details.screenshots) && details.screenshots.length > 0
      ? "ready"
      : "disabled";
  const view: LinkView = {
    id: memory.id,
    label: "Link",
    url,
    domain: hostOf(url) ?? "link",
    site:
      kind === "github" ||
      kind === "steam" ||
      kind === "myanimelist" ||
      kind === "wikipedia"
        ? kind
        : linkSiteOf(url),
    title: (link ? link.title : memory.title) ?? text(details.title) ?? url,
    description:
      (link ? link.description : memory.description) ??
      text(details.description),
    tags,
    savedAt: SAVED_DATE.format(new Date(memory.created_at)),
    capture:
      captureKind === "disabled"
        ? captureSupported && link?.job?.disabledReason === "privacy"
          ? "off"
          : "unavailable"
        : (captureKind ?? "ready"),
    detailsPending:
      link?.job?.fetchState === "pending" && details.fetchedAt === null,
    inProtectedSpace: link?.mode === "manual",
    screenshots: {},
    image: image
      ? {
          src: attachmentUrl(image.id),
          width: image.width || 1,
          height: image.height || 1,
        }
      : undefined,
  };
  if (site.kind === "github")
    view.github = {
      repository: text(fields.repository) ?? view.title,
      stars: count(fields.stars),
      languages: languages(fields.languages),
    };
  if (site.kind === "steam")
    view.steam = {
      reviewSummary: text(fields.review),
      reviewPercent: count(fields.review_percent),
      reviewCount: count(fields.review_count),
      tags: list(fields.tags),
      price: text(fields.price),
      releaseDate: text(fields.release_date),
      developer: text(fields.developer),
    };
  if (site.kind === "myanimelist")
    view.anime = {
      score: text(fields.score),
      episodes: count(fields.episodes),
      studio: text(fields.studio),
      format: text(fields.type),
      status: text(fields.status),
      aired: text(fields.aired),
      genres: list(fields.genres),
    };
  if (site.kind === "wikipedia")
    view.wikipedia = {
      lead: text(fields.excerpt),
      sections: list(fields.sections),
    };
  return view;
}
