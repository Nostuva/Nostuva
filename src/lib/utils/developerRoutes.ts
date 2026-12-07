import { error } from "@sveltejs/kit";

const DEVELOPER_ROUTE = /^\/dev-[^/]+(?:\/|$)/;

export function isDeveloperRoute(pathname: string): boolean {
  return DEVELOPER_ROUTE.test(pathname);
}

export function denyDeveloperRoute(
  pathname: string,
  development: boolean,
): void {
  if (!development && isDeveloperRoute(pathname)) error(404, "Not found");
}
