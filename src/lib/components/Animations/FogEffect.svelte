<script lang="ts">
  import { onMount } from "svelte";
  import { on } from "svelte/events";
  import { noise2D } from "$lib/utils/noise";

  interface CloudPuff {
    x: number;
    y: number;
    size: number;
    opacity: number;
    drift: number;
    turbulence: number;
    breath: number;
    seed: number;
    textureIndex: number;
    depth: number;
  }

  let canvas: HTMLCanvasElement;
  let ctx: CanvasRenderingContext2D | null = null;
  let animationId: number = 0;
  let fadeOpacity = $state(0.5);
  let fadeStartTime = 0;
  const FADE_DURATION = 5000;
  const FADE_START = 0.5;
  const FADE_END = 0.78;
  let isVisible = $state(true);
  let lastFrameTime = 0;
  let timeMs = 0;
  let dpr = 1;
  let displayWidth = 0;
  let displayHeight = 0;
  const TARGET_FPS = 30;
  const FRAME_DURATION = 1000 / TARGET_FPS;

  let cloudPuffs: CloudPuff[] = [];
  let puffTextures: HTMLCanvasElement[] = [];

  // Mouse tracking for parallax
  let mouseX = 0;
  let mouseY = 0;
  let targetMouseX = 0;
  let targetMouseY = 0;
  const MOUSE_SMOOTHING = 0.08;
  const PARALLAX_STRENGTH = 90;
  const PUSH_RADIUS = 520;
  const PUSH_STRENGTH = 170;

  // Render fog to a lower-res layer (smoother + more continuous)
  const FOG_RES_SCALE = 0.68;
  let fogCanvas: HTMLCanvasElement | null = null;
  let fogCtx: CanvasRenderingContext2D | null = null;
  let fogWidth = 0;
  let fogHeight = 0;

  // Cursor disturbance layer (cuts a path through fog)
  let disturbCanvas: HTMLCanvasElement | null = null;
  let disturbCtx: CanvasRenderingContext2D | null = null;
  let lastTrailX = 0;
  let lastTrailY = 0;

  function createRng(seed: number) {
    let t = seed >>> 0;
    return function rand() {
      t += 0x6d2b79f5;
      let x = t;
      x = Math.imul(x ^ (x >>> 15), x | 1);
      x ^= x + Math.imul(x ^ (x >>> 7), x | 61);
      return ((x ^ (x >>> 14)) >>> 0) / 4294967296;
    };
  }

  function createPuffTexture(seed: number): HTMLCanvasElement {
    const rand = createRng(seed);
    const size = 512;
    const tmp = document.createElement("canvas");
    tmp.width = size;
    tmp.height = size;
    const tmpCtx = tmp.getContext("2d");
    if (!tmpCtx) return tmp;

    tmpCtx.clearRect(0, 0, size, size);

    const palette = [
      { r: 91, g: 33, b: 182 },
      { r: 109, g: 40, b: 217 },
      { r: 124, g: 58, b: 237 },
      { r: 76, g: 29, b: 149 },
    ];

    const baseColor = palette[Math.floor(rand() * palette.length)];
    const highlightColor = {
      r: Math.min(255, baseColor.r + 50),
      g: Math.min(255, baseColor.g + 30),
      b: Math.min(255, baseColor.b + 55),
    };

    tmpCtx.globalCompositeOperation = "lighter";

    const count = 30 + Math.floor(rand() * 18);
    for (let i = 0; i < count; i++) {
      const r = size * (0.15 + rand() * 0.28);
      const x = size * (0.22 + rand() * 0.56);
      const y = size * (0.22 + rand() * 0.56);
      const a0 = 0.06 + rand() * 0.1;

      const g = tmpCtx.createRadialGradient(x, y, 0, x, y, r);
      g.addColorStop(
        0,
        `rgba(${highlightColor.r}, ${highlightColor.g}, ${highlightColor.b}, ${a0})`,
      );
      g.addColorStop(
        0.25,
        `rgba(${highlightColor.r}, ${highlightColor.g}, ${highlightColor.b}, ${a0 * 0.7})`,
      );
      g.addColorStop(
        0.5,
        `rgba(${baseColor.r}, ${baseColor.g}, ${baseColor.b}, ${a0 * 0.4})`,
      );
      g.addColorStop(
        0.75,
        `rgba(${baseColor.r}, ${baseColor.g}, ${baseColor.b}, ${a0 * 0.15})`,
      );
      g.addColorStop(1, "rgba(0, 0, 0, 0)");

      tmpCtx.fillStyle = g;
      tmpCtx.beginPath();
      tmpCtx.arc(x, y, r, 0, Math.PI * 2);
      tmpCtx.fill();
    }

    // Multi-pass blur for smoother result
    const blur1 = document.createElement("canvas");
    blur1.width = size;
    blur1.height = size;
    const blur1Ctx = blur1.getContext("2d");
    if (!blur1Ctx) return tmp;
    blur1Ctx.filter = "blur(12px)";
    blur1Ctx.drawImage(tmp, 0, 0);

    const out = document.createElement("canvas");
    out.width = size;
    out.height = size;
    const outCtx = out.getContext("2d");
    if (!outCtx) return blur1;
    outCtx.filter = "blur(16px)";
    outCtx.drawImage(blur1, 0, 0);
    outCtx.filter = "none";

    // Feather the edges to avoid any visible boundary
    outCtx.globalCompositeOperation = "destination-in";
    const mask = outCtx.createRadialGradient(
      size / 2,
      size / 2,
      size * 0.08,
      size / 2,
      size / 2,
      size * 0.52,
    );
    mask.addColorStop(0, "rgba(0, 0, 0, 1)");
    mask.addColorStop(1, "rgba(0, 0, 0, 0)");
    outCtx.fillStyle = mask;
    outCtx.fillRect(0, 0, size, size);
    outCtx.globalCompositeOperation = "source-over";

    return out;
  }

  function ensureTextures() {
    if (puffTextures.length > 0) return;
    puffTextures = [
      createPuffTexture(1),
      createPuffTexture(2),
      createPuffTexture(3),
      createPuffTexture(4),
      createPuffTexture(5),
    ];
  }

  function initCloudPuffs() {
    ensureTextures();
    const rand = Math.random;
    cloudPuffs = [];

    const bigCount = 14;
    const mistCount = 26;
    const microCount = 52;

    for (let i = 0; i < bigCount; i++) {
      const size = 900 + rand() * 1200;
      const margin = size * 0.65;
      cloudPuffs.push({
        x: rand() * (displayWidth + margin * 2) - margin,
        y: rand() * (displayHeight + margin * 2) - margin,
        size,
        opacity: 0.12 + rand() * 0.14,
        drift: 14 + rand() * 18,
        turbulence: 14 + rand() * 22,
        breath: 0.018 + rand() * 0.03,
        seed: rand() * 1000,
        textureIndex: Math.floor(rand() * puffTextures.length),
        depth: 0.3 + rand() * 0.5,
      });
    }

    for (let i = 0; i < mistCount; i++) {
      const size = 280 + rand() * 520;
      const margin = size * 0.75;
      cloudPuffs.push({
        x: rand() * (displayWidth + margin * 2) - margin,
        y: rand() * (displayHeight + margin * 2) - margin,
        size,
        opacity: 0.06 + rand() * 0.09,
        drift: 9 + rand() * 14,
        turbulence: 18 + rand() * 28,
        breath: 0.02 + rand() * 0.04,
        seed: rand() * 1000,
        textureIndex: Math.floor(rand() * puffTextures.length),
        depth: 0.6 + rand() * 0.4,
      });
    }

    for (let i = 0; i < microCount; i++) {
      const size = 120 + rand() * 260;
      const margin = size * 0.9;
      cloudPuffs.push({
        x: rand() * (displayWidth + margin * 2) - margin,
        y: rand() * (displayHeight + margin * 2) - margin,
        size,
        opacity: 0.04 + rand() * 0.07,
        drift: 16 + rand() * 22,
        turbulence: 26 + rand() * 38,
        breath: 0.03 + rand() * 0.05,
        seed: rand() * 1000,
        textureIndex: Math.floor(rand() * puffTextures.length),
        depth: 0.85 + rand() * 0.25,
      });
    }
  }

  function updateCloudPuffs(dtMs: number) {
    const dt = dtMs / 1000;
    const t = timeMs;
    const speed = 1.65;
    const windX =
      16 + 10 * Math.sin(t * 0.000045) + 6 * Math.sin(t * 0.000017 + 1.2);
    const windY =
      6 * Math.sin(t * 0.00004 + 1.7) + 4 * Math.sin(t * 0.000019 + 2.4);

    for (const puff of cloudPuffs) {
      const nx = (puff.x + puff.seed * 97) * 0.00115 + t * 0.00005;
      const ny = (puff.y + puff.seed * 57) * 0.00115 + t * 0.00005;
      const angle = noise2D(nx, ny) * Math.PI * 2;

      const motion = 0.65 + puff.depth * 0.85;
      const flowX = Math.cos(angle) * puff.turbulence;
      const flowY = Math.sin(angle) * puff.turbulence;

      puff.x += (windX + puff.drift + flowX) * dt * speed * motion;
      puff.y += (windY + flowY * 0.75) * dt * speed * motion;

      const margin = puff.size * 0.7;
      if (puff.x > displayWidth + margin) puff.x = -margin;
      if (puff.x < -margin) puff.x = displayWidth + margin;
      if (puff.y > displayHeight + margin) puff.y = -margin;
      if (puff.y < -margin) puff.y = displayHeight + margin;
    }
  }

  function render(timestamp: number) {
    if (!ctx || !canvas || displayWidth === 0) {
      animationId = requestAnimationFrame(render);
      return;
    }

    if (!isVisible) {
      animationId = requestAnimationFrame(render);
      return;
    }

    if (lastFrameTime === 0) {
      lastFrameTime = timestamp;
      animationId = requestAnimationFrame(render);
      return;
    }

    const elapsed = timestamp - lastFrameTime;
    if (elapsed < FRAME_DURATION) {
      animationId = requestAnimationFrame(render);
      return;
    }
    const dtMs = Math.min(elapsed, 50);
    lastFrameTime = timestamp;
    timeMs += dtMs;

    // Smooth ease-out fade over FADE_DURATION
    if (fadeOpacity < FADE_END) {
      const fadeElapsed = timestamp - fadeStartTime;
      const t = Math.min(fadeElapsed / FADE_DURATION, 1);
      const eased = 1 - Math.pow(1 - t, 3);
      fadeOpacity = FADE_START + (FADE_END - FADE_START) * eased;
    }

    // Smooth mouse tracking
    mouseX += (targetMouseX - mouseX) * MOUSE_SMOOTHING;
    mouseY += (targetMouseY - mouseY) * MOUSE_SMOOTHING;

    // Normalized mouse offset from center (-1 to 1)
    const normMouseX = (mouseX - displayWidth / 2) / (displayWidth / 2);
    const normMouseY = (mouseY - displayHeight / 2) / (displayHeight / 2);

    // Draw base dark background
    const bg = ctx.createRadialGradient(
      displayWidth * 0.62,
      displayHeight * 0.35,
      0,
      displayWidth * 0.62,
      displayHeight * 0.35,
      Math.max(displayWidth, displayHeight) * 0.9,
    );
    bg.addColorStop(0, "#101a2a");
    bg.addColorStop(0.55, "#0a1018");
    bg.addColorStop(1, "#09090b");
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, displayWidth, displayHeight);

    if (
      cloudPuffs.length > 0 &&
      puffTextures.length > 0 &&
      fogCanvas &&
      fogCtx &&
      fogWidth > 0 &&
      fogHeight > 0
    ) {
      const s = FOG_RES_SCALE;
      fogCtx.clearRect(0, 0, fogWidth, fogHeight);
      fogCtx.save();
      fogCtx.globalCompositeOperation = "screen";
      fogCtx.filter = "saturate(1.25)";
      const globalGlow = 0.92 + 0.08 * Math.sin(timeMs * 0.00004);

      // Fade disturbance so the path slowly refills
      if (disturbCtx && disturbCanvas) {
        const decay = Math.min(0.12, 0.06 * (dtMs / 33.333));
        disturbCtx.save();
        disturbCtx.globalCompositeOperation = "destination-out";
        disturbCtx.fillStyle = `rgba(0, 0, 0, ${decay})`;
        disturbCtx.fillRect(0, 0, fogWidth, fogHeight);
        disturbCtx.restore();
      }

      // Paint a subtle turbulent wake along cursor movement
      paintCursorWake();

      for (const puff of cloudPuffs) {
        const tex = puffTextures[puff.textureIndex];
        const breathe = 1 + Math.sin(timeMs * 0.0002 + puff.seed) * puff.breath;
        const drawSize = puff.size * breathe;

        // Localized parallax: only puffs near cursor respond
        const dx0 = puff.x - mouseX;
        const dy0 = puff.y - mouseY;
        const dist0 = Math.max(1, Math.hypot(dx0, dy0));
        const local = Math.max(0, 1 - dist0 / (PUSH_RADIUS * 1.35));
        const localEase = local * local;

        const parallaxX =
          normMouseX * PARALLAX_STRENGTH * puff.depth * localEase;
        const parallaxY =
          normMouseY * PARALLAX_STRENGTH * puff.depth * localEase;

        // Cursor "push" (repulsion) near the mouse
        const cx = puff.x + parallaxX;
        const cy = puff.y + parallaxY;
        const dx = cx - mouseX;
        const dy = cy - mouseY;
        const dist = Math.max(1, Math.hypot(dx, dy));
        const falloff = Math.max(0, 1 - dist / PUSH_RADIUS);
        const push = falloff * falloff * PUSH_STRENGTH * puff.depth;
        const pushX = (dx / dist) * push;
        const pushY = (dy / dist) * push;

        // Granular deformation: multiple draws with time-varying noise offsets
        const seedX = puff.seed * 0.001;
        const seedY = puff.seed * 0.0017;
        const t = timeMs * 0.00006;

        const n1 = noise2D(
          (cx + pushX) * 0.0013 + t + seedX,
          (cy + pushY) * 0.0013 + seedY,
        );
        const n2 = noise2D(
          (cx + pushX) * 0.0021 - t + seedY,
          (cy + pushY) * 0.0021 + seedX,
        );
        const n3 = noise2D(seedX + t * 1.7, seedY - t * 1.2);

        const baseWarp = (drawSize > 650 ? 34 : 22) * puff.depth;
        const microWarp = 10 * puff.depth;
        const warpX = (n1 - 0.5) * 2 * baseWarp + (n3 - 0.5) * 2 * microWarp;
        const warpY = (n2 - 0.5) * 2 * baseWarp - (n3 - 0.5) * 2 * microWarp;

        const pulse01 =
          0.5 + 0.5 * Math.sin(timeMs * 0.00012 + puff.seed * 1.3);
        const brightness =
          globalGlow * (0.78 + pulse01 * 0.32 + (n1 - 0.5) * 0.18);
        const baseAlpha = fadeOpacity * puff.opacity * brightness;
        const baseX = puff.x - drawSize / 2 + parallaxX + pushX;
        const baseY = puff.y - drawSize / 2 + parallaxY + pushY;

        const fogX = baseX * s;
        const fogY = baseY * s;
        const fogSize = drawSize * s;

        // Big/mid puffs get more passes to feel "alive"
        const passes = drawSize > 650 ? 3 : drawSize > 260 ? 2 : 1;

        if (passes >= 1) {
          const size1 = fogSize * (1 + (n1 - 0.5) * 0.06);
          fogCtx.globalAlpha = baseAlpha * 0.75;
          fogCtx.drawImage(
            tex,
            fogX + warpX * s,
            fogY + warpY * s,
            size1,
            size1,
          );
        }

        if (passes >= 2) {
          const size2 = fogSize * (1 + (n2 - 0.5) * 0.05);
          fogCtx.globalAlpha = baseAlpha * 0.5;
          fogCtx.drawImage(
            tex,
            fogX - warpY * 0.6 * s,
            fogY + warpX * 0.6 * s,
            size2,
            size2,
          );
        }

        if (passes >= 3) {
          const size3 = fogSize * (1 + (n3 - 0.5) * 0.04);
          fogCtx.globalAlpha = baseAlpha * 0.35;
          fogCtx.drawImage(
            tex,
            fogX + warpX * 0.25 * s,
            fogY - warpY * 0.25 * s,
            size3,
            size3,
          );
        }
      }

      fogCtx.restore();
      fogCtx.filter = "none";

      // Cut/break fog along cursor trail to create a "path"
      if (disturbCanvas) {
        fogCtx.save();
        fogCtx.globalCompositeOperation = "destination-out";
        fogCtx.globalAlpha = 0.55;
        fogCtx.drawImage(disturbCanvas, 0, 0);
        fogCtx.restore();
      }

      // Composite fog layer back to main canvas with additional blur
      ctx.save();
      ctx.globalCompositeOperation = "screen";
      ctx.filter = "blur(10px) saturate(1.35)";
      ctx.globalAlpha = 1;
      ctx.drawImage(fogCanvas, 0, 0, displayWidth, displayHeight);
      ctx.restore();

      updateCloudPuffs(dtMs);
    }

    // Vignette to keep edges dark (prevents brightness creep)
    ctx.save();
    const vignette = ctx.createRadialGradient(
      displayWidth * 0.55,
      displayHeight * 0.25,
      Math.min(displayWidth, displayHeight) * 0.2,
      displayWidth * 0.55,
      displayHeight * 0.25,
      Math.max(displayWidth, displayHeight) * 0.75,
    );
    vignette.addColorStop(0, "rgba(0, 0, 0, 0)");
    vignette.addColorStop(1, "rgba(0, 0, 0, 0.35)");
    ctx.fillStyle = vignette;
    ctx.fillRect(0, 0, displayWidth, displayHeight);
    ctx.restore();

    animationId = requestAnimationFrame(render);
  }

  function handleResize() {
    if (!canvas) return;

    dpr = window.devicePixelRatio || 1;
    const rect = canvas.getBoundingClientRect();

    displayWidth = rect.width;
    displayHeight = rect.height;

    canvas.width = displayWidth * dpr;
    canvas.height = displayHeight * dpr;

    ctx = canvas.getContext("2d");
    if (ctx) {
      ctx.scale(dpr, dpr);
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "high";
    }

    if (displayWidth > 0 && displayHeight > 0) {
      initCloudPuffs();

      fogWidth = Math.max(1, Math.round(displayWidth * FOG_RES_SCALE));
      fogHeight = Math.max(1, Math.round(displayHeight * FOG_RES_SCALE));
      if (!fogCanvas) fogCanvas = document.createElement("canvas");
      fogCanvas.width = fogWidth;
      fogCanvas.height = fogHeight;
      fogCtx = fogCanvas.getContext("2d");
      if (fogCtx) {
        fogCtx.imageSmoothingEnabled = true;
        fogCtx.imageSmoothingQuality = "high";
      }

      if (!disturbCanvas) disturbCanvas = document.createElement("canvas");
      disturbCanvas.width = fogWidth;
      disturbCanvas.height = fogHeight;
      disturbCtx = disturbCanvas.getContext("2d");
      if (disturbCtx) {
        disturbCtx.imageSmoothingEnabled = true;
        disturbCtx.imageSmoothingQuality = "high";
      }
    }
  }

  function handleVisibilityChange() {
    isVisible = document.visibilityState === "visible";
  }

  function handleMouseMove(e: MouseEvent) {
    targetMouseX = e.clientX;
    targetMouseY = e.clientY;
  }

  function stampDisturb(x: number, y: number, radius: number, alpha: number) {
    if (!disturbCtx) return;
    const g = disturbCtx.createRadialGradient(x, y, 0, x, y, radius);
    g.addColorStop(0, `rgba(255, 255, 255, ${alpha})`);
    g.addColorStop(0.45, `rgba(255, 255, 255, ${alpha * 0.22})`);
    g.addColorStop(1, "rgba(255, 255, 255, 0)");
    disturbCtx.fillStyle = g;
    disturbCtx.beginPath();
    disturbCtx.arc(x, y, radius, 0, Math.PI * 2);
    disturbCtx.fill();
  }

  function paintCursorWake() {
    if (!disturbCtx || fogWidth === 0 || fogHeight === 0) {
      lastTrailX = targetMouseX;
      lastTrailY = targetMouseY;
      return;
    }

    const s = FOG_RES_SCALE;
    const x0 = lastTrailX * s;
    const y0 = lastTrailY * s;
    const x1 = targetMouseX * s;
    const y1 = targetMouseY * s;

    const dx = x1 - x0;
    const dy = y1 - y0;
    const len = Math.hypot(dx, dy);
    if (len < 0.6) return;

    const dirX = dx / len;
    const dirY = dy / len;
    const normX = -dirY;
    const normY = dirX;

    const step = 12;
    const steps = Math.min(28, Math.max(1, Math.ceil(len / step)));
    const speed = len;

    // Subtle, speed-scaled brush
    const baseRadius = Math.min(92, 14 + speed * 0.75);
    const baseAlpha = Math.min(0.26, 0.09 + speed * 0.004);
    const t = timeMs * 0.00055;

    disturbCtx.save();
    disturbCtx.globalCompositeOperation = "source-over";

    for (let i = 0; i <= steps; i++) {
      const tt = i / steps;
      const px = x0 + dx * tt;
      const py = y0 + dy * tt;

      const nA = noise2D(px * 0.02 + t, py * 0.02 - t);
      const nB = noise2D(px * 0.03 - t, py * 0.03 + t);
      const nC = noise2D(px * 0.015 + t * 1.4, py * 0.015 + t * 0.9);

      const jitter = baseRadius * 0.18;
      const jx = (nA - 0.5) * 2 * jitter;
      const jy = (nB - 0.5) * 2 * jitter;
      const edge = (nC - 0.5) * 2;

      const r0 = baseRadius * (0.78 + (nA - 0.5) * 0.22);
      const a0 = baseAlpha * (0.75 + (nB - 0.5) * 0.25);

      stampDisturb(px + jx, py + jy, r0, a0);

      // Offshoots to create a turbulent, fluid edge (still subtle)
      const off = edge * baseRadius * 0.35;
      stampDisturb(
        px + jx * 0.35 + normX * off,
        py + jy * 0.35 + normY * off,
        r0 * 0.55,
        a0 * 0.42,
      );
      stampDisturb(
        px - jx * 0.25 - normX * off * 0.55,
        py - jy * 0.25 - normY * off * 0.55,
        r0 * 0.45,
        a0 * 0.32,
      );
    }

    disturbCtx.restore();

    lastTrailX = targetMouseX;
    lastTrailY = targetMouseY;
  }

  onMount(() => {
    // Initialize mouse to center
    targetMouseX = window.innerWidth / 2;
    targetMouseY = window.innerHeight / 2;
    mouseX = targetMouseX;
    mouseY = targetMouseY;
    lastTrailX = targetMouseX;
    lastTrailY = targetMouseY;
    ctx = canvas.getContext("2d");
    if (!ctx) return;

    handleResize();

    // Start animation loop immediately
    fadeStartTime = performance.now();
    animationId = requestAnimationFrame(render);

    let resizeTimeout: ReturnType<typeof setTimeout>;
    function debouncedResize() {
      clearTimeout(resizeTimeout);
      resizeTimeout = setTimeout(handleResize, 150);
    }

    const removeListeners = [
      on(window, "resize", debouncedResize),
      on(window, "mousemove", handleMouseMove),
      on(document, "visibilitychange", handleVisibilityChange),
    ];

    return () => {
      cancelAnimationFrame(animationId);
      clearTimeout(resizeTimeout);
      for (const remove of removeListeners) remove();
    };
  });
</script>

<canvas
  bind:this={canvas}
  class="pointer-events-none fixed inset-0 z-0 h-full w-full"
  aria-hidden="true"
></canvas>
