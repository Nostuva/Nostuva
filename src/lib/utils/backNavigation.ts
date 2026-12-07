export interface BackNavigationHost {
  traverseBack(): void;
  replaceWith(url: string): Promise<void> | void;
}

export interface TrackedNavigation {
  type: string;
  delta?: number;
  fromUrl?: string;
  toUrl?: string;
}

export function createBackNavigator(host: BackNavigationHost) {
  let position = 0;
  let replacing = false;

  function createsEntry(navigation: TrackedNavigation) {
    if (replacing) return false;
    if (navigation.type === "link") {
      return navigation.fromUrl !== navigation.toUrl;
    }
    return navigation.type === "goto" || navigation.type === "form";
  }

  function record(navigation: TrackedNavigation) {
    if (navigation.type === "enter") {
      position = 0;
    } else if (navigation.type === "popstate") {
      position =
        navigation.delta === undefined ? 0 : position + navigation.delta;
    } else if (createsEntry(navigation)) {
      position += 1;
    }
  }

  function canTraverseBack() {
    return position > 0;
  }

  async function replace(url: string) {
    replacing = true;
    try {
      await host.replaceWith(url);
    } finally {
      replacing = false;
    }
  }

  async function back(parentUrl: string) {
    if (canTraverseBack()) {
      host.traverseBack();
      return;
    }
    await replace(parentUrl);
  }

  function forgetTraversal() {
    position = 0;
  }

  return { record, back, replace, canTraverseBack, forgetTraversal };
}
