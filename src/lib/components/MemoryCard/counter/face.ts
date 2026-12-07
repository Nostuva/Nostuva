import type { CounterMeta } from "../../../types/counters";
import { daysBetween } from "../../../memory/counterStrip";
import type { CounterMode } from "../../cards/CounterFace.svelte";
import { daysLabel } from "../../../utils/counterLabel";

export interface CounterFace {
  mode: CounterMode;
  value: string;
  label: string;
}

export function counterFace(
  meta: Pick<CounterMeta, "kind" | "target_date">,
  count: number,
  today: string,
): CounterFace {
  if (meta.kind !== "decrease") {
    return {
      mode: "since",
      value: String(count),
      label: daysLabel("since", count),
    };
  }
  if (!meta.target_date) {
    return { mode: "undated", value: "—", label: "Days until" };
  }
  const left = daysBetween(today, meta.target_date);
  if (left === 0) return { mode: "today", value: "Today", label: "Due" };
  if (left < 0) return { mode: "passed", value: "Passed", label: "Due" };
  return {
    mode: "until",
    value: String(count),
    label: daysLabel("until", count),
  };
}
