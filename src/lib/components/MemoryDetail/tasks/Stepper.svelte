<script lang="ts">
  interface Props {
    value: number;
    min?: number;
    max?: number;
    onChange: (value: number) => void;
    format?: (value: number) => string;
  }

  let { value, min = 1, max = 999, onChange, format }: Props = $props();

  function step(delta: number) {
    onChange(Math.min(max, Math.max(min, value + delta)));
  }
</script>

<div class="stepper">
  <button
    type="button"
    class="stepper-btn"
    onclick={() => step(-1)}
    disabled={value <= min}
    aria-label="Decrease"
  >
    ‹
  </button>
  <span class="stepper-value">{format ? format(value) : value}</span>
  <button
    type="button"
    class="stepper-btn"
    onclick={() => step(1)}
    disabled={value >= max}
    aria-label="Increase"
  >
    ›
  </button>
</div>

<style>
  .stepper {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.25rem;
    border: 1px solid rgba(255, 255, 255, 0.1);
    border-radius: 0.75rem;
    background: rgba(255, 255, 255, 0.03);
    padding: 0.35rem 0.5rem;
  }

  .stepper-btn {
    position: relative;
    width: 1.75rem;
    height: 1.75rem;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 1.1rem;
    color: rgba(255, 255, 255, 0.55);
    border-radius: 0.5rem;
    transition:
      background 150ms,
      color 150ms;
  }

  .stepper-btn::after {
    content: "";
    position: absolute;
    inset: -0.6rem;
  }

  .stepper-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.06);
    color: rgba(255, 255, 255, 0.9);
  }

  .stepper-btn:disabled {
    opacity: 0.3;
  }

  .stepper-value {
    flex: 1;
    text-align: center;
    font-size: 0.95rem;
    color: rgba(255, 255, 255, 0.9);
  }
</style>
