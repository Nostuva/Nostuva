<script lang="ts">
  import { onMount } from "svelte";
  import {
    cancelExport,
    exportArchive,
    exportNeedsPassword,
    importArchive,
  } from "$commands";
  import { lastBackup, notice } from "$runes";
  import { backupProgress } from "$lib/runes/backupProgress.svelte";
  import {
    PROTECTED_SPACES_NEED_PASSWORD,
    describeProgress,
    exportFailureNeedsPassword,
    percentOf,
  } from "$lib/utils/backupProgress";
  import { errorDetails } from "$lib/utils";
  import Place from "$lib/components/Places/Place.svelte";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Field from "$lib/components/Places/ui/Field.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import Row from "$lib/components/Places/ui/Row.svelte";
  import {
    beginExport,
    beginVerify,
    endExport,
    endVerify,
    previewBackupRow,
  } from "$lib/components/Places/fx/signals.svelte";
  import { SETTING_IDS } from "$lib/settings/catalog";
  import SafetyCopies from "./SafetyCopies.svelte";

  const CHECK_MARK =
    "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Cpath d='M4 8.5l3 3 5-6' fill='none' stroke='%2309090b' stroke-width='2'/%3E%3C/svg%3E\")";

  let exportPassword = $state("");
  let importPassword = $state("");
  let confirmReplacement = $state(false);
  let isExporting = $state(false);
  let isImporting = $state(false);
  let needsPassword = $state(false);
  let passwordNotice = $state("");
  let exportEncrypted = $state(false);
  let cancelling = $state(false);
  let passwordField = $state<HTMLInputElement>();

  const progress = $derived(backupProgress.current);
  const percent = $derived(progress ? percentOf(progress) : null);

  onMount(() => {
    void refreshNeedsPassword();
    let stop: (() => void) | undefined;
    let disposed = false;
    void backupProgress.watch().then(unlisten => {
      if (disposed) unlisten();
      else stop = unlisten;
    });
    return () => {
      disposed = true;
      stop?.();
      backupProgress.clear();
    };
  });

  async function refreshNeedsPassword() {
    try {
      needsPassword = await exportNeedsPassword();
    } catch {
      needsPassword = false;
    }
  }

  async function handleExportArchive() {
    if (needsPassword && !exportPassword) {
      passwordNotice = PROTECTED_SPACES_NEED_PASSWORD;
      passwordField?.focus();
      return;
    }
    passwordNotice = "";
    exportEncrypted = exportPassword.length > 0;
    cancelling = false;
    isExporting = true;
    backupProgress.clear();
    beginExport();
    let saved = false;
    try {
      saved = await exportArchive(exportPassword);
      if (saved) {
        void lastBackup.record(Date.now());
        notice.silent(
          "Backup exported",
          "Keep it somewhere safe, and try a restore.",
        );
      }
    } catch (error) {
      if (exportFailureNeedsPassword(errorDetails(error))) {
        needsPassword = true;
        passwordNotice = PROTECTED_SPACES_NEED_PASSWORD;
      } else {
        notice.error("Couldn't export the backup", errorDetails(error));
      }
    } finally {
      endExport(saved);
      backupProgress.clear();
      exportPassword = "";
      isExporting = false;
      cancelling = false;
    }
  }

  async function handleCancelExport() {
    cancelling = true;
    await cancelExport();
  }

  async function handleImportArchive() {
    if (!confirmReplacement) return;
    isImporting = true;
    beginVerify();
    let verified = false;
    try {
      verified = await importArchive(importPassword);
      if (verified) {
        notice.silent(
          "Backup ready to restore",
          "Close the app fully and reopen it to restore.",
        );
        window.dispatchEvent(new Event("restore-pending"));
        confirmReplacement = false;
      }
    } catch (error) {
      notice.error("Couldn't restore the backup", errorDetails(error));
    } finally {
      endVerify(verified);
      importPassword = "";
      isImporting = false;
    }
  }
</script>

