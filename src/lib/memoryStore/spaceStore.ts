import { getContext, setContext } from "svelte";
import type {
  AutomaticSpaceQuery,
  RemovedSpaceMemory,
  SpaceQueryPreview,
} from "$lib/commands/automaticSpaces";
import { plainSpaceStore } from "./plain";
import { onProtectedRoute } from "./context";
import { protectedAllows, type ProtectedAction } from "./decisions";
import type { Space } from "$lib/types";
import type { DeletePreview } from "$lib/commands/protectedSpaces";
import type { SpaceBackdrop } from "$lib/spaces/backdrops";

export interface SpaceDestination {
  id: string;
  slug: string;
  name: string | null;
  icon: string | null;
  image_attachment_id?: string | null;
  kind: "plain" | "unlocked" | "locked" | "library";
  epoch?: number;
}

export interface SpaceStore {
  readonly sealed: boolean;
  allows(action: ProtectedAction): boolean;
  pin(id: string, pinned: boolean): Promise<void>;
  trash(ids: string[]): Promise<unknown>;
  remove(
    space: Pick<Space, "id" | "is_automatic">,
    id: string,
    onRestored?: () => Promise<void>,
  ): Promise<unknown>;
  create(ids: string[]): Promise<void>;
  destinations(): Promise<SpaceDestination[]>;
  lockedDestinations(password: string): Promise<SpaceDestination[]>;
  place(
    target: SpaceDestination,
    ids: string[],
    password?: string,
  ): Promise<void>;
  setBackdrop(id: string, backdrop: SpaceBackdrop): Promise<unknown>;
  patchProfile(id: string, edit: SpaceProfileEdit): Promise<boolean>;
  refreshProfile(): Promise<unknown>;
  coverImage(id: string): Promise<string | null>;
  previewQuery(
    id: string,
    query: AutomaticSpaceQuery,
    restored: string[],
  ): Promise<SpaceQueryPreview>;
  saveQuery(
    id: string,
    query: AutomaticSpaceQuery,
    restored: string[],
  ): Promise<unknown>;
  removed(id: string): Promise<RemovedSpaceMemory[]>;
  removeProtection(password: string): Promise<string>;
  deletePreview(): Promise<DeletePreview>;
  deleteProtected(password: string, confirmation: string): Promise<void>;
  importFiles(id: string, sources: SpaceImport): Promise<number>;
}

export type SpaceImport = { files: File[] } | { paths: string[] };

export interface SpaceProfileEdit {
  name?: string;
  icon?: string;
  backdrop?: SpaceBackdrop;
  cover?: string | File | null;
}

const KEY = Symbol("space-store");

export async function refuseSpaceAction(): Promise<never> {
  throw new Error("This action is unavailable in a protected space.");
}

const lockedSpaceStore: SpaceStore = {
  sealed: true,
  allows: protectedAllows,
  pin: refuseSpaceAction,
  trash: refuseSpaceAction,
  remove: refuseSpaceAction,
  create: refuseSpaceAction,
  destinations: refuseSpaceAction,
  lockedDestinations: refuseSpaceAction,
  place: refuseSpaceAction,
  setBackdrop: refuseSpaceAction,
  patchProfile: refuseSpaceAction,
  refreshProfile: refuseSpaceAction,
  coverImage: refuseSpaceAction,
  previewQuery: refuseSpaceAction,
  saveQuery: refuseSpaceAction,
  removed: refuseSpaceAction,
  removeProtection: refuseSpaceAction,
  deletePreview: refuseSpaceAction,
  deleteProtected: refuseSpaceAction,
  importFiles: refuseSpaceAction,
};

export function setSpaceStore(store: SpaceStore) {
  setContext(KEY, store);
}

export function spaceStore(): SpaceStore {
  return (
    getContext<SpaceStore | undefined>(KEY) ??
    (onProtectedRoute() ? lockedSpaceStore : plainSpaceStore)
  );
}
