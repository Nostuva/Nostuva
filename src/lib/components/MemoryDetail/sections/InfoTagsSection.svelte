<script lang="ts">
  import { invalidate } from "$app/navigation";
  import { tick } from "svelte";
  import TagAddField from "$lib/components/Note/TagAddField.svelte";
  import { longPress } from "$lib/attachments/longPress";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { memoryStore } from "$lib/memoryStore";
  import { cutTagName } from "$lib/components/Note/menus/tagRow";
  import { tagKey } from "$lib/utils/tagName";
  import { automaticTagKeys, type AutoTag } from "$lib/db/tags";

  let {
    memoryId,
    tags,
    autoTags,
  }: {
    memoryId: string;
    tags: string[];
    autoTags: AutoTag[];
  } = $props();

  const store = memoryStore();
  let adding = $state(false);
  let expanded = $state(false);
  let removal = $state<string>();
  let removeButton = $state<HTMLButtonElement>();
  let previous: HTMLElement | undefined;
  let saving = $state(false);
  let failure = $state("");
  const automatic = $derived(automaticTagKeys(autoTags));
  useLayer(
    "menu",
    () => adding || !!removal,
    () => closeTagControls(),
  );

  function closeTagControls() {
    if (removal) previous?.focus();
    adding = false;
    removal = undefined;
  }

  async function askToRemove(name: string, trigger: HTMLElement) {
    previous = trigger;
    removal = name;
    await tick();
    removeButton?.focus();
  }

  async function changeTag(name: string, remove = false) {
    if (saving) return;
    saving = true;
    failure = "";
    try {
      if (remove) await store.tags.detach(memoryId, [name]);
      else await store.tags.attach(memoryId, [name]);
      await Promise.all([
        store.refresh(memoryId),
        store.sealed ? Promise.resolve() : invalidate("memories:list"),
      ]);
      removal = undefined;
    } catch {
      failure = "Couldn't update tags. Try again.";
    } finally {
      saving = false;
    }
  }
</script>

<div class="flex flex-wrap items-center gap-x-3.5 gap-y-0.5">
  {#each expanded ? tags : tags.slice(0, 8) as name (tagKey(name))}
    {@const isAuto = automatic.has(tagKey(name))}
    <button
      type="button"
      class="tag group"
      class:automatic={isAuto}
      title={isAuto ? `${name} · Added by analysis` : name}
      aria-label={`Remove ${isAuto ? "automatic " : ""}tag ${name}`}
      aria-expanded={removal === name}
      disabled={saving}
      {@attach longPress({
        onLongPress: event => {
          const button = (event.target as HTMLElement).closest("button");
          if (button) void askToRemove(name, button);
        },
      })}
      onclick={event => askToRemove(name, event.currentTarget)}
      oncontextmenu={event => {
        event.preventDefault();
        void askToRemove(name, event.currentTarget);
      }}><span class="dot"></span><span>{cutTagName(name)}</span></button
    >
  {/each}
  {#if tags.length > 8}
    <button
      type="button"
      class="detail-link text-white/60"
      onclick={() => (expanded = !expanded)}
      >{expanded ? "Show less" : `+${tags.length - 8} more`}</button
    >
  {/if}
  {#if adding}
    <TagAddField
      onNote={tags}
      onAdd={name => void changeTag(name)}
      onClose={() => (adding = false)}
    />
  {:else}
    <button
      type="button"
      class="min-h-7 rounded-full border border-(--nk-cyan)/35 px-2.5 text-[13px] text-(--nk-cyan) pointer-coarse:min-h-11"
      aria-label="Add a tag"
      disabled={saving}
      onclick={() => (adding = true)}>#</button
    >
  {/if}
</div>
{#if removal}
  <div class="flex flex-wrap items-center gap-3 text-[13px]">
    <button
      type="button"
      class="detail-danger"
      bind:this={removeButton}
      disabled={saving}
      onclick={() => removal && changeTag(removal, true)}
      >Remove #{removal}</button
    >
    <button type="button" class="detail-link" onclick={closeTagControls}
      >Cancel</button
    >
  </div>
{/if}
{#if failure}<p class="detail-note text-red-300" role="alert">{failure}</p>{/if}

<style>
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-height: 36px;
    font-size: 13px;
  }
  .tag.automatic {
    color: rgb(255 255 255 / 0.62);
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--nk-cyan);
  }
  .automatic .dot {
    background: transparent;
    box-shadow: inset 0 0 0 1.5px rgb(127 208 240 / 0.7);
  }
  @media (pointer: coarse) {
    .tag {
      min-height: 44px;
    }
  }
</style>