<Place id="backup">
  <Group title="Export">
    <Row
      id={SETTING_IDS.exportBackup}
      title="Export backup"
      onpreview={on => previewBackupRow("export", on)}
      note="One file with your memories, spaces, the links between them and attachments. API keys and sync credentials stay out."
    >
      <div class="space-y-2">
        <label
          class="block text-[0.8125rem] text-white/80"
          for="export-password"
        >
          {needsPassword
            ? "Password, required for protected spaces"
            : "Password, optional"}
        </label>
        <Field
          id="export-password"
          type="password"
          label="Backup password"
          autocomplete="new-password"
          bind:value={exportPassword}
          bind:ref={passwordField}
          aria-invalid={passwordNotice ? "true" : undefined}
          aria-describedby={passwordNotice
            ? "export-password-notice export-password-help"
            : "export-password-help"}
          oninput={() => (passwordNotice = "")}
          disabled={isExporting}
        />
        {#if passwordNotice}
          <p
            id="export-password-notice"
            class="text-[0.8125rem] text-rose-400"
            role="alert"
          >
            {passwordNotice}
          </p>
        {/if}
        <p id="export-password-help" class="nk-meta">
          It encrypts the file, including names and details the app keeps
          unencrypted. Locked spaces also keep their own passwords. Keep both
          safe.
        </p>
        <div class="flex flex-wrap items-center gap-3 pt-1">
          <Btn
            kind="primary"
            onclick={handleExportArchive}
            disabled={isExporting || isImporting}
          >
            {isExporting ? "Preparing backup…" : "Export backup"}
          </Btn>
          {#if isExporting && progress?.stage !== "saving"}
            <Btn onclick={handleCancelExport} disabled={cancelling}>
              {cancelling ? "Cancelling…" : "Cancel"}
            </Btn>
          {/if}
        </div>
        {#if isExporting}
          <div role="status" aria-live="polite" class="space-y-1.5">
            <p class="nk-meta tabular-nums">
              {progress
                ? describeProgress(progress, exportEncrypted)
                : "Starting…"}
            </p>
            <div
              class="h-1 overflow-hidden rounded-full bg-white/10"
              role="progressbar"
              aria-label="Backup progress"
              aria-valuemin="0"
              aria-valuemax="100"
              aria-valuenow={percent ?? undefined}
            >
              <div
                class="h-full rounded-full bg-(--nk-cyan) transition-[width] duration-150 ease-out"
                style:width="{percent ?? 0}%"
              ></div>
            </div>
          </div>
        {/if}
      </div>
    </Row>
  </Group>

  <Group title="Restore">
    <Row
      id={SETTING_IDS.restoreBackup}
      title="Restore from backup"
      onpreview={on => previewBackupRow("restore", on)}
      note="When the app reopens, the backup replaces your library: its database and attachments. The library you had is kept in the app's private folder on this device for manual recovery. The backup must match this version's library format."
    >
      <div class="space-y-2">
        <label
          class="block text-[0.8125rem] text-white/80"
          for="import-password"
        >
          Password, if the backup has one
        </label>
        <Field
          id="import-password"
          type="password"
          label="Backup password"
          autocomplete="off"
          bind:value={importPassword}
        />
        <label
          class="flex min-h-11 cursor-pointer items-start gap-3 py-1 text-[0.8125rem] leading-snug text-white/70"
        >
          <input
            type="checkbox"
            bind:checked={confirmReplacement}
            class="mt-0.5 size-4 shrink-0 cursor-pointer appearance-none rounded-[4px] border border-white/30 bg-center checked:border-(--nk-cyan) checked:bg-(--nk-cyan) focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)"
            style:background-image={confirmReplacement ? CHECK_MARK : "none"}
          />
          Replace my library when the app reopens
        </label>
        <div class="pt-1">
          <Btn
            onclick={handleImportArchive}
            disabled={!confirmReplacement || isExporting || isImporting}
          >
            {isImporting ? "Verifying backup…" : "Choose backup to restore"}
          </Btn>
        </div>
      </div>
    </Row>
  </Group>

  <SafetyCopies />
</Place>
