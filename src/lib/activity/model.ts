export type NoticeKind = "silent" | "note" | "undo" | "error";
export type WorkKind = "analysis" | "models" | "sync" | "import" | "backup";

export interface ActivityAction {
  label: string;
  href?: string;
}

export interface ActivityEvent {
  id: string;
  kind: NoticeKind;
  title: string;
  detail?: string;
  time: number;
  fix?: ActivityAction;
  undo?: "live" | "expired" | "undone";
  seen: boolean;
  dismissed: boolean;
  resolved: boolean;
}

export interface ActivityWork {
  id: string;
  kind: WorkKind;
  label: string;
  progress: number | null;
  startedAt: number;
}

export interface NoticeAction extends ActivityAction {
  run?: () => Promise<unknown> | unknown;
}

interface LiveNotice {
  remaining: number;
  paused: Set<string>;
  undo?: () => Promise<unknown>;
  fix?: NoticeAction;
  busy: boolean;
}

export const HISTORY_AGE = 7 * 24 * 60 * 60 * 1000;
export const HISTORY_LIMIT = 200;
export const UNDO_DURATION = 6000;
export const NOTE_DURATION = 2000;
export const WORK_DELAY = 1500;

function scheduleTimeout(
  callback: () => void,
  delay: number,
): ReturnType<typeof setTimeout> {
  return setTimeout(callback, delay) as ReturnType<typeof setTimeout>;
}

export function retainHistory(events: ActivityEvent[], now: number) {
  return [...new Map(events.map(event => [event.id, event])).values()]
    .filter(event => event.time > now - HISTORY_AGE)
    .sort((a, b) => b.time - a.time)
    .slice(0, HISTORY_LIMIT);
}

