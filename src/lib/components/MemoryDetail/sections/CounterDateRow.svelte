<script lang="ts">
  import DatePicker from "$lib/components/DatePicker.svelte";
  import { detailDate } from "./infoMetadata";

  let {
    label,
    value,
    min = null,
    max = null,
    disabled,
    onchange,
  }: {
    label: string;
    value: string;
    min?: string | null;
    max?: string | null;
    disabled: boolean;
    onchange: (value: string) => void;
  } = $props();

  let open = $state(false);
  let trigger = $state<HTMLButtonElement | null>(null);

  const display = $derived(value ? detailDate(value) : "Set date");
</script>

<div class="detail-row">
  <button
    bind:this={trigger}
    type="button"
    {disabled}
    aria-haspopup="dialog"
    aria-expanded={open}
    onclick={() => (open = !open)}
  >
    <span>{label}</span>
    <span class="value-control">
      <span class="value" class:empty={!value}>{display}</span>
      <span aria-hidden="true" class="chevron">›</span>
    </span>
  </button>
</div>

<DatePicker
  {open}
  title={label}
  value={value || null}
  {min}
  {max}
  anchor={trigger}
  onSelect={onchange}
  onClose={() => (open = false)}
/>

<style>
  button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    width: 100%;
    min-height: 2.6875rem;
    color: rgb(255 255 255 / 0.5);
    text-align: left;
    cursor: pointer;
  }
  .value-control {
    display: flex;
    align-items: center;
    gap: 0.375rem;
  }
  .value {
    color: rgb(255 255 255 / 0.9);
  }
</style>
