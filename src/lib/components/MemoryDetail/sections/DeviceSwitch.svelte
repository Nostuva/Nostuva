<script lang="ts">
  import Switch from "$lib/components/Switch.svelte";

  const id = $props.id();
  let {
    label,
    note,
    checked,
    onchange,
    disabled,
  }: {
    label: string;
    note?: string;
    checked: boolean;
    onchange: () => void;
    disabled?: boolean;
  } = $props();
</script>

<div class="detail-row py-2.5">
  <div class="min-w-0">
    <div {id}>{label}</div>
    {#if note}<div id={id + "-note"} class="detail-note">{note}</div>{/if}
  </div>
  <Switch
    compact
    {checked}
    {onchange}
    {disabled}
    labelledby={id}
    describedby={note ? id + "-note" : undefined}
  />
</div>
