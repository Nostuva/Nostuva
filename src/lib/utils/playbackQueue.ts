export const DESKTOP_PLAYBACK_LIMIT = 5;
export const PLAYBACK_FAILURE_CEILING = 3;
export const PLAYBACK_LOOP_CEILING = 6;
export const PLAYBACK_MIN_HOLD_SECONDS = 30;

function boundedLimit(limit: number) {
  return Number.isFinite(limit)
    ? Math.min(5, Math.max(0, Math.floor(limit)))
    : 0;
}

export function playbackLimit(
  _mobile: boolean,
  cores: number | undefined,
  memory?: number,
) {
  const cpuLimit =
    cores !== undefined && Number.isFinite(cores) && cores > 0
      ? Math.max(1, Math.floor(cores))
      : 5;
  const memoryLimit =
    memory !== undefined && Number.isFinite(memory) && memory > 0
      ? memory <= 1
        ? 0
        : memory <= 2
          ? 2
          : memory <= 4
            ? 3
            : 5
      : 5;
  return Math.min(5, cpuLimit, memoryLimit);
}

export interface PlaybackMedia {
  width?: number | null;
  height?: number | null;
  byteSize?: number;
  duration?: number;
}

export function playbackCost(media: PlaybackMedia) {
  const pixels = (media.width ?? 0) * (media.height ?? 0);
  const bitrate =
    media.duration && Number.isFinite(media.duration) && media.duration > 0
      ? ((media.byteSize ?? 0) * 8) / media.duration
      : 0;
  return pixels > 1920 * 1080 || bitrate > 20_000_000 ? 2 : 1;
}

export function playbackStruggling(sample: {
  total: number;
  dropped: number;
  late: number;
  elapsed: number;
  advanced: number;
  observedFrames?: number;
  frameAge?: number;
}) {
  return (
    (sample.dropped >= 3 &&
      sample.dropped / Math.max(1, sample.total) >= 0.1) ||
    sample.late >= 3 ||
    ((sample.observedFrames ?? 0) > 0 && (sample.frameAge ?? 0) >= 2000) ||
    (sample.elapsed >= 2000 && sample.advanced < (sample.elapsed / 1000) * 0.5)
  );
}

export function createPlaybackPressure(maximum: number) {
  const ceiling = boundedLimit(maximum);
  let limit = ceiling;
  let changedAt: number | undefined;
  let calmAt: number | undefined;
  let wasActive = false;
  return {
    get limit() {
      return limit;
    },
    sample(now: number, struggling: boolean, active = true) {
      if (!active || !wasActive) {
        changedAt = now;
        calmAt = now;
      }
      wasActive = active;
      if (!active) return limit;
      changedAt ??= now;
      calmAt ??= now;
      if (struggling) {
        calmAt = now;
        if (now - changedAt >= 2000) {
          limit = Math.max(0, limit - 1);
          changedAt = now;
        }
      } else if (now - Math.max(calmAt, changedAt) >= 15_000) {
        limit = Math.min(ceiling, limit + 1);
        changedAt = now;
      }
      return limit;
    },
  };
}

export function isWindowActive(
  visibility: DocumentVisibilityState,
  focused: boolean,
  mobile = false,
) {
  return visibility === "visible" && (mobile || focused);
}

export interface PlaybackListener {
  granted(): void;
  revoked(): void;
  suspended(): void;
  resumed(): void;
}

interface Ticket {
  listener: PlaybackListener;
  wanting: boolean;
  holding: boolean;
  queued: boolean;
  cost: number;
  failures: number;
  loops: number;
  loopedSeconds: number;
  exhausted: boolean;
}

export function createPlaybackQueue(
  initialLimit: number,
  failureCeiling = PLAYBACK_FAILURE_CEILING,
  loopCeiling = PLAYBACK_LOOP_CEILING,
  minHoldSeconds = PLAYBACK_MIN_HOLD_SECONDS,
) {
  const waiting: Ticket[] = [];
  const holding = new Set<Ticket>();
  let active = true;
  let limit = boundedLimit(initialLimit);

  function used() {
    return [...holding].reduce((sum, ticket) => sum + ticket.cost, 0);
  }

  function enqueue(ticket: Ticket) {
    if (!ticket.wanting || ticket.holding || ticket.queued) return;
    ticket.queued = true;
    waiting.push(ticket);
  }

  function promote() {
    if (!active) return;
    for (let index = 0; index < waiting.length;) {
      const next = waiting[index];
      if (next.wanting && next.cost + used() > limit) {
        index++;
        continue;
      }
      waiting.splice(index, 1);
      next.queued = false;
      if (!next.wanting) continue;
      next.holding = true;
      next.loops = 0;
      next.loopedSeconds = 0;
      holding.add(next);
      next.listener.granted();
    }
  }

  function release(ticket: Ticket) {
    if (!ticket.holding) return;
    ticket.holding = false;
    holding.delete(ticket);
    ticket.listener.revoked();
  }

  function rebalance() {
    for (const ticket of [...holding].reverse()) {
      if (used() <= limit) break;
      release(ticket);
      enqueue(ticket);
    }
    promote();
  }

  function join(listener: PlaybackListener) {
    const ticket: Ticket = {
      listener,
      wanting: false,
      holding: false,
      queued: false,
      cost: 1,
      failures: 0,
      loops: 0,
      loopedSeconds: 0,
      exhausted: false,
    };
    return {
      setCost(cost: number) {
        ticket.cost = cost >= 2 ? 2 : 1;
        rebalance();
      },
      want(wanting: boolean) {
        if (!wanting) ticket.exhausted = false;
        if (wanting && (ticket.exhausted || ticket.failures >= failureCeiling))
          return;
        ticket.wanting = wanting;
        if (wanting) enqueue(ticket);
        else release(ticket);
        promote();
      },
      fail() {
        ticket.failures++;
        ticket.wanting = false;
        release(ticket);
        promote();
      },
      played() {
        ticket.failures = 0;
      },
      looped(clipSeconds: number) {
        if (!ticket.holding) return;
        ticket.loops++;
        ticket.loopedSeconds += Number.isFinite(clipSeconds)
          ? clipSeconds
          : minHoldSeconds;
        if (ticket.loops < loopCeiling || ticket.loopedSeconds < minHoldSeconds)
          return;
        ticket.exhausted = true;
        ticket.wanting = false;
        release(ticket);
        promote();
      },
    };
  }

  function setActive(next: boolean) {
    if (next === active) return;
    active = next;
    const holders = [...holding];
    if (active) {
      holders.forEach(ticket => ticket.listener.resumed());
      promote();
    } else {
      holders.forEach(ticket => ticket.listener.suspended());
    }
  }

  return {
    join,
    setActive,
    setLimit(next: number) {
      limit = boundedLimit(next);
      rebalance();
    },
    get limit() {
      return limit;
    },
    get used() {
      return used();
    },
  };
}
