<script lang="ts">
  import CounterMaker from "$lib/components/CounterMaker/CounterMaker.svelte";
  import { createCounter } from "$lib/db/counters";
</script>

<CounterMaker create={createCounter} />
