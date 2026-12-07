<script lang="ts">
  import Screenshot from "../links/shared/Screenshot.svelte";
  import { captureState, captureSectionVisible } from "$lib/links/captureState";
  import type { LinkMemory } from "$lib/types/links";

  let {
    link,
    busy = false,
    saving = false,
    hasEdits = false,
    failure,
    onCapture,
    sourceFor,
    captureSupported = true,
  }: {
    link: LinkMemory;
    busy?: boolean;
    saving?: boolean;
    hasEdits?: boolean;
    failure?: string;
    onCapture: () => void;
    sourceFor: (contentHash: string) => string | undefined;
    captureSupported?: boolean;
  } = $props();

  const state = $derived(captureState(link, captureSupported));
  const screenshots = $derived(
    ["desktop", "phone"].flatMap(role =>
      link.details.screenshots.filter(image => image.role === role),
    ),
  );
</script>

{#if captureSectionVisible(link, captureSupported)}
  <section
    aria-label="Page capture"
    data-link-capture={state.kind}
    class="captures"
  >
    <header>
      <h3>Captures</h3>
      {#if state.action}
        <button
          type="button"
          onclick={onCapture}
          disabled={busy || saving || hasEdits}
          class="min-h-11 rounded-full border border-white/20 px-4 py-2 text-xs text-white/90 disabled:opacity-50"
        >
          {busy
            ? "Requesting capture…"
            : saving
              ? "Saving changes…"
              : state.action}
        </button>
      {/if}
    </header>
    <div aria-live="polite" class="sub">
      {#if state.detailsMessage}<p>{state.detailsMessage}</p>{/if}
      {#if state.message}<p>{state.message}</p>{/if}
      {#if hasEdits}<p>Save your changes before capturing.</p>{/if}
    </div>
    {#if failure}<p role="alert">{failure}</p>{/if}
    {#if screenshots.length > 0}
      <div class="table" data-replacing={state.kind === "replacing"}>
        {#each screenshots as image (image.role)}
          {@const source = sourceFor(image.contentHash)}
          <figure class={image.role === "phone" ? "phone" : "window"}>
            {#if image.role === "desktop"}
              <div class="chrome" aria-hidden="true">
                <i></i><i></i><i></i><span>Desktop screenshot</span>
              </div>
            {/if}
            {#if source}
              {#key source}<Screenshot
                  src={source}
                  kind={image.role}
                  label={link.title ?? "saved page"}
                />{/key}
            {:else}<p class="p-4 text-sm text-white/70">
                This screenshot is not available on this device yet.
              </p>{/if}
          </figure>
        {/each}
        {#if state.kind === "replacing"}<div
            class="progress"
            aria-hidden="true"
          >
            <i></i>
          </div>{/if}
      </div>
      <p class="sub">
        As the page looked when it was captured. Phone 390 × 844, desktop 1440 ×
        900.
      </p>
    {:else if state.kind === "pending"}
      <div class="table" aria-hidden="true">
        <div class="window skeleton" style="aspect-ratio:1440/940"></div>
        <div class="phone skeleton" style="aspect-ratio:390/844"></div>
      </div>
    {/if}
  </section>
{/if}

<style>
  .captures {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 0 16px;
  }

  @container (min-width: 760px) {
    .captures {
      padding: 0 32px;
    }
  }

  .captures > header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  h3 {
    font-family: var(--font-sans);
    font-size: 0.6875rem;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: rgb(255 255 255 / 0.55);
  }

  .table {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 14px;
    align-items: center;
    padding: 18px 14px 20px;
    background:
      radial-gradient(90% 80% at 50% 0%, rgb(255 255 255 / 0.05), transparent),
      var(--nk-surface);
    border: 1px solid var(--nk-hairline);
    border-radius: 16px;
  }

  .window {
    width: 100%;
    margin: 0;
    overflow: hidden;
    background: #101820;
    border: 1px solid rgb(160 205 235 / 0.22);
    border-radius: 10px;
    box-shadow: 0 24px 40px -24px rgb(0 0 0 / 0.9);
  }

  .chrome {
    display: flex;
    gap: 5px;
    align-items: center;
    height: 22px;
    padding: 0 10px;
    background: rgb(255 255 255 / 0.06);
  }

  .chrome i {
    width: 7px;
    height: 7px;
    background: rgb(255 255 255 / 0.22);
    border-radius: 50%;
  }

  .chrome span {
    margin-left: 10px;
    font-size: 0.625rem;
    color: rgb(255 255 255 / 0.4);
  }

  .window :global(.shot) {
    border-radius: 0;
  }

  .phone {
    width: 62%;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    background: #101820;
    border: 5px solid #1b2531;
    border-radius: 26px;
    box-shadow:
      0 24px 40px -20px rgb(0 0 0 / 0.95),
      0 0 0 1px rgb(160 205 235 / 0.2);
  }

  .phone :global(.shot) {
    border-radius: 0;
  }

  @container (min-width: 760px) {
    .table {
      display: block;
      padding: 28px 28px 56px 28px;
    }

    .window {
      width: 78%;
    }

    .phone {
      position: absolute;
      right: 7%;
      bottom: -26px;
      width: 24%;
    }
  }

  .table[data-replacing="true"] .window,
  .table[data-replacing="true"] .phone {
    opacity: 0.45;
  }

  .progress {
    position: absolute;
    right: 18px;
    bottom: 0;
    left: 18px;
    height: 2px;
    overflow: hidden;
    background: rgb(255 255 255 / 0.08);
  }

  .progress i {
    display: block;
    width: 30%;
    height: 100%;
    background: var(--nk-cyan);
    animation: slide 1.4s ease-in-out infinite;
  }

  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }

  .sub {
    font-size: var(--nk-text-meta);
    line-height: 1.45;
    color: rgb(255 255 255 / 0.5);
  }

  .skeleton {
    background: rgb(255 255 255 / 0.04);
  }
  @media (prefers-reduced-motion: reduce) {
    .progress i {
      animation: none;
    }
  }
</style>
