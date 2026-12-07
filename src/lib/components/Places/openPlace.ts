import { goto } from "$app/navigation";
import { enterPlace } from "$lib/components/Field";

const SIDE_BY_SIDE = "(min-width: 1024px)";

export function openPlace(href: string): Promise<unknown> {
  return matchMedia(SIDE_BY_SIDE).matches ? enterPlace(href) : goto(href);
}
