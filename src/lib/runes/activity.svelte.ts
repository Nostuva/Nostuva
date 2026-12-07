import { error as logError } from "@tauri-apps/plugin-log";
import {
  loadActivityHistory,
  saveActivityHistory,
} from "$lib/commands/activity";
import {
  createActivityModel,
  type ActivityEvent,
  type ActivityWork,
} from "$lib/activity/model";

interface ActivitySnapshot {
  history: ActivityEvent[];
  pendingErrors: ActivityEvent[];
  work: ActivityWork[];
  working: boolean;
  current: ActivityEvent | null;
  queued: number;
  unseenErrors: number;
  hasUndo: boolean;
  busy: Set<string>;
  undoable: Set<string>;
  fixable: Set<string>;
}

let snapshot = $state.raw<ActivitySnapshot>({
  history: [],
  pendingErrors: [],
  work: [],
  working: false,
  current: null,
  queued: 0,
  unseenErrors: 0,
  hasUndo: false,
  busy: new Set(),
  undoable: new Set(),
  fixable: new Set(),
});
let loading: Promise<void> | undefined;
let saving: Promise<void> = Promise.resolve();
let writing = false;
let ready = false;
let pendingSnapshot: {
  history: ActivityEvent[];
  pending: ActivityEvent[];
} | null = null;

function copyEvent(event: ActivityEvent): ActivityEvent {
  return { ...event, fix: event.fix ? { ...event.fix } : undefined };
}

function readSnapshot(): ActivitySnapshot {
  const history = model.history.map(copyEvent);
  const pendingErrors = model.pendingErrors.map(copyEvent);
  const current = model.current ? copyEvent(model.current) : null;
  const events = [...history, ...pendingErrors, ...(current ? [current] : [])];
  return {
    history,
    pendingErrors,
    current,
    work: model.work.map(job => ({ ...job })),
    working: model.working,
    queued: model.queued,
    unseenErrors: model.unseenErrors,
    hasUndo: model.hasUndo,
    busy: new Set(
      events.filter(event => model.busy(event.id)).map(event => event.id),
    ),
    undoable: new Set(
      events.filter(event => model.canUndo(event.id)).map(event => event.id),
    ),
    fixable: new Set(
      events.filter(event => model.canFix(event.id)).map(event => event.id),
    ),
  };
}

async function drainSaves() {
  writing = true;
  try {
    while (pendingSnapshot) {
      const saved = pendingSnapshot;
      pendingSnapshot = null;
      try {
        await saveActivityHistory(saved.history, saved.pending);
      } catch (error) {
        void logError(`Activity history could not be saved: ${String(error)}`);
      }
    }
  } finally {
    writing = false;
  }
}

const model = createActivityModel({
  changed(persist) {
    snapshot = readSnapshot();
    if (persist && ready) {
      pendingSnapshot = structuredClone({
        history: model.history,
        pending: model.pendingErrors,
      });
      if (!writing) saving = drainSaves();
    }
  },
});

export const activity = {
  ...model,
  get history() {
    return snapshot.history;
  },
  get pendingErrors() {
    return snapshot.pendingErrors;
  },
  get work() {
    return snapshot.work;
  },
  get working() {
    return snapshot.working;
  },
  get current() {
    return snapshot.current;
  },
  get queued() {
    return snapshot.queued;
  },
  get unseenErrors() {
    return snapshot.unseenErrors;
  },
  get hasUndo() {
    return snapshot.hasUndo;
  },
  busy(id: string) {
    return snapshot.busy.has(id);
  },
  canUndo(id: string) {
    return snapshot.undoable.has(id);
  },
  canFix(id: string) {
    return snapshot.fixable.has(id);
  },
  init() {
    loading ??= loadActivityHistory()
      .then(events => {
        ready = true;
        model.hydrate(events.history, events.pending);
      })
      .catch(error => {
        void logError(`Activity history could not be loaded: ${String(error)}`);
        model.error("Couldn't open the activity history", String(error), {
          label: "Retry",
          run: async () => {
            const events = await loadActivityHistory();
            ready = true;
            model.hydrate(events.history, events.pending);
          },
        });
      });
    return loading;
  },
  flush() {
    return saving;
  },
};

export const notice = {
  silent: model.silent,
  note: model.note,
  linked: model.linked,
  error: model.error,
  undo: model.undoable,
};
