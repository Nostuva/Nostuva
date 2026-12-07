<script lang="ts">
  import type { CloudModel } from "$commands";
  import Field from "$lib/components/Places/ui/Field.svelte";
  import {
    checkModelId,
    isFree,
    modelsFor,
    priceLabel,
    toCloudModel,
    type ListedModel,
    type ModelInput,
  } from "./cloudModels";

  const SHOWN = 40;

  let {
    id,
    label,
    models,
    input,
    selectedId,
    sameAsMain,
    onpick,
  }: {
    id: string;
    label: string;
    models: ListedModel[];
    input: ModelInput | null;
    selectedId: string | null;
    sameAsMain?: string;
    onpick: (model: CloudModel | null) => void;
  } = $props();

  let query = $state("");
  let typedId = $state("");
  let typedError = $state("");

  const matches = $derived(modelsFor(models, input, query));

  function pick(model: ListedModel) {
    onpick(toCloudModel(model));
  }

  function useTyped() {
    if (!typedId.trim()) {
      typedError = "";
      return;
    }
    const check = checkModelId(models, typedId, input);
    if (!check.ok) {
      typedError = check.message;
      return;
    }
    typedError = "";
    typedId = "";
    onpick(check.model);
  }
</script>

<div class="mt-2 space-y-2">
  <Field
    id="{id}-search"
    type="search"
    label="Search {label}"
    placeholder="Search models"
    bind:value={query}
    autocomplete="off"
    spellcheck={false}
  />
  <div
    role="radiogroup"
    aria-label={label}
    class="max-h-80 space-y-0.5 overflow-y-auto overscroll-contain"
  >
    {#if sameAsMain !== undefined}
      {@render option(selectedId === null, "Same as main", sameAsMain, () =>
        onpick(null),
      )}
    {/if}
    {#each matches.slice(0, SHOWN) as model (model.id)}
      {@render option(
        selectedId === model.id,
        model.name,
        isFree(model) ? "Limited requests a day" : priceLabel(model),
        () => pick(model),
        isFree(model),
      )}
    {:else}
      <p class="nk-meta px-3 py-2">No model matches “{query}”.</p>
    {/each}
    {#if matches.length > SHOWN}
      <p class="nk-meta px-3 py-2">
        {matches.length - SHOWN} more. Search to narrow the list.
      </p>
    {/if}
  </div>
  <Field
    id="{id}-typed"
    mono
    label="Model ID"
    placeholder="Or enter any model ID, like google/gemma-4-31b-it:free"
    bind:value={typedId}
    onchange={useTyped}
    autocomplete="off"
    spellcheck={false}
    aria-invalid={typedError ? true : undefined}
    aria-describedby={typedError ? `${id}-typed-error` : undefined}
  />
  {#if typedError}
    <p id="{id}-typed-error" class="text-[0.8125rem] text-red-300" role="alert">
      {typedError}
    </p>
  {/if}
</div>

{#snippet option(
  selected: boolean,
  name: string,
  detail: string,
  onclick: () => void,
  free = false,
)}
  <button
    type="button"
    role="radio"
    aria-checked={selected}
    {onclick}
    class={[
      "flex min-h-11 w-full cursor-pointer items-center gap-3 rounded-(--nk-radius-inner) px-3 py-2 text-left transition-colors focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-(--nk-cyan)",
      selected ? "bg-white/10" : "hover:bg-white/5",
    ]}
  >
    <span
      class={[
        "size-2.5 shrink-0 rounded-full border-[1.5px]",
        selected ? "border-(--nk-cyan) bg-(--nk-cyan)" : "border-white/30",
      ]}
    ></span>
    <span class="min-w-0 flex-1">
      <span class="block truncate text-[0.875rem] text-white/90">{name}</span>
      <span class="nk-meta block truncate">{detail}</span>
    </span>
    {#if free}
      <span
        class="shrink-0 rounded-full bg-(--nk-cyan)/15 px-2 py-0.5 text-[0.6875rem] font-medium text-(--nk-cyan-soft)"
        >Free</span
      >
    {/if}
  </button>
{/snippet}
