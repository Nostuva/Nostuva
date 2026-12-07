(function () {
  const R = NoteScenes, H = R.helpers;
  const option = id => OPTIONS.find(o => o.id === id);
  const variants = { coast: ['coast', 'lake'], library: ['library'], kelp: ['kelp'], station: ['halt', 'valley', 'polder'], wagon: ['carriage'] };
  const tags = { coast: ['outdoor', 'water'], library: ['room', 'window', 'floodable'], kelp: ['ocean', 'water'], station: ['outdoor', 'rail'], wagon: ['interior', 'window', 'travel'] };

  function genericOpen(s, entry) {
    if (s.module.id === 'coast') {
      if (entry.variant === 'lake') return option('c').open(s);
      coastAnchors(s);
      return COAST;
    }
    if (s.module.id === 'library') { s.startLibrary(); return s.theme; }
    if (s.module.id === 'kelp') return option('h').open(s);
    if (s.module.id === 'station') {
      const theme = option('s').first.open(s);
      for (const element of s.els.filter(e => e.type === 'rails')) {
        const frame = element.frame(0, false);
        element.frame = function () { return frame; };
      }
      return theme;
    }
    return option('s').open(s);
  }

  for (const id of Object.keys(variants)) {
    R.registerScene({ id, stub: true, variants: variants[id], stages: ['settled'], settle: 90,
      fixedPoints: id === 'coast' ? ['near left bank', 'far right island'] : id === 'station' ? ['ground under camera'] : id === 'kelp' ? ['ocean narrative'] : ['window'],
      life: 'Inherited live travellers and marks from the previous scene; drift is supplied by the designer module.',
      open: genericOpen,
      state(s) {
        const currentTags = [...tags[id]];
        if (id === 'coast' && s.noteScene.variant === 'lake') currentTags.push('rail');
        const calm = !s.els.some(e => ['ftrain', 'loco', 'train'].includes(e.type) && s.t >= e.born && s.t < s.endAt(e) + e.endDur);
        return { variant: s.noteScene.variant, stage: s.noteScene.stage, tags: currentTags, calm, handover: { scrollSpeed: id === 'wagon' ? -0.034 * s.g.F : 0, phase: s.t } };
      },
      exits(s) { const t = R.state(s).tags; return ['T3', ...(t.includes('outdoor') || t.includes('ocean') ? ['T1'] : []), ...(id === 'library' || id === 'coast' ? ['T2'] : []), ...(t.includes('rail') ? ['T4'] : []), ...(id === 'wagon' ? ['T5'] : [])]; },
    });
  }

  function accepts(id, source, target) {
    if (source.id === target.id) return false;
    if (id === 'T1') return (source.tags.includes('outdoor') || source.tags.includes('ocean')) && target.id === 'library';
    if (id === 'T2') return ['library', 'coast'].includes(source.id) && target.id === 'kelp';
    if (id === 'T4') return source.tags.includes('rail') && target.id === 'wagon';
    if (id === 'T5') return source.id === 'wagon' && target.tags.includes('outdoor');
    return true;
  }

  function exchange({ from, to }) {
    const rank = (e, i) => (i * 0.61803398875 + 0.17) % 1;
    return { duration: 72, render(ctx, p) {
      H.paint(from, ctx, { filter: (e, i) => p < rank(e, i) * 0.8 + 0.1 });
      H.paint(to, ctx, { filter: (e, i) => p >= rank(e, i) * 0.8 + 0.18 });
    } };
  }

  function spatial(id, { from, to }) {
    const g = from.g;
    return { duration: id === 'T2' ? 80 : 48, render(ctx, p) {
      const clip = c => {
        if (id === 'T2') c.rect(0, g.H * (1 - ease(p)), g.W, g.H + 1);
        else H.circle(c, g.W / 2, g.H * 0.48, Math.hypot(g.W, g.H) * ease(p));
      };
      H.paint(from, ctx, { clip: c => H.outside(c, g, clip), rule: 'evenodd' });
      H.paint(to, ctx, { clip });
    } };
  }

  for (const id of ['T1', 'T2', 'T3', 'T4', 'T5']) R.registerTransition({ id, stub: true, accepts: (a, b) => accepts(id, a, b), create: args => id === 'T3' ? exchange(args) : spatial(id, args) });
})();
