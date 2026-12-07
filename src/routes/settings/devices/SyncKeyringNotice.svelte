<script lang="ts">
  import Notice from "$lib/components/Places/ui/Notice.svelte";
  import { syncSecretsNotice } from "$lib/sync/secretsCopy";

  const notice = syncSecretsNotice("store_unavailable")!;
</script>

<Notice data-testid="sync-store-unavailable">
  <p class="font-medium text-white/90">{notice.title}</p>
  <p class="mt-1 text-white/60">{notice.body}</p>
</Notice>
