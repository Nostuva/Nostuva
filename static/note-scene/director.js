(function () {
  const SCENE_HOLD = [170, 285];
  const PLAN_AHEAD = 24;
  const STEP = 1 / 30;
  const CYCLE = {
    coast: { transition: 'T1', scene: 'library' },
    library: { transition: 'T2', scene: 'kelp' },
    kelp: { transition: 'T3', scene: 'station' },
    station: { transition: 'T4', scene: 'wagon' },
    wagon: { transition: 'T5', scene: 'coast' },
  };

  function recordedState(snapshot) {
    const { handover, ...state } = snapshot;
    state.handover = {};
    for (const key of ['scrollSpeed', 'phase', 'landscape']) if (['string', 'number', 'boolean'].includes(typeof handover?.[key])) state.handover[key] = handover[key];
    return state;
  }

  function retainedScenes(roots) {
    const retained = new Set();
    function visit(scene) {
      if (retained.has(scene)) return;
      retained.add(scene);
      for (const child of scene.module?.nestedScenes?.(scene) ?? []) visit(child);
    }
    roots.forEach(visit);
    return retained;
  }

  class Cycle {
    constructor(stages, seed = 868, options = {}) {
      this.stages = stages; this.seed = seed; this.random = mulberry(seed);
      this.reducedMotion = options.reducedMotion ?? matchMedia('(prefers-reduced-motion: reduce)').matches;
      this.elapsed = 0; this.totalChanges = 0; this.ticks = 0; this.pendingTime = 0; this.log = []; this.errors = []; this.waits = {};
      this.serial = 0; this.manual = false; this.change = null;
      this.catalog = this.buildCatalog();
      this.jump(options.id ?? 'coast', options.variant, options.stage, options.opening !== false);
    }
    buildCatalog() {
      const catalog = [];
      for (const module of NoteScenes.scenes.values()) {
        for (const variant of module.variants) for (const stage of module.stages) {
          const entry = { id: module.id, variant, stage, opening: false };
          const states = this.stages.map(viewport => {
            const probe = NoteScenes.open(viewport, entry, this.seed, this.reducedMotion);
            const snapshot = { ...NoteScenes.state(probe) }; delete snapshot.handover;
            NoteScenes.dispose(probe); return snapshot;
          });
          catalog.push({ entry, states });
        }
      }
      return catalog;
    }
    schedule() {
      this.due = this.elapsed + SCENE_HOLD[0] + this.random() * (SCENE_HOLD[1] - SCENE_HOLD[0]);
      this.plan = null; this.retryAt = 0; this.waiting = 'Living and drifting'; this.waitKind = null; this.manual = false;
    }
    jump(id, variant, stage, opening = false) {
      if (!CYCLE[id]) throw new Error(`Unknown cycle scene: ${id}`);
      this.dispose();
      const instanceSeed = this.seed + this.serial++ * 7919;
      this.current = this.stages.map(el => NoteScenes.open(el, { id, variant, stage, opening }, instanceSeed, this.reducedMotion));
      this.schedule();
    }
    dispose() {
      this.change?.effects.forEach(e => { e.finish?.(); NoteScenes.disposeEffect(e); });
      for (const scene of [...(this.current ?? []), ...(this.change?.next ?? [])]) NoteScenes.dispose(scene);
      this.current = []; this.change = null; this.plan = null;
    }
    route() { return CYCLE[this.current[0].module.id]; }
    next() {
      if (this.change) return;
      this.manual = true; this.due = this.elapsed; this.plan = null; this.retryAt = this.elapsed;
      this.prepare();
    }
    prepare() {
      const route = this.route(), transition = NoteScenes.transitions.get(route.transition);
      const sources = this.current.map(NoteScenes.state);
      const available = this.current.every(s => s.module.exits(s).includes(route.transition));
      const targets = available ? this.catalog.filter(item => item.entry.id === route.scene && sources.every((source, i) => transition.accepts(source, item.states[i]))) : [];
      if (!targets.length) {
        this.plan = null; this.waitKind = 'gate';
        this.waiting = route.transition === 'T4' ? 'Waiting for settled rails before the train arrives' : `Waiting for ${route.transition} to be ready`;
        return;
      }
      const target = targets[Math.floor(this.random() * targets.length)];
      this.plan = { id: route.transition, target: target.entry };
      this.waitKind = this.elapsed >= this.due ? 'calm' : null;
      this.waiting = this.elapsed < this.due ? 'Planned; letting the scene live' : 'Waiting for a calm moment';
    }
    planStillOpen() {
      if (!this.plan) return false;
      const transition = NoteScenes.transitions.get(this.plan.id);
      const item = this.catalog.find(x => x.entry.id === this.plan.target.id && x.entry.variant === this.plan.target.variant && x.entry.stage === this.plan.target.stage);
      return item && this.current.every((s, i) => s.module.exits(s).includes(this.plan.id) && transition.accepts(NoteScenes.state(s), item.states[i]));
    }
    start(edge) {
      const snapshots = this.current.map(NoteScenes.state), instanceSeed = this.seed + this.serial++ * 7919;
      const next = this.stages.map((stage, i) => NoteScenes.open(stage, { ...edge.target, handover: snapshots[i].handover, opening: false }, instanceSeed, this.reducedMotion));
      const transition = NoteScenes.transitions.get(edge.id);
      if (!next.every((s, i) => transition.accepts(snapshots[i], NoteScenes.state(s)))) {
        this.errors.push({ at: this.elapsed, message: 'Admission changed', transition: edge.id, from: recordedState(snapshots[0]), to: recordedState(NoteScenes.state(next[0])) });
        next.forEach(scene => NoteScenes.dispose(scene));
        this.plan = null; this.retryAt = this.elapsed + 3; this.waitKind = 'gate'; this.waiting = 'Waiting for the target state to be ready';
        return;
      }
      const effects = next.map((to, i) => transition.create({ from: this.current[i], to, fromState: snapshots[i], toState: NoteScenes.state(to), handover: snapshots[i].handover ?? {}, helpers: NoteScenes.helpers, reducedMotion: this.reducedMotion, seed: instanceSeed }));
      if (effects.some(e => !(e.duration > 0) || !e.render)) throw new Error(`Invalid ${edge.id} effect`);
      this.change = { edge, next, effects, elapsed: 0, duration: Math.max(...effects.map(e => e.duration)) };
      this.log.push({ sequence: ++this.totalChanges, at: this.elapsed, wait: Math.max(0, this.elapsed - this.due), from: recordedState(snapshots[0]), to: recordedState(NoteScenes.state(next[0])), transition: edge.id, duration: this.change.duration, manual: this.manual });
      if (this.log.length > 2048) this.log.shift();
      this.waiting = 'Changing'; this.waitKind = null;
      if (this.reducedMotion) this.complete();
    }
    complete() {
      const c = this.change;
      c.effects.forEach(e => { e.finish?.(); NoteScenes.disposeEffect(e); });
      const retained = retainedScenes(c.next);
      this.current.forEach(scene => NoteScenes.dispose(scene, retained));
      this.current = c.next; this.change = null; this.schedule();
    }
    step(dt) {
      if (!Number.isFinite(dt) || dt < 0 || dt > 0.251) throw new Error(`Cycle step must be 0–0.25 seconds: ${dt}`);
      this.pendingTime += dt;
      while (this.pendingTime + 1e-8 >= STEP) {
        this.pendingTime -= STEP; this.tick(STEP);
        this.recordWait(this.elapsed >= this.due && !this.change ? this.waitKind : null, STEP);
      }
    }
    recordWait(kind, dt) {
      const scene = this.current[0].module.id;
      if (!kind) { this.activeWait = null; return; }
      const row = this.waits[scene] ??= { gate: { total: 0, longest: 0 }, calm: { total: 0, longest: 0 } };
      const same = this.activeWait?.scene === scene && this.activeWait?.kind === kind;
      this.activeWait = { scene, kind, duration: (same ? this.activeWait.duration : 0) + dt };
      row[kind].total += dt; row[kind].longest = Math.max(row[kind].longest, this.activeWait.duration);
    }
    tick(dt) {
      this.elapsed = ++this.ticks * STEP;
      const exitRequested = !this.change && this.elapsed >= this.due && this.planStillOpen();
      for (const scene of this.current) { scene.noteScene.exitRequested = exitRequested; NoteScenes.advance(scene, dt, !this.change); }
      if (this.change) {
        const c = this.change; c.elapsed += dt;
        c.next.forEach((scene, i) => { NoteScenes.advance(scene, dt, false); c.effects[i].update?.(dt); });
        if (c.elapsed >= c.duration) this.complete();
        return;
      }
      if (this.reducedMotion && !this.manual) { this.waiting = 'Reduced motion: a settled, still scene'; this.waitKind = null; return; }
      if (this.elapsed < this.due - PLAN_AHEAD) return;
      if (!this.planStillOpen() && this.elapsed >= this.retryAt) { this.prepare(); this.retryAt = this.elapsed + 3; }
      if (!this.plan || this.elapsed < this.due) return;
      if (!this.reducedMotion && !this.current.every(s => NoteScenes.state(s).calm !== false)) { this.waiting = 'Waiting for a traveller or composition exchange to finish'; this.waitKind = 'calm'; return; }
      if (!this.planStillOpen()) { this.plan = null; return; }
      this.start(this.plan);
    }
    render() {
      this.stages.forEach((stage, i) => {
        if (stage.dataset.renderOff === 'true') return;
        const canvas = stage.querySelector('canvas'), ctx = canvas.getContext('2d');
        if (canvas.width !== stage.clientWidth || canvas.height !== stage.clientHeight) { canvas.width = stage.clientWidth; canvas.height = stage.clientHeight; }
        ctx.clearRect(0, 0, canvas.width, canvas.height);
        if (this.change) {
          const c = this.change, effect = c.effects[i];
          ctx.save();
          try { effect.render(ctx, clamp01(c.elapsed / effect.duration), c.elapsed); } finally { ctx.restore(); }
        } else NoteScenes.helpers.paint(this.current[i], ctx);
      });
    }
    status() {
      return { seed: this.seed, time: Math.round(this.elapsed), scene: NoteScenes.state(this.current[0]),
        next: this.route(), nextIn: Math.max(0, Math.round(this.due - this.elapsed)), waiting: this.waiting,
        plan: this.plan, changing: this.change ? { transition: this.change.edge.id, target: this.change.edge.target.id, progress: this.change.elapsed / this.change.duration } : null,
        changes: this.totalChanges, waits: this.waits, reducedMotion: this.reducedMotion,
        stubs: [...NoteScenes.scenes.values(), ...NoteScenes.transitions.values()].filter(m => m.stub).map(m => m.id) };
    }
  }
  NoteScenes.Cycle = Cycle;
})();
