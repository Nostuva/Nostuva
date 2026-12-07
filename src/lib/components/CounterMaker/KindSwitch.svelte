<script lang="ts">
  import type { CounterKind } from "$lib/types/counters";
  import { KIND_CHOICES } from "./model";

  interface Props {
    kind: CounterKind;
    onchange: (kind: CounterKind) => void;
    onpointerpick?: () => void;
  }

  let { kind, onchange, onpointerpick }: Props = $props();

  const index = $derived(
    KIND_CHOICES.findIndex(choice => choice.kind === kind),
  );

  function stepFromKey(event: KeyboardEvent) {
    const step =
      event.key === "ArrowRight" || event.key === "ArrowDown"
        ? 1
        : event.key === "ArrowLeft" || event.key === "ArrowUp"
          ? -1
          : 0;
    if (step === 0) return;
    event.preventDefault();
    const next =
      KIND_CHOICES[(index + step + KIND_CHOICES.length) % KIND_CHOICES.length];
    onchange(next.kind);
    const group = (event.currentTarget as HTMLElement).parentElement;
    queueMicrotask(() =>
      group?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus(),
    );
  }
</script>

<div
  class="switch"
  role="radiogroup"
  aria-label="Kind of counter"
  style:--index={index}
>
  <span class="thumb" aria-hidden="true"></span>
  {#each KIND_CHOICES as choice (choice.kind)}
    {@const chosen = kind === choice.kind}
    <button
      type="button"
      role="radio"
      aria-checked={chosen}
      tabindex={chosen ? 0 : -1}
      class:chosen
      onclick={event => {
        onchange(choice.kind);
        if (event.detail > 0) onpointerpick?.();
      }}
      onkeydown={stepFromKey}
    >
      {choice.label}
    </button>
  {/each}
</div>

<style>
  .switch {
    position: relative;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 2px;
    padding: 2px;
    border-radius: var(--nk-radius-inner);
    background: rgb(255 255 255 / 0.06);
  }

  .thumb {
    position: absolute;
    top: 2px;
    bottom: 2px;
    left: 2px;
    width: calc((100% - 8px) / 3);
    border-radius: 5px;
    background: rgb(255 255 255 / 0.14);
    transform: translateX(calc(var(--index) * (100% + 2px)));
    transition: transform 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  button {
    position: relative;
    min-height: 2.75rem;
    padding: 0 0.25rem;
    border-radius: 5px;
    font-size: 0.8125rem;
    color: rgb(255 255 255 / 0.62);
    cursor: pointer;
    transition: color 150ms;
  }

  button:hover {
    color: rgb(255 255 255 / 0.85);
  }

  button.chosen {
    color: #fff;
  }

  button:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .thumb,
    button {
      transition: none;
    }
  }
</style>
