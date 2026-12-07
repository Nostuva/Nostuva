<script lang="ts">
  // Plain dark gradient background for image/PDF/file/link types
</script>

<div class="plain-bg" aria-hidden="true"></div>

<style>
  .plain-bg {
    position: fixed;
    inset: var(--scene-inset-top, 0px) 0 var(--scene-inset-bottom, 0px)
      var(--scene-inset-left, 0px);
    z-index: 0;
    pointer-events: none;
    background:
      radial-gradient(
        ellipse 90% 60% at 50% 20%,
        rgba(12, 18, 28, 0.9),
        transparent 70%
      ),
      #0a0a0c;
  }
</style>
