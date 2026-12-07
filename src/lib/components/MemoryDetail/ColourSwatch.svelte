<script lang="ts">
  let {
    value,
    ring = false,
    size = 26,
  }: { value: string | null; ring?: boolean; size?: number } = $props();
</script>

<span
  class="swatch"
  class:ring
  class:none={value === null}
  style:width="{size}px"
  style:height="{size}px"
  style:--colour={value ?? "transparent"}
></span>

<style>
  .swatch {
    display: block;
    box-sizing: border-box;
    border: 1px solid rgb(255 255 255 / 0.3);
    border-radius: 9999px;
    background: var(--colour);
    box-shadow: 0 0 0 1px rgb(255 255 255 / 0.28);
  }

  .ring {
    border: 4px solid var(--colour);
    background: transparent;
  }

  .none {
    background: linear-gradient(
      135deg,
      transparent calc(50% - 1px),
      rgb(255 255 255 / 0.55) calc(50% - 1px) calc(50% + 1px),
      transparent calc(50% + 1px)
    );
  }
</style>