export function createActivityModel(
  options: {
    now?: () => number;
    changed?: (persist: boolean) => void;
    schedule?: (
      callback: () => void,
      delay: number,
    ) => ReturnType<typeof setTimeout>;
    cancel?: (timer: ReturnType<typeof setTimeout>) => void;
  } = {},
) {
  const now = options.now ?? Date.now;
  const schedule = options.schedule ?? scheduleTimeout;
  const cancel = options.cancel ?? clearTimeout;
  let history: ActivityEvent[] = [];
  let work: ActivityWork[] = [];
  let queue: string[] = [];
  const live = new Map<string, LiveNotice>();
  const pendingEvents = new Map<string, ActivityEvent>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastTick = now();
  let sequence = 0;

  function eventOf(id: string) {
    return history.find(event => event.id === id) ?? pendingEvents.get(id);
  }

  function tick() {
    const time = now();
    const current = queue[0] && live.get(queue[0]);
    if (current && !current.paused.size && !current.busy) {
      current.remaining -= Math.max(0, time - lastTick);
      if (current.remaining <= 0) {
        const event = eventOf(queue[0]);
        if (event?.undo === "live") event.undo = "expired";
        pendingEvents.delete(queue[0]);
        live.delete(queue[0]);
        queue.shift();
      }
    }
    lastTick = time;
    const retained = retainHistory(history, time);
    const removed = new Set(
      history.filter(event => !retained.includes(event)).map(event => event.id),
    );
    for (const id of removed) if (!pendingEvents.has(id)) live.delete(id);
    queue = queue.filter(id => !removed.has(id) || pendingEvents.has(id));
    const changed = retained.length !== history.length;
    history = retained;
    return changed;
  }

  function notify(persist = false) {
    const before = queue[0];
    const pruned = tick();
    persist ||= pruned || before !== queue[0];
    if (timer !== undefined) cancel(timer);
    const current = queue[0] && live.get(queue[0]);
    const deadlines = work
      .map(job => job.startedAt + WORK_DELAY - now())
      .filter(delay => delay > 0);
    if (
      current &&
      !current.paused.size &&
      !current.busy &&
      Number.isFinite(current.remaining)
    )
      deadlines.push(Math.max(1, current.remaining));
    if (history.length)
      deadlines.push(
        Math.max(1, history[history.length - 1].time + HISTORY_AGE - now()),
      );
    timer = deadlines.length
      ? schedule(
          () => {
            const before = queue[0];
            const pruned = tick();
            notify(pruned || before !== queue[0]);
          },
          Math.min(...deadlines),
        )
      : undefined;
    options.changed?.(persist);
  }

  function add(
    kind: NoticeKind,
    title: string,
    detail?: string,
    fix?: NoticeAction,
    undo?: () => Promise<unknown>,
    showFor?: number,
  ) {
    tick();
    const id = `${now().toString(36)}-${(++sequence).toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
    const event: ActivityEvent = {
      id,
      kind,
      title: [...title].slice(0, 256).join(""),
      detail: detail ? [...detail].slice(0, 16000).join("") : undefined,
      time: now(),
      fix: fix
        ? { label: [...fix.label].slice(0, 50).join(""), href: fix.href }
        : undefined,
      undo: undo ? "live" : undefined,
      seen: kind !== "error",
      dismissed: false,
      resolved: false,
    };
    history = retainHistory([event, ...history], now());
    if (kind !== "silent") pendingEvents.set(id, event);
    if (kind !== "silent") {
      live.set(id, {
        remaining: showFor ?? (kind === "error" ? Infinity : UNDO_DURATION),
        paused: new Set(),
        undo,
        fix,
        busy: false,
      });
      const firstError = queue.findIndex(
        candidate => eventOf(candidate)?.kind === "error",
      );
      if (kind !== "error" && firstError !== -1)
        queue.splice(firstError, 0, id);
      else queue.push(id);
    }
    tick();
    notify(true);
    return id;
  }

  function dismiss(id: string) {
    tick();
    const event = eventOf(id);
    if (event) {
      event.dismissed = true;
      event.seen = true;
      if (event.undo === "live") event.undo = "expired";
    }
    pendingEvents.delete(id);
    if (event?.kind !== "error" || event.resolved || !history.includes(event))
      live.delete(id);
    queue = queue.filter(candidate => candidate !== id);
    notify(true);
  }

  async function undo(
    id = [...queue].reverse().find(candidate => !!live.get(candidate)?.undo),
  ) {
    tick();
    if (!id) return false;
    const entry = live.get(id);
    if (!entry?.undo || entry.busy) return false;
    entry.busy = true;
    notify();
    try {
      await entry.undo();
      const event = eventOf(id);
      if (event) {
        event.undo = "undone";
        event.resolved = true;
      }
      dismiss(id);
      return true;
    } catch (error) {
      entry.busy = false;
      const retryUndo = entry.undo;
      add(
        "error",
        "Couldn't undo that",
        error instanceof Error ? error.message : String(error),
        {
          label: "Retry",
          run: async () => {
            await retryUndo();
            const event = eventOf(id);
            if (event) {
              event.undo = "undone";
              event.resolved = true;
            }
            dismiss(id);
          },
        },
      );
      notify();
      return false;
    }
  }

  function resolve(id: string) {
    const event = eventOf(id);
    if (event) event.resolved = true;
    dismiss(id);
  }

  return {
    get history() {
      return history;
    },
    get pendingErrors() {
      return [...pendingEvents.values()].filter(
        event => event.kind === "error",
      );
    },
    get work() {
      return work;
    },
    get working() {
      return work.some(job => now() - job.startedAt >= WORK_DELAY);
    },
    get current() {
      return queue[0] ? (eventOf(queue[0]) ?? null) : null;
    },
    get hasUndo() {
      return queue.some(id => !!live.get(id)?.undo && !live.get(id)?.busy);
    },
    get queued() {
      return Math.max(0, queue.length - 1);
    },
    get unseenErrors() {
      return [
        ...new Map(
          [...history, ...pendingEvents.values()].map(event => [
            event.id,
            event,
          ]),
        ).values(),
      ].filter(
        event => event.kind === "error" && !event.seen && !event.resolved,
      ).length;
    },
    busy(id: string) {
      return live.get(id)?.busy ?? false;
    },
    canUndo(id: string) {
      return !!live.get(id)?.undo && !live.get(id)?.busy;
    },
    canFix(id: string) {
      return !!live.get(id)?.fix?.run && !live.get(id)?.busy;
    },
    silent(title: string, detail?: string) {
      return add("silent", title, detail);
    },
    note(title: string, showFor = NOTE_DURATION) {
      return add("note", title, undefined, undefined, undefined, showFor);
    },
    linked(title: string, link: ActivityAction, showFor = NOTE_DURATION) {
      return add("note", title, undefined, link, undefined, showFor);
    },
    error(
      title: string,
      detail?: string,
      fix: NoticeAction = { label: "Details" },
    ) {
      return add("error", title, detail, fix);
    },
    undoable(title: string, undo: () => Promise<unknown>, detail?: string) {
      return add("undo", title, detail, undefined, undo);
    },
    dismiss,
    resolve,
    undo,
    pause(id: string, reason: string, paused: boolean) {
      tick();
      const entry = live.get(id);
      if (!entry) return;
      if (paused) entry.paused.add(reason);
      else entry.paused.delete(reason);
      notify();
    },
    markSeen(ids: string[]) {
      for (const id of ids) {
        const event = eventOf(id);
        if (event) event.seen = true;
      }
      notify(true);
    },
    async fix(id: string) {
      const entry = live.get(id);
      if (!entry?.fix?.run || entry.busy) return false;
      entry.busy = true;
      notify();
      try {
        const result = await entry.fix.run();
        if (result === false) return false;
        resolve(id);
        return true;
      } catch (error) {
        const event = eventOf(id);
        if (event)
          event.detail = error instanceof Error ? error.message : String(error);
        return false;
      } finally {
        entry.busy = false;
        notify(true);
      }
    },
    hydrate(saved: ActivityEvent[], pending: ActivityEvent[] = []) {
      history = retainHistory(
        [
          ...saved.map(event => ({
            ...event,
            undo: event.undo === "live" ? ("expired" as const) : event.undo,
          })),
          ...history,
        ],
        now(),
      );
      for (const event of [
        ...new Map(
          [...pending, ...history].map(event => [event.id, event]),
        ).values(),
      ].sort((a, b) => a.time - b.time)) {
        if (
          event.kind === "error" &&
          !event.dismissed &&
          !event.resolved &&
          !live.has(event.id)
        ) {
          pendingEvents.set(event.id, event);
          event.fix = event.fix?.href ? event.fix : { label: "Details" };
          live.set(event.id, {
            remaining: Infinity,
            paused: new Set(),
            fix: event.fix,
            busy: false,
          });
          queue.push(event.id);
        }
      }
      tick();
      notify(true);
    },
    startWork(
      id: string,
      kind: WorkKind,
      label: string,
      progress: number | null = null,
      startedAt?: number,
    ) {
      const existing = work.find(job => job.id === id);
      work = [
        ...work.filter(job => job.id !== id),
        {
          id,
          kind,
          label,
          progress,
          startedAt: existing?.startedAt ?? startedAt ?? now(),
        },
      ];
      tick();
      notify();
    },
    finishWork(id: string, title?: string) {
      const existed = work.some(job => job.id === id);
      work = work.filter(job => job.id !== id);
      if (existed && title) add("silent", title);
      else notify();
    },
    dispose() {
      if (timer !== undefined) cancel(timer);
    },
  };
}
