<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { Icon, Switch, UseMobileDataButton } from "$components";
  import { check, close } from "$icons";
  import { processPendingEnrichments } from "$commands";
  import { modelDownloads, networkStore, notice } from "$runes";
  import { errorDetails } from "$lib/utils";
  import Place from "$lib/components/Places/Place.svelte";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Field from "$lib/components/Places/ui/Field.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import Row from "$lib/components/Places/ui/Row.svelte";
  import Seg from "$lib/components/Places/ui/Seg.svelte";
  import { analysisAvailability } from "$lib/settings/analysisAvailability.svelte";
  import { analysisStats } from "$lib/settings/analysisStats.svelte";
  import { producerSettingId, SETTING_IDS } from "$lib/settings/catalog";
  import { enrichmentSettings } from "$lib/settings/enrichmentSettings.svelte";
  import { modelStatusText, progressPercent } from "$lib/settings/modelStatus";
  import { PRODUCERS } from "$lib/settings/options";
  import CloudModelPicker from "$lib/settings/CloudModelPicker.svelte";
  import { inputName, isFree, priceLabel } from "$lib/settings/cloudModels";
  import { CLOUD_KIND_ROWS, type CloudKindRow } from "$lib/settings/cloudKinds";
  import {
    costLabel,
    estimateCost,
    type LibraryKind,
  } from "$lib/settings/cloudOffer";
  import {
    analyseExistingLibrary,
    cloudLibraryOffer,
    stopLibraryAnalysis,
  } from "$commands";
  import { cloudModelList as models } from "$lib/settings/cloudModelList.svelte";
  import type { CloudKind, EnrichmentSettings } from "$commands";
  import { toggleById } from "$lib/settings/registry";
  import SavedMark from "$lib/settings/SavedMark.svelte";
  import {
    previewProducerRow,
    previewReading,
    type ProducerId,
  } from "$lib/components/Places/fx/signals.svelte";

  const analyzeOnImport = toggleById(SETTING_IDS.analyzeOnImport);
  const dataCollection = toggleById(SETTING_IDS.cloudDataCollection);
  const pdfOcr = toggleById(SETTING_IDS.cloudPdfOcr);
  const cloud = $derived(enrichmentSettings.value.cloud_ai);

  type Picking = "main" | CloudKind;
  let picking = $state<Picking | null>(null);
  void enrichmentSettings.reload();

  $effect(() => {
    const stop = listen("enrichment:cloud-paused", () => {
      void enrichmentSettings.reload();
    });
    return () => void stop.then(unlisten => unlisten());
  });

  $effect(() => {
    if (picking || CLOUD_KIND_ROWS.some(row => cloud[row.kind].enabled))
      void models.load();
  });

  function listed(id: string | null | undefined) {
    return id ? models.list?.find(model => model.id === id) : undefined;
  }

  function listedName(id: string | null | undefined) {
    return listed(id)?.name ?? id;
  }

  function freeModel(id: string | null | undefined) {
    if (!id) return false;
    const model = listed(id);
    return model ? isFree(model) : id.endsWith(":free");
  }

  const gone = (id: string | null | undefined) =>
    Boolean(id && models.list && !listed(id));

  const mainModelNote = $derived(
    gone(cloud.main_model?.id)
      ? `${cloud.main_model?.id} is no longer on OpenRouter's list. Choose another model.`
      : "Used by every kind set to “Same as main”.",
  );
  function rowProblem(row: CloudKindRow) {
    const model = cloud[row.kind].model ?? cloud.main_model;
    if (!model)
      return `Choose a main model, or a model for ${row.title.toLowerCase()}, that reads ${inputName(row.input)}.`;
    if (gone(model.id))
      return `${model.id} is no longer on OpenRouter's list. Choose another model.`;
    if (!model.inputs.includes(row.input))
      return `Needs a model that reads ${inputName(row.input)}. ${listedName(model.id)} doesn't.`;
    return null;
  }

  function setCloud(
    id: string,
    patch: Partial<EnrichmentSettings["cloud_ai"]>,
  ) {
    picking = null;
    const settings = enrichmentSettings.value;
    return enrichmentSettings.change(id, {
      ...settings,
      cloud_ai: { ...settings.cloud_ai, ...patch },
    });
  }

  function modelName(id: string | null, which: Picking) {
    if (id) return listedName(id);
    if (which === "main") return "No model chosen";
    const main = cloud.main_model;
    return main ? `Same as main · ${listedName(main.id)}` : "Same as main";
  }

  function togglePicker(which: Picking) {
    picking = picking === which ? null : which;
  }

  let offer = $state<LibraryKind[]>([]);
  let offerBusy = $state(false);
  const offered = $derived(offer.filter(kind => kind.existing > 0));
  const stillAnalysing = $derived(
    offer.reduce((sum, kind) => sum + kind.analysing, 0),
  );
  const offerCost = $derived(
    costLabel(models.list ? estimateCost(offer, cloud, models.list) : null),
  );

  let offerRequest = 0;
  async function loadOffer() {
    const request = ++offerRequest;
    try {
      const next = await cloudLibraryOffer();
      if (request === offerRequest) offer = next;
    } catch {
      if (request === offerRequest) offer = [];
    }
  }

  $effect(() => {
    void enrichmentSettings.version;
    void loadOffer();
  });

  $effect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stop = listen("enrichment:progress", () => {
      // A timed pause ends without an event; finished work means it has.
      if (enrichmentSettings.cloudPause) void enrichmentSettings.reload();
      clearTimeout(timer);
      timer = setTimeout(loadOffer, 800);
    });
    return () => {
      clearTimeout(timer);
      void stop.then(unlisten => unlisten());
    };
  });

  function countLabel(kind: LibraryKind) {
    const row = CLOUD_KIND_ROWS.find(candidate => candidate.kind === kind.kind);
    return `${row?.title ?? kind.kind}: ${kind.existing}`;
  }

  async function changeLibrary(accept: boolean) {
    offerBusy = true;
    try {
      if (accept) await analyseExistingLibrary(offered.map(kind => kind.kind));
      else await stopLibraryAnalysis();
      await loadOffer();
    } catch (error) {
      notice.error(
        accept ? "Couldn't start the analysis" : "Couldn't stop the analysis",
        errorDetails(error),
      );
    } finally {
      offerBusy = false;
    }
  }

  let apiKeyDraft = $state("");
  let isProcessing = $state(false);
  void analysisAvailability.load();

  const stats = $derived(analysisStats.value);
  const waiting = $derived(networkStore.isWaiting("modelDownload"));
  const downloading = $derived(modelDownloads.isDownloading);
  const filesNeeded = $derived(modelDownloads.missingFiles);
  const progress = $derived(modelDownloads.progress);
  const percent = $derived(progressPercent(progress));
  const statusText = $derived(
    modelStatusText({
      waiting,
      downloading,
      progress,
      error: modelDownloads.error,
      filesNeeded,
    }),
  );
  const modelsTitle = $derived(
    filesNeeded > 0
      ? `${filesNeeded} model ${filesNeeded === 1 ? "file" : "files"} needed`
      : "Models ready",
  );

  async function commitApiKey() {
    const key = apiKeyDraft.trim();
    if (!key) return;
    await enrichmentSettings.change(
      SETTING_IDS.cloudKey,
      enrichmentSettings.value,
      key,
    );
    apiKeyDraft = "";
  }

  async function handleProcessPending() {
    isProcessing = true;
    try {
      const count = await processPendingEnrichments(20);
      notice.silent(
        `Finished ${count} ${count === 1 ? "analysis" : "analyses"}`,
      );
      await analysisStats.refresh();
    } catch (e) {
      notice.error("Couldn't finish the analyses", errorDetails(e));
    } finally {
      isProcessing = false;
    }
  }
