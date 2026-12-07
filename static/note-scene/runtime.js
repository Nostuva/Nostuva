(function () {
  const scenes = new Map();
  const transitions = new Map();
  const masks = new WeakMap();
  const disposed = new WeakSet();

  class LiveScene extends Scene {
    buildMask() {
      const cached = masks.get(this.stage);
      if (cached && cached.width === this.canvas.width && cached.height === this.canvas.height && cached.dpr === this.dpr) { this.mask = cached.mask; return; }
      super.buildMask();
      masks.set(this.stage, { mask: this.mask, width: this.canvas.width, height: this.canvas.height, dpr: this.dpr });
    }
    drawOne(element, depth, now, opacity) {
      const cover = element.surfaceCover?.();
      if (!cover || cover.opacity <= 0) return super.drawOne(element, depth, now, opacity);
      const { ctx, g, dpr } = this, b = cover.bounds;
      const left = Math.max(0, Math.floor(b.left - 2)), top = Math.max(0, Math.floor(b.top - 2));
      const right = Math.min(g.W, Math.ceil(b.right + 2)), bottom = Math.min(g.H, Math.ceil(b.bottom + 2));
      const width = right - left, height = bottom - top;
      if (width <= 0 || height <= 0) return super.drawOne(element, depth, now, opacity);
      ctx.save(); ctx.beginPath(); ctx.rect(-1, -1, g.W + 2, g.H + 2); ctx.rect(left, top, width, height); ctx.clip('evenodd');
      super.drawOne(element, depth, now, opacity); ctx.restore();
      const surface = this.surfaceCanvas ??= document.createElement('canvas');
      const pixelWidth = Math.ceil(width * dpr), pixelHeight = Math.ceil(height * dpr);
      if (surface.width !== pixelWidth || surface.height !== pixelHeight) { surface.width = pixelWidth; surface.height = pixelHeight; }
      const paint = surface.getContext('2d');
      paint.setTransform(1, 0, 0, 1, 0, 0); paint.globalCompositeOperation = 'source-over'; paint.globalAlpha = 1;
      paint.clearRect(0, 0, pixelWidth, pixelHeight); paint.setTransform(dpr, 0, 0, dpr, -left * dpr, -top * dpr);
      paint.lineCap = 'round'; paint.lineJoin = 'round';
      this.ctx = paint;
      try { super.drawOne(element, depth, now, opacity); } finally { this.ctx = ctx; }
      paint.globalCompositeOperation = 'destination-out'; paint.fillStyle = `rgba(0,0,0,${cover.opacity})`;
      paint.beginPath(); cover.path(paint); paint.fill(); paint.globalCompositeOperation = 'source-over';
      ctx.drawImage(surface, left, top, width, height);
    }

  }

  function invalidateMasks(stage) { masks.delete(stage); }

  function releaseCanvases(owner) {
    for (const [key, descriptor] of Object.entries(Object.getOwnPropertyDescriptors(owner))) {
      if (key !== 'mask' && descriptor.value instanceof HTMLCanvasElement) { descriptor.value.width = 1; descriptor.value.height = 1; }
    }
  }

  function disposeEffect(effect) {
    if (!effect || disposed.has(effect)) return;
    disposed.add(effect); effect.dispose?.(); releaseCanvases(effect);
  }

  function dispose(scene, retained = new Set()) {
    if (!scene || retained.has(scene) || disposed.has(scene)) return;
    disposed.add(scene);
    for (const child of scene.module?.nestedScenes?.(scene) ?? []) dispose(child, retained);
    scene.module?.dispose?.(scene);
    releaseCanvases(scene);
    Object.defineProperty(scene, 'mask', { value: null, writable: true, configurable: true });
  }

  function registerScene(module) {
    for (const key of ['id', 'variants', 'stages', 'fixedPoints', 'life', 'settle', 'open', 'state', 'exits']) {
      if (module[key] == null) throw new Error(`Scene ${module.id}: missing ${key}`);
    }
    scenes.set(module.id, module);
  }

  function registerTransition(module) {
    if (!module.id || !module.accepts || !module.create) throw new Error('Invalid transition module');
    transitions.set(module.id, module);
  }

  function calmView(scene) {
    if (scene.module.state?.(scene)?.calm === false) return false;
    if (['train', 'ftrain', 'loco'].some(type => scene.alive(type))) return false;
    return (scene.module.nestedScenes?.(scene) ?? []).every(calmView);
  }

  function state(scene) {
    const current = { id: scene.module.id, age: scene.noteScene.age, ...scene.module.state(scene) };
    if (current.calm !== false) current.calm = (scene.module.nestedScenes?.(scene) ?? []).every(calmView);
    return current;
  }

  function open(stage, entry, seed, reducedMotion = false) {
    const module = scenes.get(entry.id);
    if (!module) throw new Error(`Unknown scene ${entry.id}`);
    const canvas = document.createElement('canvas');
    const scene = new LiveScene(stage, canvas, 1, { seed });
    scene.module = module;
    scene.noteScene = {
      age: 0, variant: module.variants.includes(entry.variant) ? entry.variant : module.variants[0], stage: module.stages.includes(entry.stage) ? entry.stage : module.stages[0],
      seed, random: mulberry(seed), reducedMotion, handover: entry.handover ?? {}, opening: entry.opening !== false,
    };
    scene.blank(module.id);
    scene.changeAt = Infinity;
    scene.setTheme(module.open(scene, { ...entry, ...scene.noteScene }));
    if (entry.opening === false || reducedMotion) scene.fastForward(module.settle);
    scene.noteScene.age = 0;
    return scene;
  }

  function advance(scene, dt, drifting = true) {
    scene.noteScene.age += dt;
    if (scene.noteScene.reducedMotion) return;
    scene.step(dt);
    scene.module.update?.(scene, dt, { drifting });
  }

  function paint(scene, ctx, options = {}) {
    const saved = scene.els;
    if (options.filter) scene.els = saved.filter(options.filter);
    try { scene.render(); } finally { scene.els = saved; }
    ctx.save();
    if (options.clip) { ctx.beginPath(); options.clip(ctx, scene.g); ctx.clip(options.rule ?? 'nonzero'); }
    ctx.globalAlpha *= options.alpha ?? 1;
    ctx.drawImage(scene.canvas, 0, 0, scene.g.W, scene.g.H);
    ctx.restore();
  }

  function circle(ctx, x, y, radius) {
    ctx.arc(x, y, Math.max(0.001, radius), 0, TAU);
  }

  function box(ctx, bounds) { ctx.rect(bounds.x, bounds.y, bounds.width, bounds.height); }

  function outside(ctx, g, path) {
    ctx.rect(-1, -1, g.W + 2, g.H + 2);
    path(ctx, g);
  }

  window.NoteScenes = { scenes, transitions, registerScene, registerTransition, state, open, advance, invalidateMasks, dispose, disposeEffect,
    helpers: { paint, circle, box, outside, clamp01, ease, lerp, mulberry, toneOf, ALPHA, INK, L, S, ell, arc, move, fade, traceParts, strokeAll, mapper },
  };
})();
