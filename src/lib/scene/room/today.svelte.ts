import { localDateString } from "$lib/db/counters";

export function msToNextSecond(now: number): number {
  return 1000 - (now % 1000) + 5;
}

export function liveToday(timezone: () => string | null) {
  let today = $state(localDateString(new Date(), timezone()));
  $effect(() => {
    const zone = timezone();
    let timer: ReturnType<typeof setTimeout>;
    function check() {
      const next = localDateString(new Date(), zone);
      if (next !== today) today = next;
      timer = setTimeout(check, msToNextSecond(Date.now()));
    }
    check();
    return () => clearTimeout(timer);
  });
  return {
    get value() {
      return today;
    },
  };
}
