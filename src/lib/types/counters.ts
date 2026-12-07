export type CounterKind = "increase_auto" | "increase_manual" | "decrease";

export interface CounterMeta {
  memory_id: string;
  kind: CounterKind;
  start_date: string;
  target_date: string | null;
  total_count: number;
  days_count: number;
  current_streak: number;
  best_streak: number;
  last_increment_date: string | null;
  timezone: string | null;
  text_color: string | null;
  glow_color: string | null;
  scene: string | null;
  continue_as_since: number;
  origin_kind: CounterKind | null;
  origin_start_date: string | null;
  origin_target_date: string | null;
  converted_at: number | null;
  created_at: number;
  updated_at: number;
}

export interface CounterEntry {
  id: string;
  memory_id: string;
  entry_date: string;
  increment_count: number;
  note: string | null;
  created_at: number;
  updated_at: number;
}

export interface CreateCounterInput {
  kind: CounterKind;
  start_date: string;
  target_date?: string | null;
  timezone?: string | null;
  scene?: string | null;
  title?: string;
}
