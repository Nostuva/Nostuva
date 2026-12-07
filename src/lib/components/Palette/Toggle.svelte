<script lang="ts">
  let { on }: { on: boolean } = $props();
</script>

<span class="toggle" data-on={on} aria-hidden="true">
  <span class="knob"></span>
</span>

<style>
  .toggle {
    position: relative;
    display: inline-block;
    width: 36px;
    height: 20px;
    flex: none;
    border-radius: 10px;
    background: rgb(255 255 255 / 0.14);
    transition: background-color 160ms;
  }

  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 9999px;
    background: rgb(255 255 255 / 0.8);
    transition: transform 160ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .toggle[data-on="true"] {
    background: var(--nk-cyan);
  }

  .toggle[data-on="true"] .knob {
    background: #07131a;
    transform: translateX(16px);
  }

  @media (prefers-reduced-motion: reduce) {
    .toggle,
    .knob {
      transition-duration: 1ms;
    }
  }
</style>
