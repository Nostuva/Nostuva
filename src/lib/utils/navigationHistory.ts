import { goto, type AfterNavigate } from "$app/navigation";
import { createBackNavigator } from "./backNavigation";

const navigator = createBackNavigator({
  traverseBack: () => history.back(),
  replaceWith: url => goto(url, { replace: true }),
});

export function recordNavigation(navigation: AfterNavigate) {
  navigator.record({
    type: navigation.type,
    delta: navigation.type === "popstate" ? navigation.delta : undefined,
    fromUrl: navigation.from?.url?.href,
    toUrl: navigation.to?.url?.href,
  });
}

export function forgetBackStack() {
  navigator.forgetTraversal();
}

export function goBack(parentUrl: string) {
  return navigator.back(parentUrl);
}

export function replaceCurrentEntry(url: string) {
  return navigator.replace(url);
}

export function backClickHandler(parentUrl: string) {
  return function handleBackClick(event: MouseEvent) {
    event.preventDefault();
    void goBack(parentUrl);
  };
}
