import { placeHref } from "../settings/places";

export function parentRoute(
  pathname: string,
  memoryParent: string | null = null,
): string | null {
  if (pathname === "/") return null;
  if (pathname === "/settings") return "/";
  if (pathname.startsWith("/settings/")) return "/settings";
  if (pathname.startsWith("/sync/")) return placeHref("devices");
  const vaultMemory = pathname.match(/^\/vault\/([^/]+)\/[^/]+$/);
  if (vaultMemory) return `/vault/${vaultMemory[1]}`;
  if (/^\/(spaces|vault|dev-[^/]+)\//.test(pathname)) return "/";
  if (/^\/[^/]+$/.test(pathname)) return memoryParent ?? "/";
  return "/";
}
