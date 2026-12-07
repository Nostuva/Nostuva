<script lang="ts">
  import DatePicker, {
    type PopoverAnchor,
  } from "$lib/components/DatePicker.svelte";
  import { editorMenuCopy } from "./menus/copy";
  import type { DatePickRequest } from "./menus/types";

  interface Props {
    request: DatePickRequest | null;
    onClose: () => void;
  }

  let { request, onClose }: Props = $props();

  let shownRequest = $state<DatePickRequest | null>(null);
  let settled = false;

  const anchor = $derived.by((): PopoverAnchor | null => {
    const rect = shownRequest?.anchorRect;
    return rect ? { getBoundingClientRect: () => rect } : null;
  });

  $effect(() => {
    if (!request) return;
    if (document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
    shownRequest = request;
    settled = false;
  });

  function select(isoDate: string) {
    const current = request;
    settled = true;
    onClose();
    current?.onSelect(isoDate);
  }

  function cancel() {
    if (settled) return;
    const current = request;
    settled = true;
    onClose();
    current?.onCancel();
  }
</script>

<DatePicker
  open={request !== null}
  title={editorMenuCopy.date.pickerHeading}
  value={shownRequest?.selected ?? null}
  {anchor}
  onSelect={select}
  onClose={cancel}
/>
