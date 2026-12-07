<script lang="ts">
  import { onMount, tick } from "svelte";
  import { invalidate } from "$app/navigation";
  import { updateSpaceMeta, type Space } from "$lib/db";

  let { space, id, ondone }: { space: Space; id: string; ondone: () => void } =
    $props();

  let name = $state("");
  let input: HTMLInputElement;
  let failure = $state("");
  let pending: Promise<unknown> = Promise.resolve();

  onMount(async () => {
    name = space.name ?? "";
    await tick();
    input?.focus({ preventScroll: true });
    input?.select();
  });

  function saveName() {
    const value = name;
    pending = pending
      .catch(() => {})
      .then(async () => {
        try {
          await updateSpaceMeta(space.id, value);
          failure = "";
          await invalidate("spaces:list");
        } catch (error) {
          failure = String(error);
          throw error;
        }
      });
    return pending;
  }

  async function done() {
    try {
      await saveName();
      ondone();
    } catch {}
  }
</script>

<form
  {id}
  class="w-full"
  onsubmit={event => {
    event.preventDefault();
    void done();
  }}
>
  <input
    bind:this={input}
    bind:value={name}
    class="title-input"
    placeholder="Name this space"
    aria-label="Space name"
    onblur={() => {
      void saveName().catch(() => {});
    }}
  />
  {#if failure}<p role="alert" class="nk-meta text-red-300">{failure}</p>{/if}
</form>

<style>
  .title-input {
    width: 100%;
    margin: 0;
    padding: 0;
    border: 0;
    border-bottom: 1px solid rgb(127 208 240 / 0.5);
    background: transparent;
    color: inherit;
    font-family: var(--font-serif);
    font-size: 1.9rem;
    font-weight: 500;
    line-height: 1.2;
    outline: none;
    text-shadow:
      0 0 14px rgb(9 9 11 / 0.9),
      0 0 3px rgb(9 9 11 / 0.8);
  }

  .title-input::placeholder {
    color: rgb(255 255 255 / 0.6);
  }
</style>
