import { uiPreferences } from "$lib/runes/uiPreferences.svelte";

function dayKey(memoryId: string, date: string): string {
  return `${memoryId}:${date}`;
}

export function isPastDayConfirmed(memoryId: string, date: string): boolean {
  return uiPreferences
    .get("confirmedPastDays")
    .includes(dayKey(memoryId, date));
}

export function confirmPastDay(memoryId: string, date: string): void {
  const confirmed = uiPreferences.get("confirmedPastDays");
  const key = dayKey(memoryId, date);
  if (!confirmed.includes(key))
    uiPreferences.set("confirmedPastDays", [...confirmed, key]);
}
