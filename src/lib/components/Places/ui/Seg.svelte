<script lang="ts">
  import { choiceById } from "$lib/settings/registry";
  import SegmentedControl from "./SegmentedControl.svelte";

  let {
    id,
    label,
    disabled = false,
  }: { id: string; label: string; disabled?: boolean } = $props();
  const setting = $derived(choiceById(id));
</script>

<SegmentedControl
  {label}
  settingId={id}
  options={setting.options ?? []}
  value={setting.get()}
  onchange={setting.set}
  {disabled}
/>
