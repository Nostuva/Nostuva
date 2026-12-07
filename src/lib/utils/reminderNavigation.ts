import { error } from "@tauri-apps/plugin-log";

interface ReminderBridge {
  takeReminder(): string;
}

export function installReminderNavigation(
  navigate: (url: string) => Promise<unknown>,
): () => void {
  const bridge = (window as Window & { NostuvaLaunch?: ReminderBridge })
    .NostuvaLaunch;
  if (!bridge?.takeReminder) return () => {};
  let active = true;
  function openReminder() {
    if (!active) return;
    const id = bridge!.takeReminder();
    if (!id) return;
    void navigate(`/${encodeURIComponent(id)}`).catch(failure => {
      void error(`Couldn't open the reminder's memory: ${String(failure)}`);
    });
  }
  window.addEventListener("app:reminder", openReminder);
  window.addEventListener("app:resume", openReminder);
  queueMicrotask(openReminder);
  return () => {
    active = false;
    window.removeEventListener("app:reminder", openReminder);
    window.removeEventListener("app:resume", openReminder);
  };
}
