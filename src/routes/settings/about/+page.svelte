<script lang="ts">
  import { previewBuildLabel } from "$lib/buildLabel";
  import Switch from "$lib/components/Switch.svelte";
  import { traceMode } from "$lib/diagnostics/traceMode.svelte";
  import { UseMobileDataButton } from "$components";
  import { saveDiagnostics, openLogsFolder } from "$commands";
  import { type as osType } from "@tauri-apps/plugin-os";
  import { notice } from "$runes";
  import { errorDetails } from "$lib/utils";
  import { networkStore, updateStore } from "$runes";
  import Place from "$lib/components/Places/Place.svelte";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import Notice from "$lib/components/Places/ui/Notice.svelte";
  import Row from "$lib/components/Places/ui/Row.svelte";
  import { SETTING_IDS } from "$lib/settings/catalog";
  import { updateStatusText } from "$lib/settings/updateStatusText";
  import { openSourceCode, SOURCE_LICENSE_NOTE } from "$lib/sourceCode";

  let savingDiagnostics = $state(false);
  const desktop = !["android", "ios"].includes(osType());

  async function handleSaveDiagnostics() {
    savingDiagnostics = true;
    try {
      if (await saveDiagnostics())
        notice.silent(
          "Diagnostics saved",
          "Review the archive before sharing it.",
        );
    } catch (error) {
      notice.error("Couldn't save diagnostics", errorDetails(error));
    } finally {
      savingDiagnostics = false;
    }
  }

  async function handleOpenLogs() {
    try {
      await openLogsFolder();
    } catch (error) {
      notice.error("Couldn't open the logs folder", errorDetails(error));
    }
  }

  const updateText = $derived(
    updateStatusText({
      status: updateStore.status,
      version: updateStore.available?.version,
      waiting: networkStore.isWaiting("updateDownload"),
      canCheck: updateStore.canCheck,
    }),
  );

  const checking = $derived(
    updateStore.status === "checking" ||
      updateStore.status === "downloading" ||
      updateStore.status === "installing",
  );
</script>

<Place id="about">
  <Group title="Nostuva">
    <Row
      id="version"
      title="Version"
      note={previewBuildLabel() ||
        (updateStore.currentVersion
          ? `Nostuva v${updateStore.currentVersion}`
          : "Nostuva")}
    />

    <Row
      id={SETTING_IDS.softwareUpdate}
      title="Software update"
      note={updateText}
    >
      {#snippet control()}
        <div class="flex flex-wrap items-center justify-end gap-2">
          {#if networkStore.isWaiting("updateDownload")}
            <UseMobileDataButton kind="updateDownload" variant="solid" />
          {:else if updateStore.status === "available" && updateStore.canSelfUpdate}
            <Btn kind="primary" onclick={() => updateStore.installAndRestart()}>
              Install and restart
            </Btn>
          {:else if updateStore.status === "available"}
            <Btn kind="primary" onclick={() => updateStore.openDownload()}>
              {updateStore.bundleType === "deb"
                ? "Download .deb"
                : "Download update"}
            </Btn>
          {/if}
          {#if updateStore.canCheck}
            <Btn onclick={() => updateStore.checkNow()} disabled={checking}>
              {updateStore.status === "checking" ? "Checking…" : "Check now"}
            </Btn>
          {/if}
        </div>
      {/snippet}
      {#if updateStore.error}
        <Notice tone="error" role="alert">{updateStore.error}</Notice>
      {/if}
    </Row>

    <Row id="site" title="nostuva.com">
      {#snippet control()}
        <Btn onclick={() => updateStore.openSite()}>Open</Btn>
      {/snippet}
    </Row>

    <Row
      id={SETTING_IDS.sourceCode}
      title="Source code"
      note={SOURCE_LICENSE_NOTE}
    >
      {#snippet control()}
        <Btn onclick={openSourceCode}>Open</Btn>
      {/snippet}
    </Row>
  </Group>
  <Group title="Diagnostics">
    <Row
      id={SETTING_IDS.saveDiagnostics}
      title="Save diagnostics"
      note="A zip of recent logs, device details and local crash dumps, kept on this device. Crash dumps can hold private memory and error messages personal details, so review it before sharing."
    >
      {#snippet control()}
        <Btn onclick={handleSaveDiagnostics} disabled={savingDiagnostics}>
          {savingDiagnostics ? "Saving…" : "Save"}
        </Btn>
      {/snippet}
    </Row>
    <Row
      id={SETTING_IDS.traceMode}
      title="Trace mode"
      note={traceMode.active
        ? `Recording. Stops in ${traceMode.remainingMinutes} min, or when the app closes.`
        : "Record detailed logs on this device for 15 minutes, for Save diagnostics. Nothing is uploaded."}
    >
      {#snippet control(ids)}
        <Switch
          {...ids}
          checked={traceMode.active}
          disabled={traceMode.saving}
          onchange={() => void traceMode.set(!traceMode.active)}
        />
      {/snippet}
    </Row>
    {#if desktop}
      <Row
        id={SETTING_IDS.openLogsFolder}
        title="Open logs folder"
        note="Logs, failure context and trace files, at most 5 MB each."
      >
        {#snippet control()}
          <Btn onclick={handleOpenLogs}>Open</Btn>
        {/snippet}
      </Row>
    {/if}
  </Group>
</Place>
