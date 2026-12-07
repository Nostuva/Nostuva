// Shipped migrations are frozen: every file under src-tauri/migrations/ in any release tag
// (vX.Y.Z, reachable from HEAD or not) must be byte-identical in the working tree. Existing
// libraries record each applied migration's checksum and refuse to open when it changes. A
// migration no release has shipped is free to change. Runs in `bun run lint`.
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";

export const MIGRATIONS = "src-tauri/migrations";
export const RELEASE_TAG = /^v\d+\.\d+\.\d+$/;
const FROZEN = "shipped migrations are frozen; add a new numbered migration instead";

export type Outcome = { ok: boolean; lines: string[] };

type Shipped = { blob: string; tags: string[] };

function git(root: string, args: string[]) {
  return spawnSync("git", args, { cwd: root, maxBuffer: 64 * 1024 * 1024 });
}

function gitOutput(root: string, args: string[]): Buffer {
  const result = git(root, args);
  if (result.status !== 0) throw new Error(`git ${args.join(" ")}: ${result.stderr.toString("utf8")}`);
  return result.stdout;
}

function versionParts(tag: string): number[] {
  return tag.slice(1).split(".").map(Number);
}

function compareVersions(left: string, right: string): number {
  const [a, b] = [versionParts(left), versionParts(right)];
  return a[0] - b[0] || a[1] - b[1] || a[2] - b[2];
}

export function releaseTags(root: string): string[] {
  const refs = gitOutput(root, ["for-each-ref", "--format=%(refname:strip=2)", "refs/tags"]).toString("utf8");
  return refs
    .split("\n")
    .filter((tag) => RELEASE_TAG.test(tag))
    .sort(compareVersions);
}

function isShallow(root: string): boolean {
  return gitOutput(root, ["rev-parse", "--is-shallow-repository"]).toString("utf8").trim() === "true";
}

// `ls-tree -z` entries are "<mode> <type> <blob>\t<path>".
function shippedBlobs(root: string, tag: string): Map<string, string> {
  const listing = gitOutput(root, ["ls-tree", "-r", "-z", `${tag}^{tree}`, "--", `${MIGRATIONS}/`]).toString("utf8");
  const blobs = new Map<string, string>();
  for (const entry of listing.split("\0").filter(Boolean)) {
    const [meta, path] = entry.split("\t");
    blobs.set(path, meta.split(" ")[2]);
  }
  return blobs;
}

function shippedByPath(root: string, tags: string[]): Map<string, Shipped[]> {
  const byPath = new Map<string, Shipped[]>();
  for (const tag of tags) {
    for (const [path, blob] of shippedBlobs(root, tag)) {
      const versions = byPath.get(path) ?? [];
      const same = versions.find((version) => version.blob === blob);
      if (same) same.tags.push(tag);
      else versions.push({ blob, tags: [tag] });
      byPath.set(path, versions);
    }
  }
  return byPath;
}

function tagList(tags: string[]): string {
  return tags.length === 1 ? tags[0] : `${tags[0]} (and ${tags.length - 1} later release(s))`;
}

function problemFor(root: string, path: string, versions: Shipped[]): string | undefined {
  if (versions.length > 1) {
    const shipped = versions.map((version) => tagList(version.tags)).join(" vs ");
    return `${path} shipped with different content in ${shipped}; resolve by hand which one libraries recorded.`;
  }
  const [{ blob, tags }] = versions;
  const local = join(root, path);
  if (!existsSync(local)) return `${path} shipped in ${tagList(tags)} but is renamed or deleted: ${FROZEN}.`;
  if (!readFileSync(local).equals(gitOutput(root, ["cat-file", "blob", blob]))) {
    return `${path} differs from ${tagList(tags)}: ${FROZEN}.`;
  }
  return undefined;
}

export function checkShippedMigrations(root: string): Outcome {
  const tags = releaseTags(root);
  if (tags.length === 0) {
    if (isShallow(root)) {
      return { ok: true, lines: ["Shipped migrations: skipped in a shallow clone without release tags"] };
    }
    return {
      ok: false,
      lines: ["Shipped migrations: no release tag (vX.Y.Z) in this clone. Run `git fetch --tags` and retry."],
    };
  }
  const byPath = shippedByPath(root, tags);
  const problems = [...byPath].map(([path, versions]) => problemFor(root, path, versions)).filter(Boolean);
  if (problems.length > 0) return { ok: false, lines: problems as string[] };
  return {
    ok: true,
    lines: [`Shipped migrations: ${byPath.size} file(s) unchanged across ${tags.length} release tag(s), newest ${tags.at(-1)}`],
  };
}

if (import.meta.main) {
  const { ok, lines } = checkShippedMigrations(resolve(Bun.argv[2] ?? "."));
  for (const line of lines) (ok ? console.log : console.error)(line);
  process.exit(ok ? 0 : 1);
}
