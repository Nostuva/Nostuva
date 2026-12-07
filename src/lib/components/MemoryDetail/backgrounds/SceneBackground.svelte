<script lang="ts">
  // Scenic background for countdown counters. Static image with subtle
  // drift; the contract allows replacing it with a live 3D scene later.
  import sceneImage from "$lib/assets/backgrounds/countdown_scene.png";
</script>

<div class="scene-bg" aria-hidden="true">
  <img class="scene-image" src={sceneImage} alt="" draggable="false" />
  <div class="scene-horizon"></div>
  <div class="scene-scrim"></div>
</div>

<style>
  .scene-bg {
    position: fixed;
    inset: 0;
    z-index: 0;
    pointer-events: none;
    background: #060608;
    overflow: hidden;
  }

  .scene-image {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: center 35%;
    animation: scene-drift 75s ease-in-out infinite alternate;
    will-change: transform;
  }

  @keyframes scene-drift {
    from {
      transform: scale(1) translateY(0);
    }
    to {
      transform: scale(1.07) translateY(-1.5%);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .scene-image {
      animation: none;
    }
  }

  .scene-horizon {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    height: 45%;
    background: linear-gradient(
      180deg,
      transparent 0%,
      rgba(8, 5, 2, 0.6) 60%,
      rgba(4, 2, 0, 0.9) 100%
    );
  }

  .scene-scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      180deg,
      rgba(0, 0, 0, 0.45) 0%,
      transparent 30%,
      transparent 55%,
      rgba(0, 0, 0, 0.7) 100%
    );
  }
</style>
