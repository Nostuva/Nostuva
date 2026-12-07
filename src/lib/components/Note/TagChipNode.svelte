<script lang="ts">
  import { editorMenuCopy } from "./menus/copy";

  interface Props {
    name: string;
    color: string | null;
  }

  let { name, color }: Props = $props();

  const style = $derived(
    color
      ? `background-color: ${color}1f; color: ${color}; border-color: ${color}40;`
      : undefined,
  );
</script>

<span
  class="note-chip tag-chip"
  {style}
  role="img"
  aria-label={editorMenuCopy.tagChipLabel(name)}>#{name}</span
>
