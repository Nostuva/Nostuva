<script lang="ts">
  import type { YearPill } from "./timeline";

  let { pill }: { pill: YearPill } = $props();
</script>

<li class="slot {pill.state}" aria-label="Year {pill.year}">
  <span class="pill tabular-nums" aria-hidden="true">{pill.year}</span>
</li>

<style>
  .slot {
    flex: none;
    align-self: flex-end;
    width: var(--pill-width);
    list-style: none;
    text-align: center;
  }

  .pill {
    font-size: calc(0.7rem * var(--grow));
    font-weight: 600;
    letter-spacing: 0.14em;
    color: var(--cream);
  }

  .past .pill {
    color: var(--cream-past);
  }
</style>
