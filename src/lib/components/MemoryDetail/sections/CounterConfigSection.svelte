<script lang="ts">
  import { invalidate } from "$app/navigation";
  import { error } from "@tauri-apps/plugin-log";
  import { memoryStore } from "$lib/memoryStore";
  import { sealedText } from "$lib/attachments/sealedText";
  import { liveToday } from "$lib/scene/room/today.svelte";
  import type { CounterEntry, CounterMeta } from "$lib/types/counters";
  import type { CounterMetaPatch } from "$lib/counters/edits";
  import { sceneSettings } from "$lib/scene/sceneSettings.svelte";
  import { parseMotion } from "$lib/scene/sceneSettings";
  import { notice } from "$lib/runes/activity.svelte";
  import SegmentedControl from "$lib/components/Places/ui/SegmentedControl.svelte";
  import { SCENE_MOTION_OPTIONS } from "$lib/settings/options";
  import {
    COUNTER_COLOR_PRESETS,
    resolveTextColor,
    resolveGlowColor,
  } from "$lib/utils/counterColors";
  import { addDaysIso } from "$lib/utils/counterDays";
  import CounterDateRow from "./CounterDateRow.svelte";
  import DeviceSwitch from "./DeviceSwitch.svelte";
  import FactRow from "./FactRow.svelte";
  import { counterFacts, counted } from "./counterFacts";
  import { detailDate } from "./infoMetadata";
  import { NOTE_MAX_LENGTH, noteText } from "../counter/floorLine";

  let {
    memoryId,
    counterMeta,
    entries,
    note,
    onnote,
  }: {
    memoryId: string;
    counterMeta: CounterMeta;
    entries: CounterEntry[];
    note?: string | null;
    onnote?: (note: string | null) => void;
  } = $props();

  const store = memoryStore();
  const spelling = store.allows("systemSpelling");
  let noteDraft = $derived(noteText(note) ?? "");
  let saving = $state(false);
  const day = liveToday(() => counterMeta.timezone);
  const today = $derived(day.value);
  const facts = $derived(counterFacts(counterMeta, entries, today));
  const target = $derived(counterMeta.target_date);
  const starts = $derived(counterMeta.start_date);
  const sceneOptions = [...SCENE_MOTION_OPTIONS, { id: "off", label: "Off" }];
  const colors = $derived([
    {
      field: "text_color" as const,
      label: "Number colour",
      value: resolveTextColor(counterMeta.text_color, counterMeta.kind),
    },
    {
      field: "glow_color" as const,
      label: "Pond light",
      value: resolveGlowColor(counterMeta.glow_color, counterMeta.kind),
    },
  ]);

  async function persist(write: () => Promise<void>) {
    if (saving) return;
    saving = true;
    try {
      await write();
      await Promise.all([
        store.refresh(memoryId),
        store.sealed ? Promise.resolve() : invalidate("memories:list"),
      ]);
    } catch (e) {
      void error(`Failed to update counter [${memoryId}]: ${String(e)}`);
      notice.error("Couldn't save the counter");
    } finally {
      saving = false;
    }
  }

  function save(patch: CounterMetaPatch) {
    return persist(() => store.counters.updateMeta(memoryId, patch));
  }

  async function setScene(value: string) {
    try {
      await sceneSettings.setMode(value === "off" ? "off" : parseMotion(value));
    } catch {
      notice.error("Couldn't save the scene setting");
    }
  }

  function colorName(hex: string) {
    return (
      COUNTER_COLOR_PRESETS.find(
        preset => preset.hex.toLowerCase() === hex.toLowerCase(),
      )?.label ?? (hex.toLowerCase() === "#f4f1ea" ? "Auto" : hex)
    );
  }
</script>

