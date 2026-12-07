import type { Memory } from "$types";

export type LinkSite =
  "generic" | "github" | "myanimelist" | "steam" | "wikipedia";

const SITE_HOSTS: [LinkSite, (host: string) => boolean][] = [
  ["github", host => host === "github.com"],
  ["steam", host => host === "store.steampowered.com"],
  ["myanimelist", host => host === "myanimelist.net"],
  ["wikipedia", host => host.endsWith(".wikipedia.org")],
];

export function hostOf(url: string | undefined): string | undefined {
  if (!url) return undefined;
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return undefined;
  }
}

export function linkSiteOf(url: string | undefined): LinkSite {
  const host = hostOf(url);
  if (!host) return "generic";
  return SITE_HOSTS.find(([, matches]) => matches(host))?.[0] ?? "generic";
}

export function linkProps(
  memory: Pick<Memory, "title" | "description" | "source_url">,
) {
  const site = linkSiteOf(memory.source_url);
  const description = memory.description || undefined;
  const common = {
    site,
    title: memory.title || memory.source_url || "Link",
    domain: hostOf(memory.source_url) ?? "link",
  };
  if (site === "myanimelist") {
    return { ...common, meta: description ? [description] : [] };
  }
  if (site === "steam") return { ...common, story: description };
  return { ...common, description };
}
