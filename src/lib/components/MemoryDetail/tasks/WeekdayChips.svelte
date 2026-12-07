<script lang="ts">
  interface Props {
    /** ISO weekdays, 1 = Monday … 7 = Sunday. */
    selected: number[];
    onToggle: (weekday: number) => void;
  }

  let { selected, onToggle }: Props = $props();

  const labels = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"];
</script>

<div class="flex flex-wrap justify-between gap-1">
  {#each labels as label, i (label)}
    {@const weekday = i + 1}
    <button
      type="button"
      class="weekday-chip"
      class:weekday-chip--on={selected.includes(weekday)}
      onclick={() => onToggle(weekday)}
    >
      {label}
    </button>
  {/each}
</div>

<style>
  .weekday-chip {
    width: 2.75rem;
    height: 2.75rem;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.1);
    background: rgba(255, 255, 255, 0.03);
    font-size: 0.6rem;
    letter-spacing: 0.05em;
    color: rgba(255, 255, 255, 0.55);
    transition:
      background 150ms,
      border-color 150ms,
      color 150ms;
  }

  .weekday-chip--on {
    background: rgba(255, 255, 255, 0.12);
    border-color: rgba(255, 255, 255, 0.35);
    color: rgba(255, 255, 255, 0.95);
  }
</style>
