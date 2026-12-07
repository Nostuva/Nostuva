<script lang="ts">
  import { onMount } from "svelte";
  import { watchDay } from "./menus/dayClock";
  import { editorMenuCopy } from "./menus/copy";
  import { formatChipDate, formatRelativeChipDate } from "./menus/dates";

  interface Props {
    date: string;
    onActivate: (anchor: HTMLElement) => void;
  }

  let { date, onActivate }: Props = $props();

  let now = $state(new Date());
  onMount(() =>
    watchDay(value => {
      now = value;
    }),
  );

  const fullLabel = $derived(formatChipDate(date));
  const label = $derived(formatRelativeChipDate(date, now));
</script>

<button
  type="button"
  class="note-chip date-chip"
  aria-label={editorMenuCopy.dateChipLabel(fullLabel)}
  onclick={event => onActivate(event.currentTarget)}
>
  {label}
</button>
