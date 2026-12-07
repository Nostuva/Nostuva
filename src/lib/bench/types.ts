export type BenchPhase = "scroll" | "search" | "open" | "cycles";

export interface BenchTarget {
  kind: string;
  id: string;
  note?: string;
}

export interface BenchSurface {
  label: string;
  kind: "dashboard" | "space" | "filter";
  slug?: string;
  query?: string;
  /** Cards the surface shows once fully mounted (from the library DB). */
  expectCards?: number;
}

export interface BenchQuery {
  label: string;
  group: string;
  text: string;
  scope?: string;
}

export interface BenchPlan {
  runId: string;
  repetition: number;
  launchedAtEpochMs: number;
  window?: { width: number; height: number };
  phases: BenchPhase[];
  maxMinutes: number;
  scroll: {
    surfaces: BenchSurface[];
    flingVelocity: number;
    flingDecayMs: number;
    flingPeriodMs: number;
    maxSeconds: number;
    /** Longest wait for the progressive mount to stop growing before a pass. */
    settleSeconds: number;
    /** false: frame gaps only, no visible-card bookkeeping (to measure the runner's own cost). */
    track?: boolean;
  };
  search: { queries: BenchQuery[]; keyDelayMs: [number, number] };
  open: { targets: BenchTarget[]; repeats: number; paging: boolean };
  cycles: { count: number; settleMs: number; targets?: BenchTarget[] };
}

export interface Sample {
  metric: string;
  ms: number | null;
  phase: string;
  label?: string;
  kind?: string;
  timedOut?: boolean;
  detail?: Record<string, unknown>;
}

export interface Mark {
  phase: string;
  label?: string;
  index?: number;
  epochMs: number;
}