{#if facts.kind === "increase_manual"}
  <section class="detail-section">
    <h2>Record</h2>
    <dl>
      <FactRow label="Today" value={facts.today} />
      <FactRow
        label="Current streak"
        value={counted(facts.current_streak, "day")}
      />
      <FactRow label="Best streak" value={counted(facts.best_streak, "day")} />
      <FactRow
        label="Days logged"
        value={facts.first
          ? `${facts.days_count} since ${detailDate(facts.first, false)}`
          : "0"}
      />
    </dl>
  </section>
  <section class="detail-section">
    <h2>Appearance</h2>
    {#each colors as color (color.field)}
      <label class="detail-row">
        <span class="text-white/50">{color.label}</span>
        <span
          class="relative inline-flex min-h-9 items-center gap-2 rounded-full border border-white/15 pr-3 pl-2 focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-(--nk-cyan)"
        >
          <span class="size-[18px] rounded-full" style:background={color.value}
          ></span>
          {colorName(color.value)}
          <select
            class="absolute inset-0 size-full cursor-pointer opacity-0"
            aria-label={color.label}
            value={color.value}
            disabled={saving}
            onchange={e => save({ [color.field]: e.currentTarget.value })}
          >
            {#if !COUNTER_COLOR_PRESETS.some(preset => preset.hex === color.value)}
              <option value={color.value}>{colorName(color.value)}</option>
            {/if}
            {#each COUNTER_COLOR_PRESETS as preset (preset.hex)}
              <option value={preset.hex}>{preset.label}</option>
            {/each}
          </select>
        </span>
      </label>
    {/each}
  </section>
{:else}
  <section class="detail-section">
    <h2>Progress</h2>
    <dl>
      {#if facts.kind === "decrease"}
        <FactRow
          label="To go"
          value={target ? counted(facts.count, "day") : "Set a target date"}
        />
        {#if facts.through !== null && facts.length !== null}
          <FactRow
            label="Through"
            value={`${facts.through}% of ${counted(facts.length, "day")}`}
          />
        {/if}
      {:else}
        <FactRow label="Count" value={counted(facts.count, "day")} />
        <FactRow
          label="That is"
          value={`${counted(facts.months, "month")}, ${counted(facts.days, "day")}`}
        />
        <FactRow
          label="Next mark"
          value={counted(facts.next.amount, facts.next.unit)}
          note={detailDate(facts.next.date)}
        />
      {/if}
    </dl>
    {#if facts.kind === "decrease" && facts.through !== null}
      <div class="mt-0.5 mb-3 h-0.5 rounded-full bg-white/8" aria-hidden="true">
        <div
          class="h-full rounded-full bg-(--nk-amber)"
          style:width={`${facts.through}%`}
        ></div>
      </div>
    {/if}
  </section>
  <section class="detail-section">
    <h2>Dates</h2>
    <CounterDateRow
      label="Starts"
      value={starts}
      max={target && target < today ? target : today}
      disabled={saving}
      onchange={value => save({ start_date: value })}
    />
    {#if facts.kind === "decrease"}
      <CounterDateRow
        label="Target"
        value={target ?? ""}
        min={starts}
        disabled={saving}
        onchange={value => save({ target_date: value })}
      />
      <DeviceSwitch
        label="At zero, keep counting"
        note={target
          ? `From ${detailDate(addDaysIso(target, 1), false)} it counts the days since.`
          : "It counts the days since after the target date."}
        checked={counterMeta.continue_as_since === 1}
        disabled={saving}
        onchange={() =>
          persist(() =>
            store.counters.setContinueAsSince(
              memoryId,
              !counterMeta.continue_as_since,
            ),
          )}
      />
    {/if}
  </section>
  {#if onnote}
    <section class="detail-section">
      <h2>Note</h2>
      <input
        class="detail-text-field w-full py-2.5 font-serif text-[15px] text-(--nk-paper) italic pointer-coarse:text-base"
        aria-label="Note"
        spellcheck={spelling ? undefined : false}
        {@attach sealedText(!spelling)}
        placeholder="One line for the page"
        maxlength={NOTE_MAX_LENGTH}
        bind:value={noteDraft}
        oninput={event => onnote(noteText(event.currentTarget.value))}
      />
    </section>
  {/if}
  <section class="detail-section">
    <h2>
      Scene <span class="detail-note">Every counter scene on this device</span>
    </h2>
    <SegmentedControl
      label="Scene motion"
      options={sceneOptions}
      value={sceneSettings.enabled ? sceneSettings.motion : "off"}
      onchange={setScene}
    />
  </section>
{/if}
