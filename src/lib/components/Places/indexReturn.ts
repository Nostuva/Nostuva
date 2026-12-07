import { goto } from "$app/navigation";
import { SETTINGS_INDEX } from "$lib/settings/places";
import { goBack, replaceCurrentEntry } from "$lib/utils/navigationHistory";

let openedFromIndex = false;
let replacingWith: string | null = null;

const target = (url: URL | undefined) => (url ? url.pathname + url.hash : "");

export function noteSettingsNavigation(
  from: URL | undefined,
  to: URL | undefined,
  type: string,
) {
  if (replacingWith !== null && target(to) === replacingWith) {
    replacingWith = null;
    return;
  }
  openedFromIndex =
    type !== "popstate" &&
    from?.pathname === SETTINGS_INDEX &&
    to?.pathname !== SETTINGS_INDEX;
}

export function replaceSettingsEntry(href: string) {
  replacingWith = href;
  return replaceCurrentEntry(href);
}

export function returnToSettingsIndex(event?: Event) {
  event?.preventDefault();
  if (openedFromIndex) {
    openedFromIndex = false;
    return goBack(SETTINGS_INDEX);
  }
  return goto(SETTINGS_INDEX, { replaceState: true });
}
