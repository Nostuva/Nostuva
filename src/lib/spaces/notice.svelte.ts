import { notice } from "../runes/activity.svelte";
let current = $state<{
  title: string;
  detail?: string;
  label?: string;
  run?: () => void | Promise<void>;
} | null>(null);
let timer: ReturnType<typeof setTimeout> | undefined;
export const spaceNotice = {
  get current() {
    return current;
  },
  show(
    title: string,
    label?: string,
    run?: () => void | Promise<void>,
    detail?: string,
  ) {
    clearTimeout(timer);
    current = { title, label, run, detail };
    notice.silent(title);
    timer = setTimeout(() => {
      current = null;
    }, 6000);
  },
  async act() {
    const action = current?.run;
    clearTimeout(timer);
    current = null;
    await action?.();
  },
};
