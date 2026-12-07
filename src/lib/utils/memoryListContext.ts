import type { MemoryList } from "./memoryNeighbours";
import { onProtectedWipe } from "./protectedMedia";

const STORAGE_KEY = "nostuva.memory-list";

let current: MemoryList | null = null;

function isProtected(list: MemoryList): boolean {
  return list.source === "vault" || list.url.startsWith("/vault/");
}

export function rememberMemoryList(list: MemoryList) {
  current = list;
  try {
    if (isProtected(list)) sessionStorage.removeItem(STORAGE_KEY);
    else sessionStorage.setItem(STORAGE_KEY, JSON.stringify(list));
  } catch {
    return;
  }
}

onProtectedWipe(() => {
  if (current && isProtected(current)) current = null;
});

export function recallMemoryList(): MemoryList | null {
  if (current) return current;
  try {
    const raw = sessionStorage.getItem(STORAGE_KEY);
    current = raw ? (JSON.parse(raw) as MemoryList) : null;
  } catch {
    current = null;
  }
  return current;
}

export function forgetMemoryList() {
  current = null;
  try {
    sessionStorage.removeItem(STORAGE_KEY);
  } catch {
    return;
  }
}

export function listUrlFor(memoryId: string): string | null {
  const list = recallMemoryList();
  return list?.ids.includes(memoryId) ? list.url : null;
}
