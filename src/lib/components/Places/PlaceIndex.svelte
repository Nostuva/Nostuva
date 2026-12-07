<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { Icon } from "$components";
  import { chevronRight } from "$icons";
  import { appStatus } from "$runes";
  import { jumpToSetting } from "$lib/settings/jump";
  import { PLACES, placeById, type PlaceId } from "$lib/settings/places";
  import { settingHref } from "$lib/settings/catalog";
  import { matchSettings, type SettingEntry } from "$lib/settings/registry";
  import Field from "./ui/Field.svelte";
  import LibraryLink from "./LibraryLink.svelte";
  import PlaceGlance from "./PlaceGlance.svelte";
  import { rovingFocus } from "./rovingFocus";
  import { placeFocus } from "./placeFocus.svelte";

  let { current }: { current: PlaceId | null } = $props();

  let query = $state("");
  let results = $state<HTMLElement>();

  const matches = $derived(matchSettings(query));
  const searching = $derived(query.trim().length > 0);

  async function jump(entry: SettingEntry) {
    query = "";
    const destination = settingHref(entry);
    const samePlace =
      new URL(destination, page.url.href).pathname === page.url.pathname;
    await goto(destination, { reset: false, replace: samePlace });
    jumpToSetting(entry.anchor);
  }

  function focusFirstMatch(event: KeyboardEvent) {
    if (event.key === "ArrowDown") {
      const first = results?.querySelector<HTMLElement>("button");
      if (!first) return;
      event.preventDefault();
      first.focus();
    } else if (event.key === "Escape" && searching) {
      event.preventDefault();
      query = "";
    }
  }
</script>

<div class="place-index">
  <header class="mb-4">
    <LibraryLink class="mb-2" />
    <h1 class="nk-title text-[1.75rem]">Settings</h1>
  </header>

  <div class="mb-4">
    <Field
      type="search"
      label="Find a setting"
      placeholder="Find a setting"
      bind:value={query}
      onkeydown={focusFirstMatch}
      autocomplete="off"
      spellcheck={false}
    />
    {#if searching}
      <ul
        bind:this={results}
        aria-label="Matching settings"
        {@attach rovingFocus}
        class="mt-2 divide-y divide-white/6"
      >
        {#each matches as entry (entry.id)}
          <li>
            <button
              type="button"
              onclick={() => jump(entry)}
              class="flex min-h-11 w-full cursor-pointer items-baseline justify-between gap-3 rounded-(--nk-radius-inner) px-2 py-2 text-left transition-colors hover:bg-white/5 focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-(--nk-cyan)"
            >
              <span class="text-[0.9rem] text-white/90">{entry.label}</span>
              <span class="nk-meta shrink-0"
                >{placeById(entry.place).label}</span
              >
            </button>
          </li>
        {:else}
          <li class="nk-body px-2 py-3" role="status">Nothing matches.</li>
        {/each}
      </ul>
    {/if}
  </div>

  {#if !searching}
    <nav
      aria-label="Places"
      onpointerleave={() => placeFocus.clear()}
      {@attach rovingFocus}
      class="flex flex-col gap-1.5"
    >
      {#each PLACES as place (place.id)}
        {@const line = appStatus.placeLines[place.id]}
        {@const active = current === place.id}
        <a
          href={place.href}
          data-sveltekit-reset="false"
          aria-current={active ? "page" : undefined}
          onpointerenter={event => {
            if (event.pointerType !== "touch") placeFocus.rest(place.id);
          }}
          onpointerleave={event => {
            if (event.pointerType === "touch") placeFocus.clear();
            else placeFocus.release();
          }}
          onpointerdown={event => {
            if (event.pointerType === "touch") placeFocus.hold(place.id);
            else placeFocus.press(place.id);
          }}
          onpointerup={() => placeFocus.release()}
          onpointercancel={() => placeFocus.clear()}
          onfocus={event => {
            if (event.currentTarget.matches(":focus-visible"))
              placeFocus.hovered = place.id;
          }}
          onblur={() => (placeFocus.hovered = null)}
          class={[
            "group flex min-h-14 items-center gap-3 rounded-(--nk-radius-card) px-3 py-2.5 transition-colors focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-(--nk-cyan)",
            active ? "bg-white/8" : "hover:bg-white/5",
          ]}
        >
          <span class="min-w-0 flex-1">
            <span
              class={[
                "nk-title block text-[1.05rem]",
                active && "text-(--nk-cyan-soft)",
              ]}>{place.label}</span
            >
            <span
              class="mt-0.5 flex items-center gap-2 text-[0.8125rem] text-white/60"
            >
              {#if line.attention}
                <i
                  class="size-1.5 shrink-0 rounded-full bg-(--nk-cyan)"
                  aria-hidden="true"
                ></i>
              {/if}
              <span class="truncate">{line.text}</span>
            </span>
          </span>
          <PlaceGlance id={place.id} />
          <Icon
            icon={chevronRight}
            class="size-4 text-white/30 transition-colors group-hover:text-white/60"
          />
        </a>
      {/each}
    </nav>
  {/if}
</div>
