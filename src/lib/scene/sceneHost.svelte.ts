import { untrack } from "svelte";
import {
  hostedScene,
  type HostedKind,
  type HostedScene,
  type SceneClaim,
} from "./hostedScene";

export type { HostedKind, SceneClaim, SceneInsets } from "./hostedScene";

class SceneHost {
  room = $state.raw<HostedScene<"room"> | null>(null);
  garden = $state.raw<HostedScene<"garden"> | null>(null);
}

export const sceneHost = new SceneHost();

export function claimScene<K extends HostedKind>(
  kind: K,
  read: () => SceneClaim<K>,
) {
  $effect.pre(() => {
    const claim = read();
    const slot = hostedScene(
      untrack(() => sceneHost[kind] as HostedScene<K> | null),
      claim,
    );
    (sceneHost[kind] as HostedScene<K> | null) = slot;
    // The next owner claims in the same flush, so release only once it has had the chance.
    return () =>
      queueMicrotask(() => {
        if (sceneHost[kind] === slot) sceneHost[kind] = null;
      });
  });
}
