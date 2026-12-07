<script lang="ts">
  import { untrack } from "svelte";
  import { info } from "@tauri-apps/plugin-log";
  import { formatDate } from "$lib/utils/formatDate";

  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import DateField from "$lib/components/DateField.svelte";
  import Stepper from "./Stepper.svelte";
  import WeekdayChips from "./WeekdayChips.svelte";
  import { notice, taskSelection, taskSchedulesStore } from "$runes";
  import { memoryStore } from "$lib/memoryStore";
  import {
    upsertMemorySchedule,
    deleteMemorySchedule,
    syncMemoryTasks,
  } from "$lib/commands/schedules";
  import { parseInvokeError } from "$lib/utils";
  import type {
    EndMode,
    MemorySchedule,
    MonthlyMode,
    RepeatUnit,
    ScheduleTargetScope,
    UpsertMemoryScheduleInput,
  } from "$types";

  interface Props {
    open: boolean;
    onClose: () => void;
    memoryId: string;
    scope: ScheduleTargetScope;
    taskItemIds: string[];
    /** Flush pending note edits so task rows exist before targeting them. */
    onBeforeSave?: () => Promise<void>;
  }

  let { open, onClose, memoryId, scope, taskItemIds, onBeforeSave }: Props =
    $props();

  type NotifyUnit = "hours" | "days" | "weeks";
  const NOTIFY_UNIT_MINUTES: Record<NotifyUnit, number> = {
    hours: 60,
    days: 24 * 60,
    weeks: 7 * 24 * 60,
  };

  const REPEAT_UNITS: Array<{ value: RepeatUnit | null; label: string }> = [
    { value: null, label: "off" },
    { value: "day", label: "days" },
    { value: "week", label: "weeks" },
    { value: "month", label: "months" },
    { value: "year", label: "years" },
  ];

  const NTH_WEEK_OPTIONS = [
    { value: 1, label: "first" },
    { value: 2, label: "second" },
    { value: 3, label: "third" },
    { value: 4, label: "fourth" },
    { value: -1, label: "last" },
  ];

  const WEEKDAY_NAMES = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
  ];

  let repeatUnit = $state<RepeatUnit | null>(null);
  let repeatInterval = $state(1);
  let weekdays = $state<number[]>([]);
  let monthlyMode = $state<MonthlyMode>("monthdays");
  let monthdays = $state<number[]>([]);
  let nthWeek = $state(1);
  let nthWeekday = $state(1);
  let timeStr = $state("09:00");
  let onceDate = $state<string | null>(null);
  let notifyUnit = $state<NotifyUnit | null>(null);
  let notifyValue = $state(1);
  let endMode = $state<EndMode>("never");
  let endDate = $state("");
  let endCount = $state(1);
  let saving = $state(false);
  let existingSchedule = $state<MemorySchedule | null>(null);

  const plural = $derived(scope === "memory" || taskItemIds.length > 1);
  const todayStr = $derived(toDateStr(new Date()));

  const summaryDate = $derived(
    onceDate ? formatDate(onceDate, { year: "unlessCurrent" }) : "…",
  );

  $effect(() => {
    if (!open) return;
    untrack(() => prefill());
  });

  function toDateStr(date: Date): string {
    const m = String(date.getMonth() + 1).padStart(2, "0");
    const d = String(date.getDate()).padStart(2, "0");
    return `${date.getFullYear()}-${m}-${d}`;
  }

  function toTimeStr(hour: number, minute: number): string {
    return `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
  }

  function resetForm() {
    repeatUnit = null;
    repeatInterval = 1;
    weekdays = [];
    monthlyMode = "monthdays";
    monthdays = [];
    nthWeek = 1;
    nthWeekday = 1;
    timeStr = "09:00";
    onceDate = null;
    notifyUnit = null;
    notifyValue = 1;
    endMode = "never";
    endDate = "";
    endCount = 1;
  }

  function prefill() {
    resetForm();

    const schedules = taskSchedulesStore.schedules;
    existingSchedule =
      scope === "memory"
        ? (schedules.find(s => s.targetScope === "memory") ?? null)
        : (schedules.find(
            s =>
              s.targetScope === "tasks" &&
              taskItemIds.some(id => s.taskItemIds.includes(id)),
          ) ?? null);

    const found = existingSchedule;
    if (!found) return;

    timeStr = toTimeStr(found.hour ?? 9, found.minute ?? 0);

    if (found.kind === "reminder" && found.mode === "once") {
      if (found.onceAt) {
        const d = new Date(found.onceAt);
        onceDate = toDateStr(d);
        timeStr = toTimeStr(d.getHours(), d.getMinutes());
      }
      return;
    }

    repeatUnit = found.repeatUnit ?? "week";
    repeatInterval = found.repeatInterval || 1;
    weekdays = (found.days ?? [])
      .map(d => d.weekday)
      .filter((d): d is number => d !== null);
    monthdays = (found.days ?? [])
      .map(d => d.monthday)
      .filter((d): d is number => d !== null);
    monthlyMode = found.monthlyMode ?? "monthdays";
    nthWeek = found.nthWeek ?? 1;
    nthWeekday = found.nthWeekday ?? 1;
    endMode = found.endMode ?? "never";
    endDate = found.endAt ? toDateStr(new Date(found.endAt)) : "";
    endCount = found.endCount ?? 1;

    const minutes = found.remindBeforeMinutes;
    if (minutes == null || minutes <= 0) {
      notifyUnit = null;
    } else if (minutes % NOTIFY_UNIT_MINUTES.weeks === 0) {
      notifyUnit = "weeks";
      notifyValue = minutes / NOTIFY_UNIT_MINUTES.weeks;
    } else if (minutes % NOTIFY_UNIT_MINUTES.days === 0) {
      notifyUnit = "days";
      notifyValue = minutes / NOTIFY_UNIT_MINUTES.days;
    } else {
      notifyUnit = "hours";
      notifyValue = Math.max(1, Math.round(minutes / 60));
    }
  }

  function selectRepeatUnit(unit: RepeatUnit | null) {
    repeatUnit = unit;
    if (unit === "week" && weekdays.length === 0) {
      // ISO weekday of today as a sensible default
      weekdays = [((new Date().getDay() + 6) % 7) + 1];
    }
  }

  function toggleWeekday(weekday: number) {
    weekdays = weekdays.includes(weekday)
      ? weekdays.filter(d => d !== weekday)
      : [...weekdays, weekday];
  }

  function toggleMonthday(day: number) {
    monthdays = monthdays.includes(day)
      ? monthdays.filter(d => d !== day)
      : [...monthdays, day];
  }

  function buildInput(): UpsertMemoryScheduleInput | string {
    const [hour, minute] = timeStr.split(":").map(Number);
    if (!Number.isFinite(hour) || !Number.isFinite(minute)) {
      return "Pick a valid time";
    }

    const base = {
      id: existingSchedule?.id,
      memoryId,
      enabled: true,
      hour,
      minute,
      timeMode: "exact" as const,
      timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
      contentMode: "auto" as const,
      targetScope: scope,
      taskItemIds: scope === "tasks" ? taskItemIds : [],
    };

    if (repeatUnit === null) {
      if (!onceDate) return "Pick a reminder date";
      const onceAt = new Date(`${onceDate}T${timeStr}`).getTime();
      return {
        ...base,
        kind: "reminder",
        mode: "once",
        onceAt,
        channel: "reminders",
        days: [],
      };
    }

    if (endMode === "date" && !endDate) return "Pick an end date";

    const days =
      repeatUnit === "week"
        ? weekdays.map(weekday => ({ weekday, month: null, monthday: null }))
        : repeatUnit === "month" && monthlyMode === "monthdays"
          ? monthdays.map(monthday => ({
              weekday: null,
              month: null,
              monthday,
            }))
          : [];
    const nthMode = repeatUnit === "month" && monthlyMode === "nth_weekday";

    return {
      ...base,
      kind: "todo_reset",
      mode: "recurring",
      channel: "todo-reset",
      days,
      repeatUnit,
      repeatInterval,
      anchorAt: Date.now(),
      monthlyMode: repeatUnit === "month" ? monthlyMode : null,
      nthWeek: nthMode ? nthWeek : null,
      nthWeekday: nthMode ? nthWeekday : null,
      endMode,
      endAt:
        endMode === "date" && endDate
          ? new Date(`${endDate}T23:59`).getTime()
          : null,
      endCount: endMode === "count" ? endCount : null,
      remindBeforeMinutes:
        notifyUnit === null
          ? null
          : notifyValue * NOTIFY_UNIT_MINUTES[notifyUnit],
    };
  }

  const store = memoryStore();

  async function save() {
    if (saving || !store.allows("reminders")) return;

    const input = buildInput();
    if (typeof input === "string") {
      notice.error(input);
      return;
    }

    saving = true;
    try {
      await onBeforeSave?.();
      if (scope === "tasks") {
        await syncMemoryTasks(memoryId);
      }
      await upsertMemorySchedule(input);
      void info(
        `Saved ${input.kind} schedule for memory ${memoryId} (${scope}, ${taskItemIds.length} task(s))`,
      );
      await taskSchedulesStore.load(memoryId);
      taskSelection.clear();
      onClose();
    } catch (error) {
      const appError = parseInvokeError(error);
      notice.error("Couldn't save the schedule", appError.details);
    } finally {
      saving = false;
    }
  }

  async function removeSchedule() {
    if (!existingSchedule || saving || !store.allows("reminders")) return;
    saving = true;
    try {
      await deleteMemorySchedule(existingSchedule.id);
      await taskSchedulesStore.load(memoryId);
      taskSelection.clear();
      onClose();
    } catch (error) {
      const appError = parseInvokeError(error);
      notice.error("Couldn't remove the schedule", appError.details);
    } finally {
      saving = false;
    }
  }
</script>

<BottomSheet title="Task settings" {open} {onClose} variant="archive">
  <div class="sheet-body">
    <h2 class="sheet-title">
      {plural ? "Tasks configuration" : "Task configuration"}
    </h2>

    {#if repeatUnit === null}
      <div class="config-row">
        <span>
          Remind me by <span class="accent">{summaryDate}</span> at
        </span>
        <input type="time" class="time-input" bind:value={timeStr} />
      </div>

      <DateField
        label="Date"
        value={onceDate ?? ""}
        emptyLabel="Pick a date"
        min={todayStr}
        onSelect={iso => (onceDate = iso)}
      />
    {:else}
      <div class="config-row">
        <span>
          Repeat every
          <span class="accent">
            {repeatInterval}
            {repeatInterval === 1
              ? REPEAT_UNITS.find(u => u.value === repeatUnit)?.label.replace(
                  /s$/,
                  "",
                )
              : REPEAT_UNITS.find(u => u.value === repeatUnit)?.label}
          </span>
          at
        </span>
        <input type="time" class="time-input" bind:value={timeStr} />
      </div>

      <div class="config-row">
        <span>Notify me</span>
        <div class="flex items-center gap-2">
          {#if notifyUnit !== null}
            <div class="w-24">
              <Stepper value={notifyValue} onChange={v => (notifyValue = v)} />
            </div>
          {/if}
          <div class="unit-chips">
            <button
              type="button"
              class="unit-chip"
              class:unit-chip--on={notifyUnit === null}
              onclick={() => (notifyUnit = null)}
            >
              never
            </button>
            {#each ["hours", "days", "weeks"] as const as unit (unit)}
              <button
                type="button"
                class="unit-chip"
                class:unit-chip--on={notifyUnit === unit}
                onclick={() => (notifyUnit = unit)}
              >
                {unit}
              </button>
            {/each}
          </div>
        </div>
      </div>
      {#if notifyUnit !== null}
        <p class="hint">before each repetition</p>
      {/if}
    {/if}

    <div class="section">
      <span class="section-label">Repeat</span>
      <div class="flex items-center gap-3">
        {#if repeatUnit !== null}
          <div class="w-28 shrink-0">
            <Stepper
              value={repeatInterval}
              onChange={v => (repeatInterval = v)}
            />
          </div>
        {/if}
        <div class="unit-chips flex-1">
          {#each REPEAT_UNITS as option (option.label)}
            <button
              type="button"
              class="unit-chip"
              class:unit-chip--on={repeatUnit === option.value}
              onclick={() => selectRepeatUnit(option.value)}
            >
              {option.label}
            </button>
          {/each}
        </div>
      </div>

      {#if repeatUnit === "week"}
        <WeekdayChips selected={weekdays} onToggle={toggleWeekday} />
      {:else if repeatUnit === "month"}
        <label class="radio-row">
          <input
            type="radio"
            name="monthly-mode"
            checked={monthlyMode === "monthdays"}
            onchange={() => (monthlyMode = "monthdays")}
          />
          <span class="radio-dot" aria-hidden="true"></span>
          <span>On calendar days</span>
        </label>
        {#if monthlyMode === "monthdays"}
          <DateField
            label="Days"
            emptyLabel="Pick days"
            {monthdays}
            onToggleMonthday={toggleMonthday}
          />
        {/if}
        <div class="radio-row">
          <label class="radio-choice">
            <input
              type="radio"
              name="monthly-mode"
              checked={monthlyMode === "nth_weekday"}
              onchange={() => (monthlyMode = "nth_weekday")}
            />
            <span class="radio-dot" aria-hidden="true"></span>
            <span>On the</span>
          </label>
          <select class="select-input" bind:value={nthWeek}>
            {#each NTH_WEEK_OPTIONS as option (option.value)}
              <option value={option.value}>{option.label}</option>
            {/each}
          </select>
          <select class="select-input" bind:value={nthWeekday}>
            {#each WEEKDAY_NAMES as name, i (name)}
              <option value={i + 1}>{name}</option>
            {/each}
          </select>
        </div>
      {/if}
    </div>

    {#if repeatUnit !== null}
      <div class="section">
        <span class="section-label">Ends</span>
        <div class="unit-chips">
          <button
            type="button"
            class="unit-chip"
            class:unit-chip--on={endMode === "never"}
            onclick={() => (endMode = "never")}
          >
            never
          </button>
          <button
            type="button"
            class="unit-chip"
            class:unit-chip--on={endMode === "date"}
            onclick={() => (endMode = "date")}
          >
            on date
          </button>
          <button
            type="button"
            class="unit-chip"
            class:unit-chip--on={endMode === "count"}
            onclick={() => (endMode = "count")}
          >
            after
          </button>
        </div>
        {#if endMode === "date"}
          <DateField
            label="Ends on"
            value={endDate}
            min={todayStr}
            onSelect={iso => (endDate = iso)}
          />
        {:else if endMode === "count"}
          <div class="flex items-center gap-3">
            <div class="w-28">
              <Stepper value={endCount} onChange={v => (endCount = v)} />
            </div>
            <span class="hint">occurrence{endCount === 1 ? "" : "s"}</span>
          </div>
        {/if}
      </div>
    {/if}

    <div class="footer">
      {#if existingSchedule}
        <button
          type="button"
          class="btn-remove"
          onclick={removeSchedule}
          disabled={saving}
        >
          Remove
        </button>
      {/if}
      <button type="button" class="btn-save" onclick={save} disabled={saving}>
        {saving ? "Saving…" : "Save"}
      </button>
    </div>
  </div>
</BottomSheet>

<style>
  .sheet-body {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 0.5rem 1.25rem max(1.5rem, var(--app-safe-area-bottom));
  }

  .sheet-title {
    font-size: 1.2rem;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.95);
  }

  .config-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    font-size: 0.95rem;
    color: rgba(255, 255, 255, 0.85);
  }

  .accent {
    color: var(--nk-amber);
  }

  .hint {
    font-size: 0.8rem;
    color: rgba(255, 255, 255, 0.4);
  }

  .section {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding-top: 0.5rem;
  }

  .section-label {
    font-size: 0.7rem;
    letter-spacing: 0.25em;
    text-transform: uppercase;
    color: rgba(255, 255, 255, 0.4);
  }

  .unit-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .unit-chip {
    padding: 0.4rem 0.8rem;
    border-radius: 0.75rem;
    border: 1px solid rgba(255, 255, 255, 0.1);
    background: rgba(255, 255, 255, 0.03);
    font-size: 0.8rem;
    color: rgba(255, 255, 255, 0.55);
    transition:
      background 150ms,
      border-color 150ms,
      color 150ms;
  }

  .unit-chip--on {
    background: rgba(255, 255, 255, 0.12);
    border-color: rgba(255, 255, 255, 0.35);
    color: rgba(255, 255, 255, 0.95);
  }

  .radio-row,
  .radio-choice {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 2.75rem;
    font-size: 0.9rem;
    color: rgba(255, 255, 255, 0.75);
  }

  .radio-row input[type="radio"] {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }

  .radio-dot {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: 1.1rem;
    height: 1.1rem;
    border: 1.5px solid rgba(255, 255, 255, 0.4);
    border-radius: 999px;
  }

  input:checked + .radio-dot {
    border-color: var(--nk-amber);
  }

  input:checked + .radio-dot::after {
    content: "";
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 999px;
    background: var(--nk-amber);
  }

  input:focus-visible + .radio-dot {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  .time-input,
  .select-input {
    padding: 0.4rem 0.6rem;
    border-radius: 0.6rem;
    border: 1px solid rgba(255, 255, 255, 0.12);
    background: rgba(255, 255, 255, 0.05);
    color: rgba(255, 255, 255, 0.9);
    font-size: 0.9rem;
    color-scheme: dark;
  }

  .select-input option {
    background: var(--nk-surface-sheet);
  }

  .footer {
    display: flex;
    justify-content: flex-end;
    gap: 0.75rem;
    padding-top: 0.5rem;
  }

  .btn-save,
  .btn-remove {
    padding: 0.55rem 1.4rem;
    border-radius: 0.75rem;
    font-size: 0.9rem;
    transition:
      background 150ms,
      color 150ms;
  }

  .btn-save {
    background: var(--nk-amber);
    color: var(--nk-base);
    font-weight: 600;
  }

  .btn-save:hover:not(:disabled) {
    background: var(--nk-amber-deep);
  }

  .btn-remove {
    border: 1px solid rgba(239, 68, 68, 0.35);
    color: rgba(252, 165, 165, 0.85);
  }

  .btn-remove:hover:not(:disabled) {
    background: rgba(239, 68, 68, 0.1);
  }

  .btn-save:disabled,
  .btn-remove:disabled {
    opacity: 0.5;
  }

  @media (pointer: coarse) {
    .unit-chip {
      min-width: 2.75rem;
      min-height: 2.75rem;
    }

    .btn-save,
    .btn-remove {
      min-height: 2.75rem;
    }

    .sheet-body :is(input:not([type="radio"]), select) {
      min-height: 2.75rem;
    }
  }
</style>