</script>

<Place id="analysis">
  {#if !enrichmentSettings.loaded}
    <div class="flex items-center justify-center py-20">
      <div
        class="h-8 w-8 rounded-full border-2 border-(--nk-cyan) border-t-transparent motion-safe:animate-spin"
        role="status"
        aria-label="Loading"
      ></div>
    </div>
  {:else}
    <div
      id={SETTING_IDS.analysisStatus}
      class="scroll-mt-24 rounded-(--nk-radius-card)"
    >
      {#if !analysisStats.settled}
        <div class="mb-8 h-[8.25rem]" aria-hidden="true"></div>
      {:else if stats}
        <section
          aria-label="Analysis status"
          class="place-box mb-8 rounded-(--nk-radius-card) bg-white/[0.035] px-4 pt-3.5 pb-3 ring-1 ring-white/6"
        >
          <div class="flex items-center justify-between gap-3">
            <p class="flex items-baseline gap-2">
              <span
                class="font-serif text-[2rem] leading-none text-white/95 tabular-nums"
              >
                {stats.completed}
              </span>
              <span class="text-[0.8125rem] text-white/60"
                >of {stats.total} analyzed</span
              >
            </p>
            <Btn
              onclick={handleProcessPending}
              disabled={isProcessing ||
                stats.pending === 0 ||
                analysisAvailability.off}
            >
              {analysisAvailability.off
                ? "Off in dev builds"
                : isProcessing
                  ? "Working…"
                  : "Process pending"}
            </Btn>
          </div>
          <div
            class="mt-3 flex h-1.5 gap-[3px]"
            role="img"
            aria-label="{stats.completed} completed, {stats.running} running, {stats.pending} pending, {stats.failed} failed"
          >
            <i
              class="meter-seg bg-(--nk-cyan)"
              style:flex-grow={stats.completed}
            ></i>
            <i
              class="meter-seg bg-(--nk-cyan-soft)/60"
              style:flex-grow={stats.running}
            ></i>
            <i class="meter-seg bg-white/20" style:flex-grow={stats.pending}
            ></i>
            <i class="meter-seg bg-red-400" style:flex-grow={stats.failed}></i>
          </div>
          <dl class="mt-2.5 grid grid-cols-4 gap-1.5">
            {#each [["Completed", stats.completed, "bg-(--nk-cyan)"], ["Running", stats.running, "bg-(--nk-cyan-soft)/60"], ["Pending", stats.pending, "bg-white/20"], ["Failed", stats.failed, "bg-red-400"]] as [label, count, swatch] (label)}
              <div>
                <dt
                  class="flex items-center gap-1.5 text-[0.6875rem] text-white/60"
                >
                  <i
                    class={["size-1.5 rounded-full", swatch]}
                    aria-hidden="true"
                  ></i>
                  {label}
                </dt>
                <dd class="mt-px ml-3 text-[0.9rem] text-white/90 tabular-nums">
                  {count}
                </dd>
              </div>
            {/each}
          </dl>
        </section>
      {/if}
    </div>

    <Group id="on-device-analysis" title="On this device">
      {#each PRODUCERS as info (info.id)}
        {@const producer = toggleById(producerSettingId(info.id))}
        <Row
          id={producer.anchor}
          title={info.name}
          note={info.description}
          saved={producer.id}
          onpreview={on => previewProducerRow(info.id as ProducerId, on)}
        >
          {#snippet control({ labelledby, describedby })}
            <Switch
              checked={producer.get()}
              {labelledby}
              {describedby}
              onchange={() => producer.set(!producer.get())}
            />
          {/snippet}
        </Row>
      {/each}
    </Group>

    <Group title="When">
      <Row
        id={SETTING_IDS.analyzeOnImport}
        title="Analyze on import"
        note="Analyze memories as you add them."
        saved={SETTING_IDS.analyzeOnImport}
      >
        {#snippet control({ labelledby, describedby })}
          <Switch
            checked={analyzeOnImport.get()}
            {labelledby}
            {describedby}
            onchange={() => analyzeOnImport.set(!analyzeOnImport.get())}
          />
        {/snippet}
      </Row>

      <Row
        id={SETTING_IDS.concurrency}
        title="Analyses at once"
        saved={SETTING_IDS.concurrency}
        onpreview={previewReading}
        stack
      >
        {#snippet control()}
          <Seg id={SETTING_IDS.concurrency} label="Analyses at once" />
        {/snippet}
      </Row>
    </Group>

    <Group title="Models">
      <Row
        id={SETTING_IDS.onDeviceModels}
        title={modelsTitle}
        note="Downloaded once and kept on this device. Downloading sends nothing from your memories."
      >
        {#snippet control()}
          {#if waiting}
            <UseMobileDataButton kind="modelDownload" variant="solid" />
          {:else if downloading}
            <Btn onclick={() => modelDownloads.cancel()}>Cancel</Btn>
          {:else if filesNeeded > 0}
            <Btn kind="primary" onclick={() => modelDownloads.downloadModels()}>
              {modelDownloads.error ? "Retry" : "Download"}
            </Btn>
          {:else}
            <Btn onclick={() => modelDownloads.redownloadModels()}
              >Re-download</Btn
            >
          {/if}
        {/snippet}

        {#if statusText}
          <div
            class="mb-3 space-y-1.5"
            role="status"
            data-testid="model-download-status"
          >
            <p
              class={[
                "text-[0.8125rem]",
                modelDownloads.error ? "text-red-300" : "text-white/80",
              ]}
            >
              {statusText}
            </p>
            {#if downloading && percent !== null}
              <div
                class="h-1 overflow-hidden rounded-full bg-white/10"
                role="progressbar"
                aria-label="Model download"
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={percent}
              >
                <div
                  class="h-full origin-left rounded-full bg-(--nk-cyan) transition-transform duration-200 motion-reduce:transition-none"
                  style:transform="scaleX({percent / 100})"
                ></div>
              </div>
            {/if}
          </div>
        {/if}

        {#each modelDownloads.status as group (group.name)}
          <div class="mb-3 last:mb-0">
            <p class="nk-meta mb-1.5 font-mono">{group.name}</p>
            <ul class="space-y-1">
              {#each group.files as file (file.name)}
                <li class="flex items-center justify-between gap-3">
                  <span
                    class={[
                      "truncate font-mono text-[0.75rem]",
                      file.present ? "text-white/70" : "text-white/50",
                    ]}
                  >
                    {file.name}
                  </span>
                  <span
                    class="flex shrink-0 items-center gap-2 text-[0.75rem] text-white/50"
                  >
                    {#if file.size_bytes !== null}
                      <span class="tabular-nums">
                        {(file.size_bytes / 1_048_576).toFixed(1)} MB
                      </span>
                    {/if}
                    {#if file.present}
                      <Icon icon={check} class="size-3.5 text-(--nk-cyan)" />
                      <span class="sr-only">Downloaded</span>
                    {:else}
                      <Icon icon={close} class="size-3.5 text-white/40" />
                      <span class="sr-only">Missing</span>
                    {/if}
                  </span>
                </li>
              {/each}
            </ul>
          </div>
        {/each}
      </Row>
    </Group>

    <Group
      id="cloud-ai"
      title="Cloud AI"
      note="Tags and a short description from an OpenRouter model, on your own key and credits. A kind you turn on sends what its row says to OpenRouter and the model's provider, for what you save from then on. Privacy varies by provider."
    >
      {#if enrichmentSettings.cloudPause}
        <p
          class="mb-1 rounded-(--nk-radius-inner) bg-amber-300/10 px-3 py-2.5 text-[0.8125rem] leading-snug text-amber-200"
          role="status"
        >
          {enrichmentSettings.cloudPause}
        </p>
      {/if}

      <Row
        id={SETTING_IDS.cloudKey}
        title="OpenRouter API key"
        note="{enrichmentSettings.hasKey
          ? 'A key is saved. '
          : ''}Kept in this device's secure storage, sent only to OpenRouter."
        saved={SETTING_IDS.cloudKey}
        stack
      >
        {#snippet control()}
          <Field
            id="openrouter-key-input"
            type="password"
            mono
            label="OpenRouter API key"
            bind:value={apiKeyDraft}
            onchange={commitApiKey}
            placeholder={enrichmentSettings.hasKey
              ? "Key saved. Enter a new one to replace it"
              : "sk-or-v1-..."}
            autocomplete="off"
            spellcheck={false}
          />
          {#if enrichmentSettings.hasKey}
            <div class="mt-1 flex justify-end">
              <Btn kind="quiet" onclick={() => enrichmentSettings.removeKey()}>
                Remove key
              </Btn>
            </div>
          {/if}
        {/snippet}
      </Row>

      <Row
        id={SETTING_IDS.cloudModel}
        title="Main model"
        note={mainModelNote}
        saved={SETTING_IDS.cloudModel}
        stack
      >
        {#snippet control()}
          {@render modelLine(cloud.main_model?.id ?? null, "main")}
          {#if freeModel(cloud.main_model?.id)}
            {@render freeDataSwitch("main")}
          {/if}
        {/snippet}
        {#if picking === "main" && models.list}
          <CloudModelPicker
            id="main-model"
            label="Main model"
            models={models.list}
            input={null}
            selectedId={cloud.main_model?.id ?? null}
            onpick={model =>
              model && setCloud(SETTING_IDS.cloudModel, { main_model: model })}
          />
        {/if}
      </Row>

      {#each CLOUD_KIND_ROWS as row (row.kind)}
        {@const toggle = toggleById(row.id)}
        {@const problem = cloud[row.kind].enabled ? rowProblem(row) : null}
        <Row id={row.id} title={row.title} note={row.sends} saved={row.id}>
          {#snippet control({ labelledby, describedby })}
            <Switch
              checked={toggle.get()}
              {labelledby}
              {describedby}
              onchange={() => toggle.set(!toggle.get())}
            />
          {/snippet}
          {@render modelLine(cloud[row.kind].model?.id ?? null, row.kind)}
          {#if freeModel(cloud[row.kind].model?.id)}
            {@render freeDataSwitch(row.kind)}
          {/if}
          {#if problem}
            <p class="mt-1 text-[0.8125rem] leading-snug text-amber-200">
              {problem}
            </p>
          {/if}
          {#if picking === row.kind && models.list}
            <CloudModelPicker
              id="{row.kind}-model"
              label="Model for {row.title.toLowerCase()}"
              models={models.list}
              input={row.input}
              selectedId={cloud[row.kind].model?.id ?? null}
              sameAsMain={cloud.main_model?.inputs.includes(row.input)
                ? (listedName(cloud.main_model.id) ?? "")
                : `The main model can't read ${inputName(row.input)}`}
              onpick={model =>
                setCloud(row.id, {
                  [row.kind]: { ...cloud[row.kind], model },
                })}
            />
          {/if}
        </Row>
        {#if row.kind === "pdfs"}
          <Row
            id={SETTING_IDS.cloudPdfOcr}
            title="Read PDFs with Mistral OCR ($2 per 1,000 pages)"
            note="Better for scans and photographed pages. Billed to your OpenRouter account ($2.20 if it's pinned to the US region). Off uses OpenRouter's free converter, run by Cloudflare."
            saved={SETTING_IDS.cloudPdfOcr}
          >
            {#snippet control({ labelledby, describedby })}
              <Switch
                checked={pdfOcr.get()}
                {labelledby}
                {describedby}
                onchange={() => pdfOcr.set(!pdfOcr.get())}
              />
            {/snippet}
          </Row>
        {/if}
      {/each}

      {#if stillAnalysing > 0 || offered.length > 0}
        <div
          id="cloud-ai-library"
          class="my-2 rounded-(--nk-radius-inner) bg-white/[0.035] px-3.5 py-3 ring-1 ring-white/6"
        >
          {#if stillAnalysing > 0}
            <p
              class="text-[0.8125rem] leading-snug text-white/85"
              role="status"
            >
              Analysing memories you saved earlier: {stillAnalysing} left. It runs
              in the background and pauses on a rate limit. Changing a model, Mistral
              OCR or the data setting stops it.
            </p>
            <div class="mt-2 flex justify-end">
              <Btn onclick={() => changeLibrary(false)} disabled={offerBusy}>
                Stop
              </Btn>
            </div>
          {:else}
            <p class="text-[0.8125rem] leading-snug text-white/85">
              Saved before you turned these on: {offered
                .map(countLabel)
                .join(", ")}. Analysing them sends each one as its row says and
              costs {offerCost}, estimated from your models' listed prices and
              typical sizes. Long PDFs and recordings, and models that reason
              first, cost more{#if offered.some(kind => kind.kind === "pdfs") && cloud.pdf_ocr};
                Mistral OCR adds $2 per 1,000 pages{/if}.
            </p>
            <div class="mt-2 flex justify-end">
              <Btn
                kind="primary"
                onclick={() => changeLibrary(true)}
                disabled={offerBusy}
              >
                Analyse them
              </Btn>
            </div>
          {/if}
        </div>
      {/if}

      <Row
        id={SETTING_IDS.cloudDataCollection}
        title="Allow providers that may keep data"
        note="Off sends only to providers that don't store or train on what you send. Some models, often free ones, work only with this on."
        saved={SETTING_IDS.cloudDataCollection}
      >
        {#snippet control({ labelledby, describedby })}
          <Switch
            checked={dataCollection.get()}
            {labelledby}
            {describedby}
            onchange={() => dataCollection.set(!dataCollection.get())}
          />
        {/snippet}
      </Row>
    </Group>
  {/if}
</Place>

{#snippet modelLine(id: string | null, which: Picking)}
  {@const model = listed(
    id ?? (which !== "main" ? cloud.main_model?.id : null),
  )}
  <div class="mt-1 flex items-center justify-between gap-3">
    <p class="min-w-0 text-[0.8125rem] leading-snug">
      <span class="block truncate text-white/85">
        {modelName(id, which)}
      </span>
      {#if model}<span class="nk-meta block truncate">{priceLabel(model)}</span
        >{/if}
    </p>
    <Btn
      onclick={() => togglePicker(which)}
      aria-expanded={picking === which}
      disabled={models.loading}
    >
      {picking === which ? "Close" : models.loading ? "Loading…" : "Change"}
    </Btn>
  </div>
  {#if picking === which && models.error}
    <p class="mt-2 text-[0.8125rem] text-red-300" role="alert">
      {models.error}
      <button type="button" class="underline" onclick={() => models.load(true)}
        >Retry</button
      >
    </p>
  {/if}
{/snippet}

{#snippet freeDataSwitch(which: Picking)}
  <div class="mt-3 flex items-center justify-between gap-4">
    <p class="min-w-0 text-[0.8125rem] leading-snug">
      <span id="{which}-free-data-label" class="block text-white/85"
        >Allow providers that may keep data</span
      >
      <span id="{which}-free-data-help" class="nk-meta block"
        >Free models may train on what you send.</span
      >
    </p>
    <Switch
      checked={dataCollection.get()}
      labelledby="{which}-free-data-label"
      describedby="{which}-free-data-help"
      onchange={() => dataCollection.set(!dataCollection.get())}
    />
  </div>
{/snippet}

<style>
  .meter-seg {
    display: block;
    min-width: 0;
    flex-basis: 0;
    border-radius: 3px;
    transition: flex-grow 300ms cubic-bezier(0.2, 0.8, 0.3, 1);
  }

  @media (prefers-reduced-motion: reduce) {
    .meter-seg {
      transition: none;
    }
  }
</style>
