import { page } from "$app/state";
import { COMPOSER_INPUT } from "../Shell/compose";

const POLL_MS = 60;
const GIVE_UP_MS = 8000;

export function composerReady(): Promise<boolean> {
  return new Promise(resolve => {
    const started = performance.now();
    const timer = setInterval(() => {
      const ready = !!document.querySelector(COMPOSER_INPUT);
      const abandoned =
        page.url.pathname !== "/" || performance.now() - started > GIVE_UP_MS;
      if (ready || abandoned) {
        clearInterval(timer);
        resolve(ready);
      }
    }, POLL_MS);
  });
}
