<script lang="ts">
  import { recoverSyncSecrets } from "$commands";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Notice from "$lib/components/Places/ui/Notice.svelte";
  import Panel from "$lib/components/Places/ui/Panel.svelte";
  import { syncSecretsNotice } from "$lib/sync/secretsCopy";
  import { errorDetails } from "$lib/utils";
  import SeedPhraseInput from "./SeedPhraseInput.svelte";

  interface Props {
    onrecovered: () => void | Promise<void>;
  }

  let { onrecovered }: Props = $props();

  const notice = syncSecretsNotice("needs_seed")!;

  let seedPhraseInput = $state("");
  let isRestoring = $state(false);
  let errorMessage = $state<string | null>(null);

  async function handleRestore() {
    isRestoring = true;
    errorMessage = null;
    try {
      await recoverSyncSecrets(seedPhraseInput);
    } catch (e) {
      errorMessage = errorDetails(e);
      isRestoring = false;
      return;
    }
    seedPhraseInput = "";
    try {
      await onrecovered();
    } finally {
      isRestoring = false;
    }
  }
</script>

<Panel data-testid="sync-secrets-recovery">
  <div class="space-y-4">
    <div>
      <p class="text-[0.9rem] font-medium text-white/90">{notice.title}</p>
      <p class="nk-body mt-1">{notice.body}</p>
    </div>
    <SeedPhraseInput
      id="sync-recovery-seed"
      label="Your recovery phrase"
      bind:value={seedPhraseInput}
    />
    {#if errorMessage}
      <Notice tone="error" role="alert">{errorMessage}</Notice>
    {/if}
    <Btn
      kind="primary"
      onclick={handleRestore}
      disabled={isRestoring || !seedPhraseInput.trim()}
    >
      {isRestoring ? "Restoring…" : "Restore sync keys"}
    </Btn>
  </div>
</Panel>
