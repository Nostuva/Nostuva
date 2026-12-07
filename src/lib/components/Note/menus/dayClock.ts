export function watchDay(
  refresh: (now: Date) => void,
  target: Pick<Window, "addEventListener" | "removeEventListener"> = window,
  documentTarget: Pick<
    Document,
    "addEventListener" | "removeEventListener"
  > = document,
  now: () => Date = () => new Date(),
) {
  let timer: ReturnType<typeof setTimeout>;
  function update() {
    clearTimeout(timer);
    const current = now();
    refresh(current);
    const midnight = new Date(
      current.getFullYear(),
      current.getMonth(),
      current.getDate() + 1,
    );
    timer = setTimeout(update, midnight.getTime() - current.getTime());
  }
  update();
  target.addEventListener("focus", update);
  target.addEventListener("pageshow", update);
  target.addEventListener("app:resume", update);
  documentTarget.addEventListener("visibilitychange", update);
  return () => {
    clearTimeout(timer);
    target.removeEventListener("focus", update);
    target.removeEventListener("pageshow", update);
    target.removeEventListener("app:resume", update);
    documentTarget.removeEventListener("visibilitychange", update);
  };
}
