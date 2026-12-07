<script lang="ts">
  let { children } = $props();
</script>

<!-- A preloaded protected view could commit after the Space relocks, so nothing here preloads data. -->
<div class="contents" data-sveltekit-preload-data="off">
  {@render children()}
</div>
