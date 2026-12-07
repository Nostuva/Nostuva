import { readdirSync } from "node:fs";
import { join, resolve } from "node:path";

const MODULE_EXTENSION = /\.(?:svelte|[cm]?[jt]sx?)$/;
const SCRIPT_EXTENSION = /\.[cm]?[jt]sx?$/;

export function modulePathCollisions(paths: string[]): string[][] {
  const candidates = new Map<string, Set<string>>();
  for (const path of [...new Set(paths)].sort()) {
    if (!MODULE_EXTENSION.test(path)) continue;
    const keys = new Set([path.toLowerCase(), path.replace(SCRIPT_EXTENSION, "").toLowerCase()]);
    for (const key of keys) {
      const entries = candidates.get(key) ?? new Set<string>();
      entries.add(path);
      candidates.set(key, entries);
    }
  }
  const collisions = new Map<string, string[]>();
  for (const entries of candidates.values()) {
    if (entries.size < 2) continue;
    const paths = [...entries];
    collisions.set(JSON.stringify(paths), paths);
  }
  return [...collisions.values()];
}

export function sourceModulePaths(root: string, directory = "src"): string[] {
  return readdirSync(join(root, directory), { withFileTypes: true }).flatMap((entry) => {
    const path = `${directory}/${entry.name}`;
    if (entry.isDirectory()) return sourceModulePaths(root, path);
    return entry.isFile() && MODULE_EXTENSION.test(path) ? [path] : [];
  });
}

export function checkModulePaths(root: string): number {
  const paths = sourceModulePaths(root);
  const collisions = modulePathCollisions(paths);
  for (const entries of collisions)
    console.error(`Ambiguous case-insensitive module path: ${entries.join(" / ")}`);
  if (collisions.length > 0) return 1;
  console.log(`Module paths: ${paths.length} source modules, no case-insensitive resolution collisions`);
  return 0;
}

if (import.meta.main) process.exit(checkModulePaths(resolve(Bun.argv[2] ?? ".")));
