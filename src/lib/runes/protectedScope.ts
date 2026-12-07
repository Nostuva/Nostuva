import { getContext, setContext } from "svelte";

export interface ProtectedScope {
  readonly spaceId: string;
  readonly epoch: number;
}

const CONTEXT_KEY = Symbol("protected-scope");

export function setProtectedScope(scope: ProtectedScope) {
  setContext(CONTEXT_KEY, scope);
}

export function getProtectedScope(): ProtectedScope | undefined {
  return getContext<ProtectedScope | undefined>(CONTEXT_KEY);
}
