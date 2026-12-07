<script lang="ts">
  import { type as osType } from "@tauri-apps/plugin-os";
  import { Switch } from "$components";
  import Place from "$lib/components/Places/Place.svelte";
  import Disclosure from "$lib/components/Places/ui/Disclosure.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import Row from "$lib/components/Places/ui/Row.svelte";
  import Seg from "$lib/components/Places/ui/Seg.svelte";
  import {
    linkFetchingLabel,
    platformSupportsCapture,
  } from "$lib/links/captureState";
  import { SETTING_IDS } from "$lib/settings/catalog";
  import { crashReporting } from "$lib/settings/crashReporting.svelte";
  import { privacySettings } from "$lib/settings/privacySettings.svelte";
  import { toggleById } from "$lib/settings/registry";
  import { saveFeedback } from "$lib/settings/saveFeedback.svelte";

  const cleanCopies = toggleById(SETTING_IDS.cleanCopies);
  const stripMetadata = toggleById(SETTING_IDS.stripMetadata);
  const linkFetching = toggleById(SETTING_IDS.linkFetching);
  const screenshots = platformSupportsCapture(osType());

  const locationNote = $derived(
    privacySettings.value.strip_all_metadata
      ? "Not used while all photo metadata is removed."
      : "Some photos record where they were taken. Ask lets you choose each time you add one.",
  );
</script>

<Place id="privacy">
  <Group title="Photos">
    <Row
      id={SETTING_IDS.photoLocation}
      title="Photo location"
      note={locationNote}
      saved={SETTING_IDS.photoLocation}
      stack
    >
      {#snippet control()}
        <Seg id={SETTING_IDS.photoLocation} label="Photo location" />
      {/snippet}
    </Row>

    <Row
      id={SETTING_IDS.stripMetadata}
      title="Remove metadata from photos"
      note="Camera, date, owner and location go when you add a photo; orientation and colour profile stay. Videos aren't changed yet."
      saved={SETTING_IDS.stripMetadata}
    >
      {#snippet control({ labelledby, describedby })}
        <Switch
          checked={stripMetadata.get()}
          {labelledby}
          {describedby}
          onchange={() => stripMetadata.set(!stripMetadata.get())}
        />
      {/snippet}
    </Row>
  </Group>
  <Group title="Copies">
    <Row
      id={SETTING_IDS.cleanCopies}
      title="Leave metadata out of copies"
      note="Save a copy and Share send photos and videos without camera or place data."
      saved={SETTING_IDS.cleanCopies}
    >
      {#snippet control({ labelledby, describedby })}
        <Switch
          checked={cleanCopies.get()}
          {labelledby}
          {describedby}
          onchange={() => cleanCopies.set(!cleanCopies.get())}
        />
      {/snippet}
    </Row>
  </Group>

  <Group title="Links">
    <Row
      id={SETTING_IDS.linkFetching}
      title={linkFetchingLabel(osType())}
      note={screenshots
        ? "While Nostuva is open and online, this device visits each saved link and keeps its details and two screenshots. The site sees your connection."
        : "While Nostuva is open and online, this device visits each saved link and keeps its details. This device doesn't take screenshots yet. The site sees your connection."}
      saved={SETTING_IDS.linkFetching}
    >
      {#snippet control({ labelledby, describedby })}
        <Switch
          checked={linkFetching.get()}
          {labelledby}
          {describedby}
          onchange={() => linkFetching.set(!linkFetching.get())}
        />
      {/snippet}
      <Disclosure summary="More about fetching">
        <p>
          Reading the text, search by meaning and tags run on this device.
          Protected links are never fetched on their own. Turning this off keeps
          what's already saved.
        </p>
      </Disclosure>
    </Row>
  </Group>

  <Group title="Crash reports">
    <Row
      id={SETTING_IDS.sendCrashReports}
      title="Send crash reports"
      note="When Nostuva crashes, its stack trace is sent automatically to help fix it. Off by default."
      saved={SETTING_IDS.sendCrashReports}
    >
      {#snippet control(ids)}
        <Switch
          {...ids}
          checked={crashReporting.enabled}
          disabled={saveFeedback.isSaving(SETTING_IDS.sendCrashReports)}
          onchange={() => void crashReporting.set(!crashReporting.enabled)}
        />
      {/snippet}
      <Disclosure summary="What is sent">
        <p>
          Stack frame addresses, app code locations, loaded module names and
          build IDs, the app version and whether it's a test build. They go to
          Nostuva's self-hosted GlitchTip at crash.nostuva.com.
        </p>
        <p class="mt-2">
          Never sent: error messages, memories, titles, searches, personal file
          names, raw memory, environment variables or logs.
        </p>
        <p class="mt-2">
          Desktop unwinds native crashes on this device. Android sends only Rust
          panics and webview errors. A webview helper crash can arrive without a
          stack. Turning this off deletes reports still waiting to be sent, not
          ones already received.
        </p>
      </Disclosure>
    </Row>
  </Group>
</Place>
