import type { ComponentProps } from "svelte";
import type RoomStage from "$lib/components/MemoryDetail/backgrounds/RoomStage.svelte";
import type GardenStage from "$lib/components/MemoryDetail/backgrounds/GardenStage.svelte";

export interface HostedProps {
  room: ComponentProps<typeof RoomStage>;
  garden: ComponentProps<typeof GardenStage>;
}

export type HostedKind = keyof HostedProps;

export interface SceneInsets {
  top?: string;
  right?: string;
  bottom?: string;
  left?: string;
}

export interface SceneClaim<K extends HostedKind> {
  identity: string;
  handoff?: string | null;
  props: HostedProps[K];
  insets?: SceneInsets;
  fadeMs?: number;
}

export interface HostedScene<K extends HostedKind> {
  key: number;
  identity: string;
  handoff: string | null;
  props: HostedProps[K];
  insets: SceneInsets;
  fadeMs: number;
}

let keys = 0;

export function hostedScene<K extends HostedKind>(
  current: HostedScene<K> | null,
  claim: SceneClaim<K>,
): HostedScene<K> {
  const kept =
    !!current &&
    (current.identity === claim.identity || current.handoff === claim.identity);
  return {
    key: kept ? current.key : ++keys,
    identity: claim.identity,
    handoff: claim.handoff ?? null,
    props: claim.props,
    insets: claim.insets ?? {},
    fadeMs: claim.fadeMs ?? 0,
  };
}
