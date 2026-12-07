export const counterCalendar = $state({
  requestedDate: null as string | null,
});

export function requestCounterCalendarDay(date: string) {
  counterCalendar.requestedDate = date;
}

export function clearCounterCalendarRequest() {
  counterCalendar.requestedDate = null;
}
