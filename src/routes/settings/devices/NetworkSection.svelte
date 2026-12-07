<script lang="ts">
  import { Switch } from "$components";
  import { type as getOsType } from "@tauri-apps/plugin-os";
  import { networkStore } from "$runes";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import Row from "$lib/components/Places/ui/Row.svelte";
  import { ONLY_ON_WIFI_LABEL, ONLY_ON_WIFI_NOTE } from "$lib/network/copy";
  import { SETTING_IDS } from "$lib/settings/catalog";
  import { toggleById } from "$lib/settings/registry";

  const onlyOnWifi = toggleById(SETTING_IDS.onlyOnWifi);
</script>

{#if getOsType() !== "ios" && networkStore.supported}
  <div data-testid="network-section">
    <Group title="Network">
      <Row
        id={SETTING_IDS.onlyOnWifi}
        title={ONLY_ON_WIFI_LABEL}
        note={ONLY_ON_WIFI_NOTE}
        saved={SETTING_IDS.onlyOnWifi}
      >
        {#snippet control({ labelledby, describedby })}
          <Switch
            checked={onlyOnWifi.get()}
            disabled={networkStore.saving}
            busy={networkStore.saving}
            {labelledby}
            {describedby}
            onchange={() => onlyOnWifi.set(!onlyOnWifi.get())}
          />
        {/snippet}
      </Row>
    </Group>
  </div>
{/if}
