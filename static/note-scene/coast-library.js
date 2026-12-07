(function () {
  const R = NoteScenes, V = window.VALLEY;

  function groupBy(list, key) {
    const out = {};
    for (const el of list) (out[key(el)] ??= []).push(el);
    return out;
  }

  /* ───────────────────────── S1 coast ─────────────────────────
     One journey of four landscapes. The original coast, mountains rising behind the
     lighthouse, a viaduct and pine headlands over the clear left sky, the mountain
     lake. Fixed points: the near left bank (dune, then pine bank), the far right
     island (lighthouse island, then mountain crag) and the horizon. */
  const STAGES = ['origin', 'early', 'late', 'far'];
  const LAND = [
    { sea: ['island', 'dune'], v: [] },
    { sea: ['island', 'dune'], v: ['hills', 'massif'] },
    { sea: ['island', 'dune'], v: ['hills', 'massif', 'crag', 'headlands', 'viaduct', 'fall'] },
    { sea: [], v: ['hills', 'massif', 'crag', 'headlands', 'viaduct', 'fall', 'reflect', 'mist', 'bank'] },
  ];
  const LAND_NAMES = ['shore', 'ridge', 'railway', 'lake'];
  const ARRIVE = {
    hills: [0, 18, 3], massif: [5, 26, 4],
    crag: [0, 20, 4], headlands: [5, 18, 4], viaduct: [24, 22, 5], fall: [20, 10, 2], reflect: [30, 0, 0, 10], mist: [34, 0, 0, 12],
    bank: [2, 24, 5],
  };
  const LEAVE = { viaduct: [0.2, 6], fall: [1, 6], reflect: [1, 6], mist: [1, 6], headlands: [10, 12], crag: [11, 12], massif: [12.5, 12], hills: [14.5, 12], bank: [3, 12], island: [3, 12], dune: [3, 12] };
  const SEA_GROUP = { island: ['island', 'island-waves', 'circler'], dune: ['dune', 'swash'] };
  const EVENT_SETS = [
    ['cloudC', 'sailboat', 'fishing', 'ferry', 'gulls', 'leaper', 'school', 'flower', 'bee', 'butterfly'],
    ['cloudC', 'sailboat', 'fishing', 'gulls', 'leaper', 'school', 'flower', 'bee', 'butterfly', 'eagle'],
    ['cloudV', 'sailboat', 'gulls', 'leaper', 'school', 'flower', 'bee', 'butterfly', 'eagle', 'train', 'goats', 'rise'],
    ['cloudV', 'eagle', 'canoe', 'rise', 'train', 'goats'],
  ];
  const FIRSTS = { eagle: 12, train: 22, goats: 28, canoe: 16, rise: 8, cloud: 6 };
  const PHONE_LAND = [
    { sea: ['island', 'dune'], v: [] },
    { sea: ['island', 'dune'], v: ['hills', 'massif'] },
    { sea: ['dune'], v: ['hills', 'massif', 'crag', 'headlands', 'viaduct'] },
    { sea: [], v: ['hills', 'massif', 'crag', 'headlands', 'viaduct', 'bank'] },
  ];
  const PHONE_EVENTS = [
    ['cloudC', 'sailboat', 'fishing', 'gulls', 'leaper', 'flower', 'butterfly'],
    ['cloudC', 'sailboat', 'gulls', 'leaper', 'flower', 'eagle'],
    ['cloudV', 'sailboat', 'gulls', 'flower', 'eagle', 'train', 'goats'],
    ['cloudV', 'eagle', 'canoe', 'rise', 'train', 'goats'],
  ];
  const TRAVELLERS = ['sailboat', 'fishing', 'ferry', 'canoe', 'train', 'goats', 'eagle', 'gulls'];
  const VIEW_TRAVELLERS = ['sailboat', 'gulls', 'car', 'tram', 'walker', 'sparrows', 'flutter'];
  const landsOf = g => (g.portrait ? PHONE_LAND : LAND);

  const PORTRAIT_HY = 0.44;

  function phoneGeom(g, hYf, u) {
    const hY = g.H * hYf, near = g.camH * g.F;
    return { ...g, hY, u, yOnWater: z => hY + near / z, yAt: (z, h) => hY + ((g.camH - h) * g.F) / z, zAtY: y => near / (y - hY) };
  }

  function rescale(frame, ax, ay, bx, by, sc, keepK) {
    return (age, tracing) => {
      const f = frame(age, tracing);
      return f && { ...f, x: bx + (f.x - ax) * sc, y: by + (f.y - ay) * sc, k: keepK ? f.k : f.k * sc };
    };
  }

  function landBand(s) {
    const g = s.g, I = s.island ?? placeIsland(g);
    return [g.zAtY(I.y + 0.5 * I.k) - 0.5, I.z + 1.5];
  }

  function offLand(ev) {
    return { ...ev, spawn(s) {
      const [lo, hi] = landBand(s), near = s.g.portrait ? 80 : 0;
      for (let i = 0; i < 8; i++) { const el = ev.spawn(s); if (!el || (!(el.z >= lo && el.z <= hi) && el.z >= near)) return el; }
      return null;
    } };
  }

  function solo(ev, types, room = 1) {
    return { ...ev, max: () => 1, spawn: s => (types.reduce((n, t) => n + s.alive(t), 0) >= room ? null : ev.spawn(s)) };
  }

  function withFrame(ev, wrap) {
    return { ...ev, spawn(s) { const el = ev.spawn(s); if (el) el.frame = wrap(s, el, el.frame); return el; } };
  }

  function lowSky(ev, band, scale = 1) {
    return withFrame(ev, (s, el, frame) => {
      const [lo, hi] = band(s.g), y = lerp(lo, hi, frac(Math.abs(el.cx ?? 0) * 0.0137 + 0.31));
      return (age, tracing) => ({ ...frame(age, tracing), y, k: scale });
    });
  }

  const portraitSky = g => [0.1 * g.H, g.hY - 0.12 * g.H];

  function lowEagle(ev) {
    return withFrame(ev, (s, el, frame) => {
      const g = s.g, dy = g.hY - 0.22 * g.H - g.yAt(520, g.camH + 0.27 * 520);
      return (age, tracing) => { const f = frame(age, tracing); return { ...f, y: f.y + dy }; };
    });
  }

  function clockwise(poly) {
    let a = 0;
    for (let i = 0; i < poly.length; i++) { const [x0, y0] = poly[i], [x1, y1] = poly[(i + 1) % poly.length]; a += x0 * y1 - x1 * y0; }
    return a >= 0 ? poly : poly.slice().reverse();
  }

  function goatHull(parts) {
    const hull = [];
    for (let i = 0; i + 13 < parts.length; i += 14) {
      const c = parts.slice(i, i + 14);
      hull.push(clockwise([...c[0].pts, ...c[3].pts, ...c[1].pts.slice().reverse(), ...c[2].pts.slice().reverse()]), clockwise([...c[4].pts, ...c[6].pts, ...c[5].pts.slice().reverse()]));
    }
    return hull;
  }

  function trainHull(parts) {
    const hull = [];
    parts.forEach((c, i) => {
      const p = c.pts, closed = p.length >= 5 && p[0][0] === p.at(-1)[0] && p[0][1] === p.at(-1)[1];
      const outline = i === 3 ? [...p, [p[0][0], p.at(-1)[1]]] : p;
      if ((c.a ?? 1) > 0.5 && (closed || i === 1 || i === 3)) hull.push(clockwise(outline.map(([x, y]) => [x, y > -1 ? -0.2 : y])));
    });
    return hull;
  }

  function trainGlass(parts) {
    return parts.filter(c => c.pts.length === 2 && (c.a ?? 1) > 0.3 && c.pts[0][1] === -3.1 && c.pts[1][1] === -3.1).map(c => { const [[xa], [xb]] = c.pts; return [[xa, -3.1], [xb, -3.1], [xb, -2.35], [xa, -2.35]]; });
  }

  function hulled(ev, of, glass) {
    return withFrame(ev, (s, el, frame) => (age, tracing) => { const f = frame(age, tracing); return f && { ...f, hull: of(f.parts), ...(glass ? { holes: glass(f.parts) } : {}) }; });
  }

  const FISHING_GLASS = [[[-2.0, -2.4], [-0.8, -2.4], [-0.8, -1.8], [-2.0, -1.8]]];

  function glazed(ev, holes) {
    return withFrame(ev, (s, el, frame) => (age, tracing) => { const f = frame(age, tracing); return f && { ...f, holes }; });
  }

  function convex(points) {
    const p = points.slice().sort((a, b) => a[0] - b[0] || a[1] - b[1]), cross = (o, a, b) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    const half = list => { const out = []; for (const q of list) { while (out.length >= 2 && cross(out.at(-2), out.at(-1), q) <= 0) out.pop(); out.push(q); } out.pop(); return out; };
    return [...half(p), ...half(p.slice().reverse())];
  }

  const FLOWER_HULLS = FLOWER_DESIGNS.map((d, i) => [convex(d.parts.slice(i === 3 ? 3 : 2).flatMap(c => c.pts))]);

  function flowerHull(ev) {
    return withFrame(ev, (s, el, frame) => {
      const hull = FLOWER_HULLS[FLOWER_DESIGNS.findIndex(d => d.parts === frame(0, true).parts)];
      return (age, tracing) => ({ ...frame(age, tracing), hull });
    });
  }

  function cragGoats(ev) {
    return { ...ev, spawn(s) { const el = ev.spawn(s); if (el && s.vz.cragEl) el.z = s.vz.cragEl.z - 0.5; return el; } };
  }

  const standing = (s, el) => !!el && s.t >= el.born + el.trace + 1 && s.endAt(el) === Infinity;

  function eventTable(g) {
    const v = V.theme(V.FIRST).events, c = COAST.events;
    const table = {
      ...c, cloudC: c.cloud, cloudV: v.cloud, eagle: v.eagle, flower: flowerHull(c.flower),
      sailboat: offLand(c.sailboat), fishing: offLand(glazed(c.fishing, FISHING_GLASS)), leaper: offLand(c.leaper), school: offLand(c.school),
      canoe: offLand(v.canoe), rise: offLand(v.rise),
      train: hulled({ ...v.train, spawn: s => (!s.noteScene.exitRequested && standing(s, s.vz.viaEl) && standing(s, s.cd.groups.headlands?.[0]) ? v.train.spawn(s) : null) }, trainHull, trainGlass),
      goats: hulled(cragGoats({ ...v.goats, spawn: s => (!s.noteScene.exitRequested && standing(s, s.vz.cragEl) ? v.goats.spawn(s) : null) }), goatHull),
    };
    return g.portrait ? phoneEvents(table, g.W > 600 ? 2 : 1) : table;
  }

  function phoneEvents(table, room) {
    const out = {};
    for (const [key, ev] of Object.entries(table)) out[key] = TRAVELLERS.includes(key) ? solo(ev, TRAVELLERS, room) : { ...ev, max: () => 1 };
    out.cloudC = lowSky(table.cloudC, portraitSky, 0.75);
    out.cloudV = lowSky(table.cloudV, portraitSky, 0.8);
    out.eagle = solo(lowEagle(table.eagle), TRAVELLERS, room);
    return out;
  }

  function setEvents(s, land, soon) {
    const table = eventTable(s.g), events = {};
    for (const key of (s.g.portrait ? PHONE_EVENTS : EVENT_SETS)[land]) {
      const type = key.startsWith('cloud') ? 'cloud' : key;
      events[type] = table[key];
      if (soon && !(type in s.theme.events)) s.next[type] = s.t + (FIRSTS[type] ?? 10) + s.cd.random() * 8;
    }
    s.theme = { ...s.theme, events };
  }

  function captureCoast(s) {
    const list = [], cap = Object.create(s);
    cap.add = el => { list.push(el); return el; };
    coastAnchors(cap);
    const out = { list, island: cap.island, dune: cap.dune };
    return s.g.portrait ? phoneSea(s.g, out) : out;
  }

  function phoneSea(g, cap) {
    const I = cap.island, k = 0.0068 * g.H, J = { x: 0.6 * g.W, y: g.hY + g.camH * k, k, z: g.F / k }, sc = k / I.k, dz = J.z - I.z;
    let circlers = 0;
    const list = cap.list.filter(el => el.type !== 'circler' || circlers++ === 0);
    for (const el of list) {
      if (el.type === 'island' || el.type === 'island-waves') { el.frame = rescale(el.frame, I.x, I.y, J.x, J.y, sc, false); el.z += dz; }
      if (el.type === 'circler') { const zAt = el.zAt; el.frame = rescale(el.frame, I.x, I.y, J.x, J.y, sc, true); el.zAt = age => zAt(age) + dz; }
      if (el.type === 'dune') el.frame = phoneDune(g);
      if (el.type === 'swell') el.frame = quietSwell(g, 13, g.W > 600 ? 2 : 3);
    }
    return { ...cap, list, island: J };
  }

  function tuftsAlong(top, spots, seed) {
    const r = mulberry(seed), list = [];
    for (const [bx, n, sz] of spots) {
      const by = yOn(top, bx) + 0.6;
      for (let j = 0; j < n; j++) list.push({ bx: bx + j * 0.42 - n * 0.2, by, len: (6 + r() * 5.5) * sz, lean: 0.15 + r() * 0.5, ph: r() * TAU });
    }
    return t => list.map(b => {
      const sw = t == null ? 0 : Math.sin(t * 0.8 + b.ph * 0.3 + b.bx * 0.15) * 0.06 + Math.sin(t * 2.1 + b.ph) * 0.015, lx = (b.lean + sw) * b.len;
      return S([b.bx, b.by], [b.bx + lx * 0.3, b.by - b.len * 0.55], [b.bx + lx, b.by - b.len * (1 - b.lean * 0.25)]);
    });
  }

  function phoneDune(g) {
    const still = slips([{ pts: DUNE.topPts }, fade(S([3, -33], [11, -34], [19, -31.5]), 0.6), fade(S([9, -22], [18, -22.5], [27, -19]), 0.5)], 401, 0.5);
    const blades = tuftsAlong(DUNE.top, [[6, 5, 0.85], [36, 4, 0.7]], 402);
    return (age, tracing) => ({ parts: [...still, ...blades(tracing ? null : age)], x: 0, y: g.H, k: g.u, hull: DUNE.hull });
  }

  function quietSwell(g, seed, keep) {
    const marks = swellMarks(g, seed).filter((m, i) => i % keep === 0);
    return age => {
      const parts = [];
      for (const m of marks) {
        const x = ((m.x + m.drift * age) % (g.W + 80)) - 40, b = 0.5 + 0.5 * Math.sin(age * m.w + m.ph), l = m.len;
        if (b < 0.08) continue;
        const pts = m.near ? catmull([[x - l / 2, m.y], [x - l / 4, m.y - l * 0.07], [x, m.y], [x + l / 4, m.y + l * 0.05], [x + l / 2, m.y]]) : [[x - l / 2, m.y], [x, m.y + l * 0.04], [x + l / 2, m.y]];
        parts.push({ pts, a: b * toneOf(m.z) * 0.9 });
      }
      return { parts, x: 0, y: 0, k: 1, tone: 1 };
    };
  }

  function pineOf(x, y, h, w, n, r) {
    const yy = i => y - h * (0.16 + (0.84 * i) / n), tips = Array.from({ length: n }, (_, i) => w * (1 - (0.74 * i) / n) * (0.88 + 0.24 * r()));
    const left = [], right = [];
    for (let i = 0; i < n; i++) {
      left.push([x - tips[i], yy(i)]); right.push([x + tips[i], yy(i)]);
      if (i < n - 1) { const nx = tips[i] * (0.28 + 0.12 * r()), ny = yy(i + 1) + (yy(i) - yy(i + 1)) * 0.1; left.push([x - nx, ny]); right.push([x + nx, ny]); }
    }
    const outline = [...left, [x, y - h], ...right.reverse()], parts = [{ pts: outline }, L([x, y], [x, yy(0)]), fade(S([x - tips[0], yy(0)], [x, yy(0) + h * 0.035], [x + tips[0], yy(0)]), 0.6)];
    for (let i = 0; i < n; i++) for (const sg of [-1, 1]) { const top = yy(i + 1), base = yy(i); parts.push(fade(S([x, top + (base - top) * 0.12], [x + sg * tips[i] * 0.5, base - (base - top) * 0.45], [x + sg * tips[i] * 0.95, base]), 0.5)); }
    return { parts, hull: outline };
  }

  const BANK_TOP = [[-3, -30], [2, -33.5], [8, -35.2], [14, -33.6], [20, -30.2], [26, -25.6], [32, -20.2], [38, -14.8], [44, -9.8], [50, -5.8], [56, -3], [62, -1.2], [68, -0.3]];

  function phoneBank(g) {
    const tp = catmull(BANK_TOP), r = mulberry(211), parts = [{ pts: tp }], hull = [[...tp, [68, 3], [-3, 3]]];
    for (const [x, h] of [[12, 64], [28, 40]]) { const p = pineOf(x, yOn(tp, x) + 0.8, h, h * 0.23, 5, r); parts.push(...p.parts); hull.push(p.hull); }
    const still = slips(parts, 402, 0.3), blades = tuftsAlong(BANK_TOP, [[38, 5, 0.5], [52, 4, 0.4]], 212);
    return (age, tracing) => ({ parts: [...still, ...blades(tracing ? null : age)], x: 0, y: g.H, k: g.u, hull, tone: 1 });
  }

  function farShape(frame, g, sc, alpha) {
    const fr = rescale(frame, g.W / 2, g.hY, g.W / 2, g.hY, sc, false);
    return (age, tracing) => { const f = fr(age, tracing); return { ...f, parts: f.parts.filter(c => c.core), alpha }; };
  }

  function phoneValley(s, set) {
    const g = s.g, C = s.vz.crag, Vg = s.vz.via;
    set.hills.frame = farShape(set.hills.frame, g, 0.85, 0.85);
    set.massif.frame = farShape(set.massif.frame, g, 0.85, 0.7);
    set.bank.frame = phoneBank(g);
    C.k = 0.008 * g.H; C.ox = 0.985 * g.W; C.oy = g.hY + g.camH * C.k; set.crag.z = g.F / C.k;
    Vg.k = 0.0016 * g.H; Vg.cx = 0.38 * g.W; Vg.y0 = g.hY + g.camH * Vg.k; Vg.z = g.F / Vg.k; set.viaduct.z = Vg.z; set.headlands.z = Vg.z + 2;
    return set;
  }

  function seaPlace(s, names, T0, retimed) {
    const wanted = names.flatMap(n => SEA_GROUP[n]), copies = new Map(), out = [];
    const base = retimed ? Math.min(...s.cd.coast.list.filter(p => wanted.includes(p.type)).map(p => p.born)) : 0;
    for (const proto of s.cd.coast.list) {
      if (!wanted.includes(proto.type)) continue;
      const el = { ...proto, born: T0 + (retimed ? proto.born - base : proto.born) };
      copies.set(proto, el);
      out.push(el);
    }
    for (const el of out) if (el.parentOf) el.parentOf = copies.get(el.parentOf) ?? el.parentOf;
    for (const el of out) {
      s.add(el);
      (s.cd.groups[el.type === 'dune' || el.type === 'swash' ? 'dune' : 'island'] ??= []).push(el);
      if (el.type === 'dune') s.dune = el;
    }
  }

  function seaWater(s) {
    for (const proto of s.cd.coast.list) if (proto.type === 'horizon' || proto.type === 'swell') s.add({ ...proto });
  }

  function valleyPlace(s, key, T0) {
    const d = s.cd.set[key], [born, trace, pens, fadeIn] = ARRIVE[key];
    const el = s.add({ type: d.type, z: key === 'bank' ? 3 : d.z, born: T0 + born, trace, pens, frame: d.frame, ...(fadeIn ? { fadeIn } : {}) });
    (s.cd.groups[key] ??= []).push(el);
    if (key === 'crag') s.vz.cragEl = el;
    if (key === 'viaduct') s.vz.viaEl = el;
    return el;
  }

  function placeLandscape(s, land, T0) {
    const spec = landsOf(s.g)[land];
    if (spec.sea.length) seaPlace(s, spec.sea, T0, false);
    for (const key of spec.v) valleyPlace(s, key, T0 + 10);
  }

  function coastOpen(s, entry) {
    const idx = Math.max(0, STAGES.indexOf(entry.stage)), dir = entry.variant === 'lake' ? -1 : 1, land = dir > 0 ? idx : 3 - idx;
    if (s.g.portrait) s.g = phoneGeom(s.g, PORTRAIT_HY, Math.min(s.g.u, 0.0056 * s.g.H));
    s.cd = { dir, land, xchg: null, clock: 0, groups: {}, random: mulberry((entry.seed ^ 0xc0a57) >>> 0), coast: captureCoast(s), set: V.anchorSet(s) };
    if (s.g.portrait) phoneValley(s, s.cd.set);
    s.cd.nextAt = 48 + s.cd.random() * 28;
    s.island = s.cd.coast.island;
    seaWater(s);
    placeLandscape(s, land, 0);
    s.setTheme({ id: 'coast', name: 'Coast', events: {} });
    setEvents(s, land, false);
    return s.theme;
  }

  function startExchange(s) {
    const c = s.cd;
    if (c.land === 0) c.dir = 1; else if (c.land === 3) c.dir = -1;
    const to = c.land + c.dir, T0 = s.t + 0.2, leaving = [], arriving = [];
    const was = landsOf(s.g)[c.land], next = landsOf(s.g)[to];
    for (const n of was.sea) if (!next.sea.includes(n)) leaving.push(n);
    for (const n of next.sea) if (!was.sea.includes(n)) arriving.push(n);
    for (const k of was.v) if (!next.v.includes(k)) leaving.push(k);
    for (const k of next.v) if (!was.v.includes(k)) arriving.push(k);
    let end = T0 + 6;
    for (const name of leaving) {
      const [after, span] = LEAVE[name] ?? [3, 12];
      for (const el of c.groups[name] ?? []) {
        const delay = after + c.random(), dur = span + c.random() * 2;
        s.retire(el, T0 + delay, dur, 'fade');
        end = Math.max(end, T0 + delay + dur);
      }
      c.groups[name] = [];
      if (name === 'dune') s.dune = null;
    }
    if (leaving.includes('dune')) for (const e of s.els) if (['flower', 'bee', 'butterfly', 'school', 'leaper'].includes(e.type)) { e.endAt = Math.min(s.endAt(e), T0 + 2 + c.random() * 6); e.endDur = 5; }
    for (const name of arriving) {
      if (name === 'island' || name === 'dune') { seaPlace(s, [name], T0 + 3, true); end = Math.max(end, T0 + 3 + 40); }
      else { const el = valleyPlace(s, name, T0 + 3); end = Math.max(end, el.born + el.trace + (el.fadeIn ?? 0)); }
    }
    setEvents(s, to, true);
    c.xchg = { to, end: end + 3 };
  }

  function coastUpdate(s, dt, { drifting }) {
    const c = s.cd;
    c.clock += dt;
    if (c.xchg) {
      if (s.t >= c.xchg.end) {
        c.land = c.xchg.to; c.xchg = null;
        if (c.land === 3 || c.land === 0) c.dir = c.land === 3 ? -1 : 1;
        c.nextAt = c.clock + 40 + c.random() * 35;
      }
      return;
    }
    if (drifting && !s.noteScene.exitRequested && c.clock >= c.nextAt && s.alive('train') === 0 && s.alive('goats') === 0) startExchange(s);
  }


  /* ───────────────────────── shared drawing helpers ───────────────────────── */
  const sway = (t, ph, amp) => (t == null ? 0 : amp * Math.sin(t * 0.7 + ph));
  const closedBlob = (cx, cy, r, ph, t, amp, n = 11) => ({
    ...{ pts: catmull(Array.from({ length: n }, (_, i) => {
      const a = (i / n) * TAU, rad = r * (0.9 + 0.12 * Math.sin(i * 2.3 + ph));
      return [cx + Math.cos(a) * rad * 1.08 + sway(t, ph + i * 0.4, amp), cy + Math.sin(a) * rad * 0.92];
    }), true) },
  });

  function roundTree(x, y, h, t, ph, withLeaves = true) {
    const r = h * 0.3, cy = y - h + r * 0.55, parts = [];
    parts.push(S([x, y], [x - h * 0.01, y - h * 0.3], [x, y - h * 0.58]), S([x, y - h * 0.48], [x - h * 0.08, y - h * 0.58], [x - h * 0.12, y - h * 0.66]));
    const blob = closedBlob(x, cy, r, ph, t, h * 0.012);
    parts.push(blob);
    if (withLeaves) for (let i = 0; i < 3; i++) parts.push(fade(arc(x + (i - 1) * r * 0.5 + sway(t, ph + i, h * 0.01), cy + (i % 2 ? 0.2 : -0.25) * r, r * 0.33, r * 0.2, Math.PI * 1.05, Math.PI * 1.9, 8), 0.5));
    return { parts, hull: [blob.pts, [[x - h * 0.02, y], [x + h * 0.02, y], [x + h * 0.012, y - h * 0.5], [x - h * 0.012, y - h * 0.5]]] };
  }

  function coneTree(x, y, h, t, ph) {
    const w = h * 0.2, n = 4, parts = [], tiers = [];
    for (let i = 0; i < n; i++) {
      const top = y - h * (0.2 + (0.8 * (i + 1)) / n), base = y - h * (0.2 + (0.8 * i) / n), ww = w * (1 - i * 0.2) + sway(t, ph + i, w * 0.02);
      parts.push(S([x - ww, base], [x - ww * 0.4, (top + base) / 2 + h * 0.01], [x, top]), S([x, top], [x + ww * 0.4, (top + base) / 2 + h * 0.01], [x + ww, base]), S([x - ww, base], [x, base + h * 0.02], [x + ww, base]));
      tiers.push([[x - ww, base], [x, top], [x + ww, base]]);
    }
    parts.push(L([x, y], [x, y - h * 0.2]));
    return { parts, hull: tiers };
  }

  function person(t, kind, ph) {
    const swing = Math.sin(t * 4.6 + ph) * 0.2, bob = Math.abs(Math.sin(t * 4.6 + ph)) * 0.015, parts = [];
    const hem = kind === 'long' ? -0.18 : -0.62, wid = kind === 'long' ? 0.42 : 0.34;
    parts.push(ell(0, -1.63 + bob, 0.1, 0.12, 10));
    parts.push(S([-0.2, -1.46 + bob], [-0.27, -1.1], [-wid, hem]), S([0.2, -1.46 + bob], [0.27, -1.1], [wid, hem]), S([-0.2, -1.46 + bob], [0, -1.52 + bob], [0.2, -1.46 + bob]), S([-wid, hem], [0, hem + 0.05 + 0.03 * swing], [wid, hem]));
    if (kind !== 'long') parts.push(L([-0.1, -0.6], [-0.1 + swing, 0]), L([0.1, -0.6], [0.1 - swing, 0]));
    else parts.push(L([-0.08, hem + 0.04], [-0.08 + swing * 0.6, 0]), L([0.08, hem + 0.04], [0.08 - swing * 0.6, 0]));
    parts.push(fade(S([-0.2, -1.42], [-0.28, -1.05], [-0.22 - swing * 0.3, -0.88]), 0.7), fade(S([0.2, -1.42], [0.28, -1.05], [0.22 + swing * 0.3, -0.88]), 0.7));
    if (kind === 'hat') parts.push(ell(0, -1.74 + bob, 0.21, 0.035, 12), S([-0.1, -1.74 + bob], [0, -1.86 + bob], [0.1, -1.74 + bob]));
    if (kind === 'umbrella') parts.push(arc(0.08, -2.0 + bob, 0.62, 0.3, Math.PI, TAU, 14), S([0.08, -2.0 + bob], [0.12, -1.7], [0.2, -1.4]), L([0.08, -2.3 + bob], [0.08, -2.34 + bob]));
    return parts;
  }

  function personHull(t, kind, ph) {
    const swing = Math.sin(t * 4.6 + ph) * 0.2, bob = Math.abs(Math.sin(t * 4.6 + ph)) * 0.015, hem = kind === 'long' ? -0.18 : -0.62, wid = kind === 'long' ? 0.42 : 0.34;
    const legs = kind === 'long' ? [[-0.08, hem + 0.04, -0.08 + swing * 0.6], [0.08, hem + 0.04, 0.08 - swing * 0.6]] : [[-0.1, -0.6, -0.1 + swing], [0.1, -0.6, 0.1 - swing]];
    const out = [ell(0, -1.63 + bob, 0.1, 0.12, 10).pts, [[-0.2, -1.46 + bob], [0, -1.52 + bob], [0.2, -1.46 + bob], [0.27, -1.1], [wid, hem], [0, hem + 0.05], [-wid, hem], [-0.27, -1.1]]];
    for (const [a, y, b] of legs) out.push([[a - 0.035, y], [a + 0.035, y], [b + 0.035, 0], [b - 0.035, 0]]);
    if (kind === 'hat') out.push(ell(0, -1.74 + bob, 0.21, 0.035, 12).pts, [[-0.1, -1.74 + bob], [0, -1.85 + bob], [0.1, -1.74 + bob]]);
    if (kind === 'umbrella') out.push(arc(0.08, -2.0 + bob, 0.62, 0.3, Math.PI, TAU, 14).pts);
    return out.map(clockwise);
  }

  const SOLE = -0.4;

  function yOnCurve(curve, x, fallback) {
    for (let i = 1; i < curve.length; i++) { const [p, q] = [curve[i - 1], curve[i]]; if ((x - p[0]) * (x - q[0]) <= 0) return lerp(p[1], q[1], (x - p[0]) / (q[0] - p[0] || 1)); }
    return fallback;
  }

  function pane(curve, xa, xb, belt) {
    const top = [[xa, yOnCurve(curve, xa, belt)], ...curve.filter(([x]) => x > xa && x < xb), [xb, yOnCurve(curve, xb, belt)]];
    return [...top, ...(belt - top.at(-1)[1] > 0.01 ? [[xb, belt]] : []), ...(belt - top[0][1] > 0.01 ? [[xa, belt]] : [])];
  }

  const closedPart = poly => ({ pts: [...poly, poly[0]] });

  function carShape(o) {
    const crown = catmull(o.top), x0 = o.top[0][0], x1 = o.top.at(-1)[0], arch = x => arc(x, SOLE, o.arch, o.arch * 0.95, 0, -Math.PI, 10).pts;
    const under = [...arch(o.wheels[1]), ...arch(o.wheels[0])], glass = catmull(o.glass), panes = o.panes.map(([xa, xb]) => pane(glass, xa, xb, o.belt));
    const tyres = o.wheels.map(x => ell(x, -o.tyre, o.tyre, o.tyre, 16)), hubs = o.wheels.map(x => fade(ell(x, -o.tyre, o.tyre * 0.42, o.tyre * 0.42, 10), 0.7));
    return {
      parts: [{ pts: crown }, L([x1, SOLE], ...under, [x0, SOLE]), ...panes.map(closedPart), ...tyres, ...hubs, ...o.trim],
      hull: [[...crown, ...under], ...tyres.map(t => t.pts)],
      holes: panes,
    };
  }

  const CARS = [
    carShape({
      top: [[-2.36, -0.4], [-2.44, -0.62], [-2.34, -0.84], [-1.85, -0.98], [-1.1, -1.24], [-0.45, -1.42], [0.12, -1.44], [0.45, -1.34], [0.95, -1.02], [1.7, -0.92], [2.28, -0.8], [2.44, -0.6], [2.36, -0.4]],
      wheels: [-1.48, 1.46], arch: 0.43, tyre: 0.33, belt: -1.04,
      glass: [[-1.24, -1.04], [-0.8, -1.25], [-0.35, -1.35], [0.1, -1.36], [0.42, -1.27], [0.78, -1.04]], panes: [[-1.24, -0.62], [-0.52, 0.78]],
      trim: [fade(S([-2.4, -0.74], [0, -0.78], [2.42, -0.7]), 0.5), fade(L([-0.57, -1.02], [-0.53, -0.46]), 0.45), fade(L([0.86, -0.98], [0.89, -0.46]), 0.45), L([-0.36, -0.88], [-0.2, -0.88]), ell(2.3, -0.7, 0.07, 0.1, 8), L([-2.41, -0.66], [-2.37, -0.82]), fade(S([1.0, -0.97], [1.7, -0.87], [2.28, -0.77]), 0.35)],
    }),
    carShape({
      top: [[-2.4, -0.4], [-2.47, -0.66], [-2.38, -0.92], [-1.95, -1.02], [-1.4, -1.06], [-1.05, -1.42], [-0.55, -1.58], [0.25, -1.58], [0.62, -1.46], [1.05, -1.1], [1.75, -1.0], [2.3, -0.88], [2.48, -0.66], [2.42, -0.4]],
      wheels: [-1.5, 1.48], arch: 0.44, tyre: 0.34, belt: -1.12,
      glass: [[-1.2, -1.12], [-0.95, -1.38], [-0.6, -1.49], [0.2, -1.5], [0.55, -1.38], [0.9, -1.12]], panes: [[-1.2, -0.17], [-0.07, 0.9]],
      trim: [fade(S([-2.44, -0.8], [0, -0.82], [2.46, -0.78]), 0.5), fade(L([-0.12, -1.1], [-0.12, -0.46]), 0.45), fade(L([-1.22, -1.08], [-1.12, -0.46]), 0.45), fade(L([0.98, -1.06], [1.0, -0.46]), 0.45), L([-0.42, -0.94], [-0.27, -0.94]), L([0.6, -0.94], [0.75, -0.94]), ell(2.36, -0.74, 0.07, 0.1, 8), L([-2.45, -0.7], [-2.41, -0.88])],
    }),
    carShape({
      top: [[-1.9, -0.4], [-2.0, -0.62], [-1.86, -0.95], [-1.35, -1.36], [-0.6, -1.6], [0.1, -1.62], [0.7, -1.42], [1.25, -1.0], [1.75, -0.84], [1.96, -0.62], [1.9, -0.4]],
      wheels: [-1.2, 1.18], arch: 0.4, tyre: 0.31, belt: -1.08,
      glass: [[-1.3, -1.08], [-1.05, -1.33], [-0.55, -1.5], [0.05, -1.52], [0.55, -1.36], [0.95, -1.08]], panes: [[-1.3, -0.52], [-0.42, 0.95]],
      trim: [fade(S([-1.98, -0.76], [0, -0.82], [1.94, -0.74]), 0.5), fade(L([-0.47, -1.06], [-0.44, -0.46]), 0.45), fade(L([0.98, -1.02], [1.0, -0.46]), 0.45), L([-0.3, -0.92], [-0.16, -0.92]), ell(1.66, -0.86, 0.1, 0.12, 8), L([-1.96, -0.7], [-1.92, -0.86])],
    }),
  ];

  const TRAM = (() => {
    const body = catmull([[-6.2, -0.72], [-6.42, -1.6], [-6.38, -2.7], [-6.05, -3.35], [-5.4, -3.5], [5.4, -3.5], [6.05, -3.35], [6.38, -2.7], [6.42, -1.6], [6.2, -0.72]]);
    const roof = [[-4.4, -3.48], [-4.2, -3.78], [4.2, -3.78], [4.4, -3.48]], wheels = [-4.3, -3.4, 3.4, 4.3].map(x => ell(x, -0.37, 0.36, 0.36, 12));
    const panes = Array.from({ length: 6 }, (_, i) => { const x = -5.2 + i * 1.95; return [[x, -1.55], ...arc(x + 0.675, -2.62, 0.675, 0.3, Math.PI, TAU, 8).pts, [x + 1.35, -1.55]]; });
    const parts = [{ pts: [...body, body[0]] }, L(...roof), fade(L([-6.38, -1.15], [6.38, -1.15]), 0.6), fade(L([-6.2, -3.1], [6.2, -3.1]), 0.6), ...panes.map(closedPart), ...wheels];
    parts.push(L([-4.9, -0.55], [-2.8, -0.55]), L([2.8, -0.55], [4.9, -0.55]), L([-0.6, -3.78], [0.2, -4.35], [1.0, -3.78]), L([-0.4, -4.35], [0.8, -4.35]));
    return { parts, hull: [body, roof, ...wheels.map(w => w.pts)], holes: panes };
  })();

  function lampPost(x, y, h) {
    return [L([x, y], [x, y - h]), S([x, y - h], [x + h * 0.03, y - h * 1.07], [x + h * 0.12, y - h * 1.06]), ell(x + h * 0.14, y - h * 1.02, h * 0.04, h * 0.05, 8), ell(x, y, h * 0.04, h * 0.012, 8), L([x - h * 0.02, y - h * 0.3], [x + h * 0.02, y - h * 0.3])];
  }

  /* ───────────────────────── window views ───────────────────────── */
  function archGeom(cx, ww, top, sill) {
    const rise = Math.min(ww / 2, (sill - top) * 0.33), spring = top + rise, t = ww * 0.03, x0 = cx - ww / 2, x1 = cx + ww / 2;
    const archY = (x, grow = 0) => spring - (rise + grow) * Math.sqrt(clamp01(1 - ((x - cx) / (ww / 2 + grow)) ** 2));
    const opening = [[x0, sill], ...arc(cx, spring, ww / 2, rise, Math.PI, TAU, 48).pts, [x1, sill]];
    return { ww, cx, top, sill, rise, spring, t, x0, x1, archY, opening };
  }

  const winGeom = g => (g.portrait ? archGeom(0.42 * g.W, 0.52 * g.W, 0.08 * g.H, 0.8 * g.H) : windowGeom(g));
  const viewSky = g => { const w = winGeom(g); return [w.spring - 0.012 * g.H, g.hY - 0.022 * g.H]; };

  function viewEvents(g, events) {
    if (!g.portrait) return events;
    const out = {};
    for (const [key, ev] of Object.entries(events)) out[key] = key === 'cloud' ? lowSky({ ...ev, max: () => 1 }, viewSky, 0.55) : VIEW_TRAVELLERS.includes(key) ? solo(ev, VIEW_TRAVELLERS) : { ...ev, max: () => 1 };
    return out;
  }

  function viewBox(g) {
    const w = winGeom(g);
    return { x0: w.x0 - 0.04 * g.F, x1: w.x1 + 0.04 * g.F, w };
  }
  const viewSpan = g => viewBox(g).x1 - viewBox(g).x0;

  const seaView = {
    name: 'sea',
    build(v, T0) {
      const g = v.g, w = winGeom(g), out = [], base = captureCoast(v);
      for (const proto of base.list) if (proto.type === 'horizon' || proto.type === 'swell') out.push(v.add({ ...proto, born: T0 + proto.born }));
      v.skyBox = { x0: w.x0, x1: w.x1 - w.ww * 0.45 };
      v.theme = { id: 'view-sea', farOnly: true, events: viewEvents(g, { cloud: { first: 0, every: [80, 160], max: () => 2, spawn: s => spawnCloud(s) }, sailboat: { first: 10, every: [50, 100], max: () => 1, spawn: s => spawnBoat(s, 'sail') }, gulls: { first: 20, every: [30, 60], max: () => 1, spawn: s => spawnGulls(s) } }) };
      v.next = {}; v.themeStart = v.t;
      return out;
    },
  };

  function spawnPasser(kind) {
    return s => {
      const g = s.g, r = s.rand, vb = viewBox(g), isTram = kind === 'tram', near = g.portrait ? [40, 34, 38] : [30, 19, 26], z = isTram ? near[0] : r() < 0.5 ? near[1] : near[2];
      const len = isTram ? 12.4 : 4.8, k = s.fit(g.ppm(z), len, isTram ? 90 : 46), dir = r() < 0.5 ? 1 : -1, y = g.yOnWater(z);
      const speed = (isTram ? 5.5 : 6.5 + r() * 3) * g.ppm(z) * (g.portrait ? 0.3 : 1), half = (len / 2) * k * 1.1, span = vb.x1 - vb.x0 + half * 2;
      const shape = isTram ? TRAM : CARS[Math.floor(r() * CARS.length)], ph = r() * TAU, life = span / speed;
      return {
        type: isTram ? 'tram' : 'car', z, life, endDur: 0,
        frame(age) {
          const along = speed * age, x = dir > 0 ? vb.x0 - half + along : vb.x1 + half - along;
          return { parts: shape.parts, x, y: y + 0.03 * k * Math.sin(age * 9 + ph), k, dir, hull: shape.hull, holes: shape.holes };
        },
      };
    };
  }

  function spawnWalker(s) {
    const g = s.g, r = s.rand, vb = viewBox(g), lane = g.portrait ? (r() < 0.5 ? [48, 50] : [54, 56]) : r() < 0.5 ? [37.5, 40.5] : [60.5, 62.5], z = lerp(lane[0], lane[1], r()), kinds = ['hat', 'umbrella', 'long', 'hat'], kind = kinds[Math.floor(r() * kinds.length)];
    const k = s.fit(g.ppm(z), 1.7, 26), dir = r() < 0.5 ? 1 : -1, speed = lerp(1.0, 1.4, r()) * g.ppm(z), y = g.yOnWater(z), half = 0.5 * k;
    const span = vb.x1 - vb.x0 + half * 2, ph = r() * TAU, life = span / speed, pair = r() < 0.35 ? [kind, kinds[Math.floor(r() * kinds.length)]] : [kind];
    return {
      type: 'walker', z, life, endDur: 0,
      frame(age) {
        const x = (dir > 0 ? vb.x0 - half + speed * age : vb.x1 + half - speed * age), parts = [];
        const hull = [], shift = i => ([px, py]) => [px - i * 0.9 * dir, py];
        pair.forEach((kd, i) => { parts.push(...move(person(age + i * 0.7, kd, ph + i), shift(i))); hull.push(...personHull(age + i * 0.7, kd, ph + i).map(poly => poly.map(shift(i)))); });
        return { parts, x, y, k, dir, hull };
      },
    };
  }

  function spawnSparrows(s) {
    const g = s.g, r = s.rand, vb = viewBox(g), z = lerp(50, 160, r()), h = lerp(8, 24, r()), n = 1 + Math.floor(r() * 3);
    const k = s.fit(g.ppm(z), 1.0, 12), dir = r() < 0.5 ? 1 : -1, v = lerp(5, 7, r()) * g.ppm(z), half = 6 * k, ph = r() * 10, y0 = g.yAt(z, h);
    const span = vb.x1 - vb.x0 + half * 2, life = span / v;
    const off = Array.from({ length: n }, (_, i) => [-i * (2 + r() * 1.5), (r() - 0.5) * 1.6 + i * 0.5, r() * 3]);
    return { type: 'sparrows', z, life, endDur: 0, frame(age) { const x = dir > 0 ? vb.x0 - half + v * age : vb.x1 + half - v * age; return { parts: off.map(([ox, oy, p]) => gullM(ox, oy + 0.8 * Math.sin(age * 0.5 + p), flapOf(age, ph + p), 1.0)), x, y: y0 + 1.5 * k * Math.sin(age * 0.3 + ph), k, dir }; } };
  }

  function spawnFlutter(s) {
    const g = s.g, r = s.rand, vb = viewBox(g), z = lerp(26, 50, r()), px = Math.max(g.floor * 1.4, 0.45 * g.ppm(z) * 0.25), k = px / 30, dir = r() < 0.5 ? 1 : -1, speed = lerp(0.7, 1.1, r()) * g.ppm(z), ph = r() * TAU;
    const baseY = g.yOnWater(z) - lerp(0.5, 1.2, r()) * g.ppm(z), span = vb.x1 - vb.x0 + 80, life = span / speed;
    return { type: 'flutter', z, life, endDur: 0, frame(age) { const x = dir > 0 ? vb.x0 - 40 + speed * age : vb.x1 + 40 - speed * age; return { parts: BUTTERFLY(age, false), x, y: baseY + Math.sin(age * 1.3 + ph) * 0.35 * g.ppm(z) + Math.sin(age * 5.3) * px * 0.15, k, rot: dir > 0 ? 0 : Math.PI }; } };
  }

  function spawnLeaf(s) {
    const g = s.g, r = s.rand, vb = viewBox(g), z = lerp(24, 60, r()), k = s.fit(g.ppm(z), 0.3, 9), x0 = lerp(vb.x0, vb.x1, r()), y0 = g.yAt(z, lerp(6, 11, r())), fall = lerp(0.35, 0.6, r()) * g.ppm(z), ph = r() * TAU, life = (g.yOnWater(z) - y0) / fall + 1;
    return { type: 'leaf', z, life, endDur: 0, frame(age) { return { parts: [S([-0.15, 0], [0, -0.07], [0.15, 0]), S([-0.15, 0], [0, 0.05], [0.15, 0])], x: x0 + Math.sin(age * 0.9 + ph) * 1.4 * g.ppm(z) * 0.4, y: y0 + fall * age, k, rot: Math.sin(age * 1.1 + ph) * 0.9 }; } };
  }

  function mkTrees(g, list, z, kind, seed) {
    const r = mulberry(seed), y = g.yOnWater(z), k = g.ppm(z);
    return list.map(xm => {
      const h = (kind === 'cone' ? 13 : 12) * (0.85 + r() * 0.35), ph = r() * TAU;
      return { x: g.W / 2 + xm * k, y, h: h * k, ph };
    });
  }

  function balustrade(g, vb, z, urns) {
    const k = g.ppm(z), y = g.yOnWater(z), top = y - 1.05 * k, base = y - 0.28 * k, parts = [], hull = [];
    parts.push(L([vb.x0, top], [vb.x1, top]), L([vb.x0, top + 0.13 * k], [vb.x1, top + 0.13 * k]), L([vb.x0, base], [vb.x1, base]), L([vb.x0, y], [vb.x1, y]), fade(L([vb.x0, base + 0.1 * k], [vb.x1, base + 0.1 * k]), 0.6));
    const step = 1.5 * k, pier = Math.round((vb.x1 - vb.x0) / step / 3);
    let i = 0;
    for (let x = vb.x0 + 0.3 * k; x < vb.x1; x += step, i++) {
      if (i % pier === 0) {
        parts.push(...rect(x - 0.27 * k, top - 0.22 * k, 0.54 * k, y - top + 0.22 * k), L([x - 0.34 * k, top - 0.22 * k], [x + 0.34 * k, top - 0.22 * k]), fade(L([x - 0.27 * k, top + 0.3 * k], [x + 0.27 * k, top + 0.3 * k]), 0.5));
        if (urns) parts.push(S([x - 0.16 * k, top - 0.22 * k], [x - 0.3 * k, top - 0.55 * k], [x - 0.2 * k, top - 0.85 * k], [x - 0.12 * k, top - 0.92 * k]), S([x + 0.16 * k, top - 0.22 * k], [x + 0.3 * k, top - 0.55 * k], [x + 0.2 * k, top - 0.85 * k], [x + 0.12 * k, top - 0.92 * k]), ell(x, top - 0.93 * k, 0.17 * k, 0.04 * k, 10), S([x - 0.28 * k, top - 0.5 * k], [x - 0.5 * k, top - 0.55 * k], [x - 0.32 * k, top - 0.72 * k]), S([x + 0.28 * k, top - 0.5 * k], [x + 0.5 * k, top - 0.55 * k], [x + 0.32 * k, top - 0.72 * k]));
        hull.push([[x - 0.34 * k, y], [x - 0.34 * k, top - 0.22 * k], [x + 0.34 * k, top - 0.22 * k], [x + 0.34 * k, y]]);
        if (urns) hull.push([[x - 0.16 * k, top - 0.22 * k], [x - 0.3 * k, top - 0.55 * k], [x - 0.2 * k, top - 0.85 * k], [x - 0.17 * k, top - 0.93 * k], [x + 0.17 * k, top - 0.93 * k], [x + 0.2 * k, top - 0.85 * k], [x + 0.3 * k, top - 0.55 * k], [x + 0.16 * k, top - 0.22 * k]]);
      } else parts.push(S([x - 0.07 * k, base], [x - 0.15 * k, (top + base) / 2 + 0.05 * k], [x - 0.07 * k, top + 0.13 * k]), S([x + 0.07 * k, base], [x + 0.15 * k, (top + base) / 2 + 0.05 * k], [x + 0.07 * k, top + 0.13 * k]));
    }
    return { parts, hull };
  }

  function phonePlaza(v, T0, out, addLayer) {
    const g = v.g, vb = viewBox(g), yA = g.yOnWater(30), yB = g.yOnWater(46);
    const yC = g.yOnWater(58), street = [L([vb.x0, yA], [vb.x1, yA]), L([vb.x0, yB], [vb.x1, yB]), fade(L([vb.x0, yA + 3], [vb.x1, yA + 3]), 0.5)], kerb = [fade(L([vb.x0, yC], [vb.x1, yC]), 0.6)];
    addLayer({ type: 'street', z: 47, born: 6, trace: 12, pens: 3, frame: () => ({ parts: street, x: 0, y: 0, k: 1, tone: 0.95 }) });
    addLayer({ type: 'kerb', z: 58, born: 8, trace: 10, pens: 2, frame: () => ({ parts: kerb, x: 0, y: 0, k: 1, tone: 0.9 }) });
    v.skyBox = { x0: vb.x0, x1: vb.x1 - 0.1 * viewSpan(g) };
    v.theme = { id: 'view-plaza', farOnly: true, events: viewEvents(g, { cloud: { first: 2, every: [80, 150], max: () => 1, spawn: s => spawnCloud(s) }, car: { first: 6, every: [16, 30], max: () => 1, spawn: spawnPasser('car') }, walker: { first: 12, every: [14, 26], max: () => 1, spawn: spawnWalker }, sparrows: { first: 20, every: [40, 70], max: () => 1, spawn: spawnSparrows } }) };
    v.next = {}; v.themeStart = v.t;
    return out;
  }

  const plazaView = {
    name: 'plaza',
    build(v, T0) {
      const g = v.g, vb = viewBox(g), cx = g.W / 2, out = [], F = g.F;
      const addLayer = spec => out.push(v.add({ ...spec, born: T0 + spec.born }));
      const phone = g.portrait, zS = phone ? 520 : 320, kS = g.ppm(zS), yS = g.yOnWater(zS);
      const bld = [[-130, 40, 34], [-88, 22, 46, 'clock'], [-52, 36, 30], [-8, 60, 34, 'dome'], [46, 30, 40], [84, 34, 32, 'obelisk'], [122, 36, 36], [160, 40, 30]].filter(([xm]) => !phone || Math.abs(xm * kS) < (vb.x1 - vb.x0) * 0.42);
      const sky = bld.map(([xm, wm, hm, kind]) => {
        const x0 = cx + (xm - wm / 2) * kS, x1 = cx + (xm + wm / 2) * kS, hh = hm * 1.35 * kS, parts = [], hull = [];
        parts.push(L([x0, yS], [x0, yS - hh]), L([x1, yS], [x1, yS - hh]), L([x0 - 3, yS - hh], [x1 + 3, yS - hh]), fade(L([x0, yS - hh + 7], [x1, yS - hh + 7]), 0.6));
        hull.push([[x0, yS], [x0, yS - hh], [x1, yS - hh], [x1, yS]]);
        if (kind === 'dome') {
          const dw = (x1 - x0) * 0.36, mid = (x0 + x1) / 2, base = yS - hh, dh = dw * 0.95;
          parts.push(L([mid - dw, base], [mid - dw, base - dw * 0.3]), L([mid + dw, base], [mid + dw, base - dw * 0.3]), arc(mid, base - dw * 0.3, dw, dh, Math.PI, TAU, 24), L([mid, base - dw * 0.3 - dh], [mid, base - dw * 0.3 - dh - dw * 0.45]), ell(mid, base - dw * 0.3 - dh - dw * 0.5, dw * 0.04, dw * 0.04, 6));
          for (let c = -2; c <= 2; c++) parts.push(fade(S([mid + c * dw * 0.42, base - dw * 0.3], [mid + c * dw * 0.3, base - dw * 0.3 - dh * 0.6], [mid + c * dw * 0.05, base - dw * 0.3 - dh * 0.97]), 0.5));
          for (let c = 0; c <= 5; c++) parts.push(L([x0 + (x1 - x0) * (0.12 + c * 0.152), yS - 1], [x0 + (x1 - x0) * (0.12 + c * 0.152), yS - hh * 0.55]));
          hull.push([[mid - dw, base], [mid - dw, base - dw * 0.3], [mid, base - dw * 0.3 - dh], [mid + dw, base - dw * 0.3], [mid + dw, base]]);
        }
        if (kind === 'clock') {
          const mid = (x0 + x1) / 2, base = yS - hh;
          parts.push(L([x0 + 4, base], [x0 + 4, base - hh * 0.5]), L([x1 - 4, base], [x1 - 4, base - hh * 0.5]), L([x0 + 2, base - hh * 0.5], [x1 - 2, base - hh * 0.5]), L([x0 + 4, base - hh * 0.5], [mid, base - hh * 0.95]), L([x1 - 4, base - hh * 0.5], [mid, base - hh * 0.95]), ell(mid, base - hh * 0.22, (x1 - x0) * 0.26, (x1 - x0) * 0.26, 14), L([mid, base - hh * 0.22], [mid, base - hh * 0.22 - (x1 - x0) * 0.16]), L([mid, base - hh * 0.22], [mid + (x1 - x0) * 0.1, base - hh * 0.22]));
          hull.push([[x0 + 4, base], [x0 + 4, base - hh * 0.5], [mid, base - hh * 0.95], [x1 - 4, base - hh * 0.5], [x1 - 4, base]]);
        }
        if (kind === 'obelisk') {
          const mid = (x0 + x1) / 2, ow = (x1 - x0) * 0.1, oh = hh * 1.9;
          parts.push(L([mid - ow, yS], [mid - ow * 0.55, yS - oh * 0.93]), L([mid + ow, yS], [mid + ow * 0.55, yS - oh * 0.93]), L([mid - ow * 0.55, yS - oh * 0.93], [mid, yS - oh]), L([mid + ow * 0.55, yS - oh * 0.93], [mid, yS - oh]), L([mid - ow * 0.55, yS - oh * 0.93], [mid + ow * 0.55, yS - oh * 0.93]));
          hull.push([[mid - ow, yS], [mid - ow * 0.55, yS - oh * 0.93], [mid, yS - oh], [mid + ow * 0.55, yS - oh * 0.93], [mid + ow, yS]]);
        }
        return { parts, hull };
      });
      addLayer({ type: 'skyline', z: zS, born: 3, trace: 24, pens: 4, frame: () => ({ parts: sky.flatMap(b => b.parts), x: 0, y: 0, k: 1, hull: sky.flatMap(b => b.hull), tone: 0.85 }) });
      if (phone) return phonePlaza(v, T0, out, addLayer);
      const zT = 90, trees = mkTrees(g, Array.from({ length: 11 }, (_, i) => -48 + i * 9.6), zT, 'round', 41);
      addLayer({
        type: 'avenue', z: zT, born: 12, trace: 22, pens: 4,
        frame: (age, tracing) => {
          const parts = [L([vb.x0, g.yOnWater(zT)], [vb.x1, g.yOnWater(zT)]), fade(L([vb.x0, g.yOnWater(zT) + 4], [vb.x1, g.yOnWater(zT) + 4]), 0.5)], hull = [];
          for (const tr of trees) { const t = roundTree(tr.x, tr.y, tr.h, tracing ? null : age, tr.ph, false); parts.push(...t.parts); hull.push(...t.hull); }
          return { parts, x: 0, y: 0, k: 1, hull, tone: 0.9 };
        },
      });
      const zF = 50, kF = g.ppm(zF), yF = g.yOnWater(zF), fxm = -11, fxp = cx + fxm * kF;
      addLayer({
        type: 'fountain', z: zF, born: 20, trace: 14, pens: 3,
        frame: (age, tracing) => {
          const parts = [ell(0, 0, 3.2, 0.34, 28), ell(0, 0.04, 2.7, 0.27, 28), L([-0.35, 0], [-0.3, -1.5]), L([0.35, 0], [0.3, -1.5]), ell(0, -1.5, 1.3, 0.16, 20), S([-1.3, -1.5], [-1.1, -1.0], [-0.3, -0.85]), S([1.3, -1.5], [1.1, -1.0], [0.3, -0.85]), L([-0.2, -1.5], [-0.17, -2.6]), L([0.2, -1.5], [0.17, -2.6]), ell(0, -2.6, 0.75, 0.09, 14)];
          if (!tracing) {
            for (let i = 0; i < 7; i++) {
              const a = ((i - 3) / 3) * 0.95, ph = age * 1.4 + i * 0.7, wob = 1 + 0.08 * Math.sin(ph);
              parts.push(fade(S([0, -2.7], [Math.sin(a) * 0.9 * wob, -3.55 + Math.abs(a) * 0.3], [Math.sin(a) * 2.0 * wob, -2.2 + Math.abs(a) * 0.8], [Math.sin(a) * 2.6 * wob, -1.5]), 0.7));
            }
            for (let i = 0; i < 3; i++) { const q = frac(age * 0.25 + i / 3); parts.push(fade(arc(0, 0.06, 1.2 + 1.8 * q, (1.2 + 1.8 * q) * 0.11, 0, TAU, 20), 0.7 * (1 - q))); }
          }
          return { parts, x: fxp, y: yF, k: kF, tone: 1, hull: [[[-3.2, 0], [-3.2, 0.2], [3.2, 0.2], [3.2, 0], [0.6, -0.4], [0.3, -2.7], [-0.3, -2.7], [-0.6, -0.4]]] };
        },
      });
      const hedgeParts = (zH, specs) => {
        const kH = g.ppm(zH), yH = g.yOnWater(zH), parts = [], hull = [];
        for (const [xm, wm, hm] of specs) {
          const a = cx + xm * kH, b = cx + (xm + wm) * kH, hh = hm * kH, n = Math.max(2, Math.round(wm / 2.6));
          parts.push(L([a, yH], [a, yH - hh]), L([b, yH], [b, yH - hh]));
          const top = [[a, yH - hh]]; for (let i = 0; i < n; i++) top.push([a + ((i + 0.5) / n) * (b - a), yH - hh - 0.25 * kH], [a + ((i + 1) / n) * (b - a), yH - hh]);
          parts.push(S(...top), fade(L([a, yH], [b, yH]), 0.5));
          hull.push([[a, yH], [a, yH - hh], [b, yH - hh], [b, yH]]);
        }
        return { parts, hull };
      };
      const hed = hedgeParts(64, [[-30, 12, 1.4], [-16, 7, 1.4], [8, 8, 1.4], [18, 12, 1.4]]);
      addLayer({ type: 'parterre', z: 64, born: 22, trace: 16, pens: 3, frame: () => ({ parts: hed.parts, x: 0, y: 0, k: 1, hull: hed.hull, tone: 0.95 }) });
      const zB = 55, kB = g.ppm(zB), yB = g.yOnWater(zB), pathParts = [];
      for (const s0 of [-1, 1]) pathParts.push(fade(S([cx + s0 * 1.2 * kB, g.yOnWater(78)], [cx + s0 * 2.4 * kB, yB], [cx + s0 * 5 * kB, g.yOnWater(34)]), 0.6));
      addLayer({ type: 'path', z: 58, born: 24, trace: 10, pens: 2, frame: () => ({ parts: pathParts, x: 0, y: 0, k: 1, tone: 0.85 }) });
      const zC = 15.5, yC1 = g.yOnWater(zC), yC2 = g.yOnWater(33), zL = 34, kL = g.ppm(zL), lamps = [];
      for (let xm = -34; xm < 34; xm += 14) lamps.push(...lampPost(cx + xm * kL, g.yOnWater(zL), 5.2 * kL));
      addLayer({
        type: 'street', z: 36, born: 6, trace: 12, pens: 3,
        frame: () => ({ parts: [L([vb.x0, yC1], [vb.x1, yC1]), L([vb.x0, yC2], [vb.x1, yC2]), fade(L([vb.x0, yC1 + 4], [vb.x1, yC1 + 4]), 0.5), ...Array.from({ length: 12 }, (_, i) => fade(L([vb.x0 + i * (vb.x1 - vb.x0) / 12, g.yOnWater(22.5)], [vb.x0 + (i + 0.5) * (vb.x1 - vb.x0) / 12, g.yOnWater(22.5)]), 0.5))], x: 0, y: 0, k: 1, tone: 0.95 }),
      });
      addLayer({ type: 'lamps', z: 42, born: 26, trace: 10, pens: 2, frame: () => ({ parts: lamps, x: 0, y: 0, k: 1, tone: 0.95 }) });
      const bal = balustrade(g, vb, 10.5, false);
      addLayer({ type: 'balustrade', z: 10.5, born: 18, trace: 16, pens: 4, frame: () => ({ parts: bal.parts, x: 0, y: 0, k: 1, hull: bal.hull, tone: 1 }) });
      v.skyBox = { x0: vb.x0, x1: vb.x1 - 0.1 * viewSpan(g) };
      v.theme = { id: 'view-plaza', farOnly: true, events: { cloud: { first: 2, every: [80, 150], max: () => 2, spawn: s => spawnCloud(s) }, car: { first: 6, every: [14, 28], max: () => 1, spawn: spawnPasser('car') }, tram: { first: 40, every: [80, 140], max: () => 1, spawn: spawnPasser('tram') }, walker: { first: 8, every: [10, 22], max: () => 2, spawn: spawnWalker }, sparrows: { first: 14, every: [30, 60], max: () => 1, spawn: spawnSparrows } } };
      v.next = {}; v.themeStart = v.t;
      return out;
    },
  };

  function gazeboParts(gx, yG, kG) {
    const gz = [];
    for (const dx of [-4, -1.4, 1.4, 4]) gz.push(L([gx + dx * kG, yG], [gx + dx * kG, yG - 4 * kG]));
    gz.push(L([gx - 5 * kG, yG - 4 * kG], [gx + 5 * kG, yG - 4 * kG]), arc(gx, yG - 4 * kG, 5 * kG, 3.4 * kG, Math.PI, TAU, 22), L([gx, yG - 4 * kG - 3.4 * kG], [gx, yG - 4 * kG - 4.6 * kG]), ell(gx, yG, 5.2 * kG, 0.25 * kG, 20));
    return gz;
  }

  function gazeboHull(gx, yG, kG) {
    const roof = [[gx - 5 * kG, yG - 4 * kG], ...arc(gx, yG - 4 * kG, 5 * kG, 3.4 * kG, Math.PI, TAU, 16).pts, [gx + 5 * kG, yG - 4 * kG]];
    const post = dx => [[gx + (dx - 0.15) * kG, yG], [gx + (dx - 0.15) * kG, yG - 4 * kG], [gx + (dx + 0.15) * kG, yG - 4 * kG], [gx + (dx + 0.15) * kG, yG]];
    return [roof, ...[-4, -1.4, 1.4, 4].map(post), arc(gx, yG, 5.2 * kG, 0.25 * kG, 0, TAU, 16).pts];
  }

  function phoneGarden(v, T0, out, addLayer, forest) {
    const g = v.g, vb = viewBox(g), cx = (vb.x0 + vb.x1) / 2;
    forest(380, 9, 80, 18, 28, 0.9, 9);
    const zT = 80, kT = g.ppm(zT), yT = g.yOnWater(zT), wallH = 2.4, terrace = [L([vb.x0, yT], [vb.x1, yT]), L([vb.x0, yT - wallH * kT], [vb.x1, yT - wallH * kT]), fade(L([vb.x0, yT - (wallH + 0.25) * kT], [vb.x1, yT - (wallH + 0.25) * kT]), 0.6)];
    addLayer({ type: 'terrace', z: zT, born: 12, trace: 16, pens: 3, frame: () => ({ parts: terrace, x: 0, y: 0, k: 1, hull: [[[vb.x0, yT], [vb.x1, yT], [vb.x1, yT - wallH * kT], [vb.x0, yT - wallH * kT]]], tone: 0.92 }) });
    const zG = 100, kG = g.ppm(zG), yG = g.yOnWater(zG) - 2.4 * g.ppm(80) * 0.9, gx = cx + 0.16 * (vb.x1 - vb.x0), gz = gazeboParts(gx, yG, kG);
    addLayer({ type: 'gazebo', z: zG, born: 16, trace: 14, pens: 3, frame: () => ({ parts: gz, x: 0, y: 0, k: 1, hull: gazeboHull(gx, yG, kG), tone: 0.95 }) });
    const zH = 66, kH = g.ppm(zH), yH = g.yOnWater(zH), hed = [], hh = [];
    for (const [a, b] of [[vb.x0 + 0.06 * (vb.x1 - vb.x0), cx - 0.12 * (vb.x1 - vb.x0)], [cx + 0.02 * (vb.x1 - vb.x0), cx + 0.3 * (vb.x1 - vb.x0)]]) {
      const h = 1.1 * kH, n = Math.max(2, Math.round((b - a) / (2.8 * kH))), top = [[a, yH - h]];
      for (let i = 0; i < n; i++) top.push([a + ((i + 0.5) / n) * (b - a), yH - h - 0.2 * kH], [a + ((i + 1) / n) * (b - a), yH - h]);
      hed.push(L([a, yH], [a, yH - h]), L([b, yH], [b, yH - h]), S(...top)); hh.push([[a, yH], [a, yH - h - 0.2 * kH], [b, yH - h - 0.2 * kH], [b, yH]]);
    }
    addLayer({ type: 'hedges', z: zH, born: 22, trace: 16, pens: 3, frame: () => ({ parts: hed, x: 0, y: 0, k: 1, hull: hh, tone: 0.95 }) });
    v.skyBox = { x0: vb.x0, x1: vb.x1 - 0.1 * viewSpan(g) };
    v.theme = { id: 'view-garden', farOnly: true, events: viewEvents(g, { cloud: { first: 2, every: [80, 150], max: () => 1, spawn: s => spawnCloud(s) }, sparrows: { first: 10, every: [34, 60], max: () => 1, spawn: spawnSparrows }, flutter: { first: 16, every: [30, 55], max: () => 1, spawn: spawnFlutter }, leaf: { first: 6, every: [10, 20], max: () => 1, spawn: spawnLeaf } }) };
    v.next = {}; v.themeStart = v.t;
    return out;
  }

  const gardenView = {
    name: 'garden',
    build(v, T0) {
      const g = v.g, vb = viewBox(g), cx = g.W / 2, out = [];
      const addLayer = spec => out.push(v.add({ ...spec, born: T0 + spec.born }));
      const forest = (z, seed, gap, hMin, hMax, tone, born) => {
        const r = mulberry(seed), k = g.ppm(z), y = g.yOnWater(z), items = [];
        const hill = [];
        for (let x = vb.x0 - 40; x <= vb.x1 + 40; x += 0.045 * g.F) hill.push([x, y - (0.5 + 1.8 * (0.5 + 0.5 * Math.sin(x * 0.0023 + seed))) * k * 0.4]);
        for (let x = vb.x0 - 30; x < vb.x1 + 30; x += gap * k * (0.7 + r() * 0.6)) {
          const baseY = yOn(hill, x), h = lerp(hMin, hMax, r()) * k, round = r() < 0.55;
          items.push(round ? roundTree(x, baseY, h, null, r() * TAU, false) : coneTree(x, baseY, h, null, r() * TAU));
        }
        const parts = [{ pts: catmull(hill) }, ...items.flatMap(i => i.parts)], hull = [[...hill, [hill.at(-1)[0], y + 3], [hill[0][0], y + 3]], ...items.flatMap(i => i.hull)];
        addLayer({ type: 'forest' + z, z, born, trace: 22, pens: 4, frame: () => ({ parts, x: 0, y: 0, k: 1, hull, tone }) });
      };
      if (g.portrait) return phoneGarden(v, T0, out, addLayer, forest);
      forest(900, 5, 26, 14, 24, 0.78, 3);
      forest(380, 9, 34, 16, 28, 0.9, 9);
      const zT = 80, kT = g.ppm(zT), yT = g.yOnWater(zT), wallH = 2.4, terrace = [L([vb.x0, yT], [vb.x1, yT]), L([vb.x0, yT - wallH * kT], [vb.x1, yT - wallH * kT]), fade(L([vb.x0, yT - (wallH + 0.25) * kT], [vb.x1, yT - (wallH + 0.25) * kT]), 0.6)];
      for (let i = 0; i < 5; i++) terrace.push(L([cx - 2.6 * kT, yT - wallH * kT * (i / 5)], [cx + 2.6 * kT, yT - wallH * kT * (i / 5)]));
      addLayer({ type: 'terrace', z: zT, born: 12, trace: 16, pens: 3, frame: () => ({ parts: terrace, x: 0, y: 0, k: 1, hull: [[[vb.x0, yT], [vb.x1, yT], [vb.x1, yT - wallH * kT], [vb.x0, yT - wallH * kT]]], tone: 0.92 }) });
      const zG = 100, kG = g.ppm(zG), yG = g.yOnWater(zG) - 2.4 * g.ppm(80) * 0.9, gx = cx + 38 * kG, gz = [];
      for (const dx of [-4, -1.4, 1.4, 4]) gz.push(L([gx + dx * kG, yG], [gx + dx * kG, yG - 4 * kG]));
      gz.push(L([gx - 5 * kG, yG - 4 * kG], [gx + 5 * kG, yG - 4 * kG]), arc(gx, yG - 4 * kG, 5 * kG, 3.4 * kG, Math.PI, TAU, 22), L([gx, yG - 4 * kG - 3.4 * kG], [gx, yG - 4 * kG - 4.6 * kG]), ell(gx, yG, 5.2 * kG, 0.25 * kG, 20));
      addLayer({ type: 'gazebo', z: zG, born: 16, trace: 14, pens: 3, frame: () => ({ parts: gz, x: 0, y: 0, k: 1, hull: gazeboHull(gx, yG, kG), tone: 0.95 }) });
      const hed = [], hh = [];
      const zH = 66, kH = g.ppm(zH), yH = g.yOnWater(zH);
      for (const [xm, wm, hm] of [[-52, 24, 1.1], [-26, 18, 1.1], [14, 14, 1.1], [30, 26, 1.1]]) {
        const a = cx + xm * kH, b = cx + (xm + wm) * kH, h = hm * kH, n = Math.max(2, Math.round(wm / 2.8));
        hed.push(L([a, yH], [a, yH - h]), L([b, yH], [b, yH - h]));
        const top = [[a, yH - h]]; for (let i = 0; i < n; i++) top.push([a + ((i + 0.5) / n) * (b - a), yH - h - 0.2 * kH], [a + ((i + 1) / n) * (b - a), yH - h]);
        hed.push(S(...top)); hh.push([[a, yH], [a, yH - h], [b, yH - h], [b, yH]]);
      }
      for (const xm of [-12, 10]) { const bx = cx + xm * kH; hed.push(L([bx, yH], [bx, yH - 1.0 * kH]), ell(bx, yH - 1.7 * kH, 0.7 * kH, 0.7 * kH, 12), ell(bx, yH - 2.6 * kH, 0.45 * kH, 0.45 * kH, 10)); hh.push([[bx - 0.7 * kH, yH], [bx - 0.7 * kH, yH - 2.4 * kH], [bx + 0.7 * kH, yH - 2.4 * kH], [bx + 0.7 * kH, yH]]); }
      addLayer({ type: 'hedges', z: zH, born: 22, trace: 16, pens: 3, frame: () => ({ parts: hed, x: 0, y: 0, k: 1, hull: hh, tone: 0.95 }) });
      const pth = [];
      for (const s0 of [-1, 1]) pth.push(S(...[80, 40, 24, 16, 11].map(zz => [cx + s0 * 2.4 * g.ppm(zz), g.yOnWater(zz)])));
      const bal2 = balustrade(g, vb, 10.5, true);
      out.push(v.add({ type: 'balustrade', z: 10.5, born: T0 + 20, trace: 16, pens: 4, frame: () => ({ parts: bal2.parts, x: 0, y: 0, k: 1, hull: bal2.hull, tone: 1 }) }));
      for (const xm of [-4.5, 4.5]) { const kU = g.ppm(52), xu = cx + xm * g.ppm(52) * 1.0; pth.push(L([xu - 0.5 * kU, g.yOnWater(52)], [xu - 0.5 * kU, g.yOnWater(52) - 1.1 * kU]), L([xu + 0.5 * kU, g.yOnWater(52)], [xu + 0.5 * kU, g.yOnWater(52) - 1.1 * kU]), ell(xu, g.yOnWater(52) - 1.1 * kU, 0.62 * kU, 0.12 * kU, 10), S([xu - 0.55 * kU, g.yOnWater(52) - 1.1 * kU], [xu - 0.8 * kU, g.yOnWater(52) - 1.7 * kU], [xu - 0.3 * kU, g.yOnWater(52) - 2.2 * kU], [xu, g.yOnWater(52) - 2.2 * kU]), S([xu + 0.55 * kU, g.yOnWater(52) - 1.1 * kU], [xu + 0.8 * kU, g.yOnWater(52) - 1.7 * kU], [xu + 0.3 * kU, g.yOnWater(52) - 2.2 * kU], [xu, g.yOnWater(52) - 2.2 * kU])); }
      addLayer({ type: 'gravel', z: 60, born: 26, trace: 14, pens: 3, frame: () => ({ parts: pth, x: 0, y: 0, k: 1, tone: 0.9 }) });
      const zO = 64, kO = g.ppm(zO), yO = g.yOnWater(zO), oakSides = [vb.x0 + 0.03 * g.F, vb.x1 - 0.015 * g.F];
      oakSides.forEach((ox, side) => {
        addLayer({
          type: 'oak' + side, z: zO - side * 0.1, born: 28 + side * 3, trace: 20, pens: 4,
          frame: (age, tracing) => {
            const t = tracing ? null : age, h = 17 * kO, ph = side * 2.1, tr = [];
            const trunk = [S([ox - 1.3 * kO, yO], [ox - 0.9 * kO, yO - 5 * kO], [ox - 0.8 * kO, yO - 9 * kO]), S([ox + 1.3 * kO, yO], [ox + 0.9 * kO, yO - 5 * kO], [ox + 0.8 * kO, yO - 9 * kO]), S([ox - 0.8 * kO, yO - 8 * kO], [ox - 4 * kO, yO - 10.5 * kO], [ox - 6.5 * kO, yO - 12.5 * kO]), S([ox + 0.8 * kO, yO - 8.5 * kO], [ox + 4 * kO, yO - 11 * kO], [ox + 6.5 * kO, yO - 13 * kO]), fade(S([ox - 0.2 * kO, yO - 1 * kO], [ox - 0.1 * kO, yO - 5 * kO], [ox, yO - 8 * kO]), 0.5)];
            const blobs = [closedBlob(ox - 4.5 * kO, yO - 14 * kO, 5.4 * kO, ph, t, 0.2 * kO), closedBlob(ox + 4.5 * kO, yO - 14.6 * kO, 5.2 * kO, ph + 1, t, 0.2 * kO), closedBlob(ox, yO - 17.2 * kO, 5.8 * kO, ph + 2, t, 0.2 * kO)].slice(0, 2);
            for (let i = 0; i < 5; i++) tr.push(fade(arc(ox + (i - 2) * 2.6 * kO + sway(t, ph + i, 0.2 * kO), yO - (13 + (i % 2) * 2.4) * kO, 1.5 * kO, 0.9 * kO, Math.PI * 1.05, Math.PI * 1.9, 8), 0.5));
            return { parts: [...trunk, ...blobs, ...tr], x: 0, y: 0, k: 1, hull: [...blobs.map(b => b.pts), [[ox - 1.3 * kO, yO], [ox - 0.8 * kO, yO - 10 * kO], [ox + 0.8 * kO, yO - 10 * kO], [ox + 1.3 * kO, yO]]], tone: 1 };
          },
        });
      });
      v.skyBox = { x0: vb.x0, x1: vb.x1 - 0.1 * viewSpan(g) };
      v.theme = { id: 'view-garden', farOnly: true, events: { cloud: { first: 2, every: [80, 150], max: () => 2, spawn: s => spawnCloud(s) }, sparrows: { first: 10, every: [28, 55], max: () => 1, spawn: spawnSparrows }, flutter: { first: 16, every: [26, 50], max: () => 1, spawn: spawnFlutter }, leaf: { first: 6, every: [7, 15], max: () => 2, spawn: spawnLeaf } } };
      v.next = {}; v.themeStart = v.t;
      return out;
    },
  };
  window.__r8views = { seaView, plazaView, gardenView };


  /* ───────────────────────── room dressing: three rooms around one window ───────────────────────── */
  const roomBase = g => {
    if (g.portrait) { const w = winGeom(g); return { floorY: 0.82 * g.H, x0: w.x1 + 0.035 * g.W, w, F: g.F, W: g.W, H: g.H, u: g.u }; }
    const B = LIBRARY.bookcase(g);
    return { floorY: B.floorY, x0: B.x0, w: windowGeom(g), F: g.F, W: g.W, H: g.H, u: g.u };
  };
  const foreY = g => (g.portrait ? 0.93 * g.H : g.H);
  const foreK = g => (g.portrait ? 1.25 : 1);
  const dbl = (x, y, w, h, t) => [...rect(x, y, w, h), ...rect(x + t, y + t, w - 2 * t, h - 2 * t)];

  function roomEl(s, spec, at) {
    return s.add({ pens: 4, ...spec, born: at, frame: spec.frame });
  }

  function pictureParts(fx, fy, fw, fh, t) {
    const parts = [...dbl(fx, fy, fw, fh, t)];
    parts.push(ell(fx + fw * 0.7, fy + fh * 0.3, fw * 0.07, fw * 0.07, 14), S([fx + t * 2, fy + fh * 0.7], [fx + fw * 0.3, fy + fh * 0.55], [fx + fw * 0.55, fy + fh * 0.68], [fx + fw - t * 2, fy + fh * 0.6]), S([fx + t * 2, fy + fh * 0.85], [fx + fw * 0.4, fy + fh * 0.76], [fx + fw - t * 2, fy + fh * 0.82]));
    return parts;
  }

  function plinth(px, py, pw, ph, vh, t) {
    const vx = px + pw / 2;
    const parts = [...rect(px, py, pw, ph), L([px - t, py], [px + pw + t, py]), L([px - t, py - t], [px + pw + t, py - t]), S([vx - pw * 0.12, py - t], [vx - pw * 0.28, py - vh * 0.35], [vx - pw * 0.1, py - vh * 0.75], [vx - pw * 0.1, py - vh]), S([vx + pw * 0.12, py - t], [vx + pw * 0.28, py - vh * 0.35], [vx + pw * 0.1, py - vh * 0.75], [vx + pw * 0.1, py - vh]), ell(vx, py - vh, pw * 0.13, pw * 0.03, 10), S([vx - pw * 0.24, py - vh * 0.6], [vx - pw * 0.4, py - vh * 0.7], [vx - pw * 0.24, py - vh * 0.85]), S([vx + pw * 0.24, py - vh * 0.6], [vx + pw * 0.4, py - vh * 0.7], [vx + pw * 0.24, py - vh * 0.85])];
    const hull = [[[px - t, py - t], [px + pw + t, py - t], [px + pw, py + ph], [px, py + ph]], [[vx - pw * 0.12, py - t], [vx - pw * 0.26, py - vh * 0.35], [vx - pw * 0.1, py - vh * 0.75], [vx - pw * 0.13, py - vh], [vx + pw * 0.13, py - vh], [vx + pw * 0.1, py - vh * 0.75], [vx + pw * 0.26, py - vh * 0.35], [vx + pw * 0.12, py - t]]];
    return { parts, hull };
  }

  function galleryR(s, at) {
    const g = s.g, b = roomBase(g), F = g.F, wallW = g.W - b.x0, t = (g.portrait ? 0.004 : 0.006) * F;
    if (g.portrait) {
      const fx = b.x0 + 0.04 * g.W, fw = g.W - fx - 0.06 * g.W, fy = 0.2 * g.H, fh = fw * 1.3, pw = fw * 0.42, ph = 0.14 * g.H, P = plinth(fx + (fw - pw) / 2, b.floorY - ph, pw, ph, 0.09 * g.H, t);
      const wall = [...pictureParts(fx, fy, fw, fh, t), ...rect(fx + fw * 0.4, fy + fh + t * 3, fw * 0.2, t * 2.2)];
      return [roomEl(s, { type: 'gallery', slot: 'side', z: 6.2, trace: 22, frame: () => ({ parts: wall, x: 0, y: 0, k: 1 }) }, at), roomEl(s, { type: 'plinth', slot: 'side', z: 6, trace: 18, frame: () => ({ parts: P.parts, x: 0, y: 0, k: 1, hull: P.hull }) }, at)];
    }
    const fw = Math.min(wallW * 0.78, 0.34 * F), fx = b.x0 + (wallW - fw) / 2, fy = g.H * 0.1, fh = fw * 0.72, parts = pictureParts(fx, fy, fw, fh, t);
    for (let i = 0; i < 3; i++) parts.push(fade(L([fx + fw * (0.1 + i * 0.12), fy + fh * (0.9 - i * 0.015)], [fx + fw * (0.2 + i * 0.12), fy + fh * (0.9 - i * 0.015)]), 0.5));
    parts.push(...rect(fx + fw * 0.4, fy + fh + t * 3, fw * 0.2, t * 2.2));
    const rx = fw * 0.3, ry = rx * 1.3, cy = fy + fh + 0.09 * F + ry, cxo = fx + fw / 2;
    parts.push(ell(cxo, cy, rx, ry, 36), ell(cxo, cy, rx - t * 1.4, ry - t * 1.4, 36), ell(cxo, cy - ry * 0.25, rx * 0.26, rx * 0.3, 14), S([cxo - rx * 0.62, cy + ry * 0.75], [cxo - rx * 0.4, cy + ry * 0.4], [cxo, cy + ry * 0.3], [cxo + rx * 0.4, cy + ry * 0.4], [cxo + rx * 0.62, cy + ry * 0.75]), S([cxo - rx * 0.16, cy + ry * 0.2], [cxo, cy + ry * 0.35], [cxo + rx * 0.16, cy + ry * 0.2]));
    parts.push(L([b.x0, b.floorY - 0.2 * g.H], [g.W + 20, b.floorY - 0.2 * g.H]), fade(L([b.x0, b.floorY - 0.2 * g.H + 4], [g.W + 20, b.floorY - 0.2 * g.H + 4]), 0.6), L([b.x0, b.floorY - 0.02 * F], [g.W + 20, b.floorY - 0.02 * F]), L([b.x0, -20], [b.x0, b.floorY]));
    const ph = 0.17 * g.H, P = plinth(fx + fw * 0.3, b.floorY - ph, fw * 0.34, ph, Math.min(0.12 * F, fh * 0.5), t);
    return [roomEl(s, { type: 'gallery', slot: 'side', z: 6.2, trace: 26, frame: () => ({ parts, x: 0, y: 0, k: 1 }) }, at), roomEl(s, { type: 'plinth', slot: 'side', z: 6, trace: 22, frame: () => ({ parts: P.parts, x: 0, y: 0, k: 1, hull: P.hull }) }, at)];
  }

  function fireplaceR(s, at) {
    const g = s.g, b = roomBase(g), F = g.F, wallW = g.W - b.x0, cxo = b.x0 + wallW / 2, phone = g.portrait, t = (phone ? 0.004 : 0.006) * F;
    const P = phone ? { fw: 0.82, mantel: 0.13, box: 0.08, mh: 0.26, gap: 0.04, mw: 0.66 } : { fw: 0.88, mantel: 0.24, box: 0.15, mh: 0.34, gap: 0.05, mw: 0.62 };
    const fw = wallW * P.fw, mantelY = b.floorY - P.mantel * g.H, boxW = fw * 0.5, boxH = P.box * g.H, boxX = cxo - boxW / 2, mh = P.mh * g.H, my = mantelY - P.gap * g.H - mh, mw = fw * P.mw, lip = (phone ? 0.008 : 0.02) * F;
    const still = [
      L([cxo - fw / 2, b.floorY], [cxo - fw / 2, mantelY]), L([cxo + fw / 2, b.floorY], [cxo + fw / 2, mantelY]), L([cxo - fw / 2 - lip, mantelY], [cxo + fw / 2 + lip, mantelY]), L([cxo - fw / 2 - lip, mantelY - t * 1.6], [cxo + fw / 2 + lip, mantelY - t * 1.6]), L([cxo - fw / 2 - lip, mantelY], [cxo - fw / 2 - lip, mantelY - t * 1.6]), L([cxo + fw / 2 + lip, mantelY], [cxo + fw / 2 + lip, mantelY - t * 1.6]),
      L([boxX, b.floorY], [boxX, b.floorY - boxH * 0.7]), arc(cxo, b.floorY - boxH * 0.7, boxW / 2, boxH * 0.3, Math.PI, TAU, 18), L([boxX + boxW, b.floorY - boxH * 0.7], [boxX + boxW, b.floorY]),
      L([boxX - t * 2, b.floorY], [boxX + boxW + t * 2, b.floorY]), fade(L([boxX, b.floorY - boxH * 0.12], [boxX + boxW, b.floorY - boxH * 0.12]), 0.6),
      S([boxX + boxW * 0.2, b.floorY - 0.1 * boxH], [boxX + boxW * 0.5, b.floorY - 0.2 * boxH], [boxX + boxW * 0.8, b.floorY - 0.1 * boxH]), S([boxX + boxW * 0.28, b.floorY - 0.27 * boxH], [boxX + boxW * 0.52, b.floorY - 0.37 * boxH], [boxX + boxW * 0.74, b.floorY - 0.27 * boxH]),
      ...dbl(cxo - mw / 2, my + mh * 0.12, mw, mh * 0.88, t * 1.3), arc(cxo, my + mh * 0.12, mw / 2, mh * 0.12, Math.PI, TAU, 22),
      fade(L([cxo - mw * 0.3, my + mh * 0.6], [cxo - mw * 0.1, my + mh * 0.3]), 0.5), fade(L([cxo - mw * 0.18, my + mh * 0.7], [cxo + mw * 0.05, my + mh * 0.38]), 0.4),
    ];
    if (!phone) still.push(L([cxo - fw / 2 - lip, b.floorY - 0.2 * g.H], [b.x0 - 6, b.floorY - 0.2 * g.H]), L([b.x0, -20], [b.x0, b.floorY]));
    const candles = phone ? [] : [-fw * 0.38, fw * 0.38].map(dx => ({ x: cxo + dx, y: mantelY - t * 1.6 }));
    for (const c of candles) still.push(L([c.x, c.y], [c.x, c.y - 0.055 * g.H]), L([c.x - t * 1.5, c.y], [c.x + t * 1.5, c.y]), L([c.x - t, c.y - 0.055 * g.H], [c.x + t, c.y - 0.055 * g.H]));
    const hull = [[[cxo - fw / 2 - lip, mantelY - t * 1.6], [cxo + fw / 2 + lip, mantelY - t * 1.6], [cxo + fw / 2, b.floorY], [cxo - fw / 2, b.floorY]]];
    return [roomEl(s, {
      type: 'fireplace', slot: 'side', z: 6, trace: phone ? 20 : 26,
      frame: (age, tracing) => {
        const parts = [...still];
        if (!tracing) {
          for (let i = 0; i < 3; i++) { const fx0 = boxX + boxW * (0.3 + i * 0.2), sw = Math.sin(age * 2.3 + i * 1.7) * boxW * 0.04, hh = boxH * (0.35 + 0.1 * Math.sin(age * 3.1 + i)), y0 = b.floorY - 0.2 * boxH; parts.push(fade(S([fx0, y0], [fx0 + sw, y0 - hh * 0.5], [fx0 - sw * 0.5, y0 - hh]), 0.8)); }
          for (const c of candles) parts.push(fade(S([c.x, c.y - 0.06 * g.H], [c.x + Math.sin(age * 3 + c.x) * t, c.y - 0.07 * g.H], [c.x, c.y - 0.085 * g.H]), 0.8));
        }
        return { parts, x: 0, y: 0, k: 1, hull };
      },
    }, at)];
  }

  const BENCH_HULL = [[[-2, -11], [34, -11], [34, -9.4], [-2, -9.4]], [[-0.1, -9.4], [0.9, -9.4], [0.9, 0], [-0.1, 0]], [[31.1, -9.4], [32.1, -9.4], [32.1, 0], [31.1, 0]]];

  function benchF(s, at) {
    const g = s.g, u = g.u, pts = [L([-2, -11], [34, -11]), L([-2, -9.4], [34, -9.4]), L([-2, -11], [-2, -9.4]), L([34, -11], [34, -9.4]), L([0, -9.4], [0, 0]), L([32, -9.4], [32, 0]), L([0.8, -9.4], [0.8, -2]), L([31.2, -9.4], [31.2, -2]), fade(L([0, -3], [32, -3]), 0.5), fade(S([2, -10.4], [16, -10.8], [30, -10.4]), 0.6)];
    const post = x => [L([x, 0], [x, -20]), ell(x, -21.2, 1.2, 1.2, 10), ell(x, 0, 2.6, 0.5, 14), L([x - 1, -20], [x + 1, -20])];
    const parts = g.portrait ? pts : [...pts, ...post(42), ...post(58), S([42, -19], [46, -16.4], [50, -15.6], [54, -16.4], [58, -19])];
    return [roomEl(s, { type: 'bench', slot: 'fore', z: 2.5, trace: 18, pens: 3, frame: () => ({ parts, x: g.portrait ? winGeom(g).cx - 16 * u * 1.6 : 0, y: foreY(g), k: g.portrait ? u * 1.6 : u, hull: BENCH_HULL }) }, at)];
  }

  const CHAIR_HULL = [[3.4, -5.2], [3, -9], [1.6, -13], [1.2, -22], [2.2, -27], [4.9, -26.6], [8, -32.5], [14, -34.5], [20, -32.5], [23.1, -26.6], [25.8, -27], [26.8, -22], [26.4, -13], [25, -9], [24.6, -5.2]];
  const SIDE_TABLE_HULL = [[[35.4, -30.6], [41.6, -30.6], [43, -25.4], [34, -25.4]], [[38.2, -25.4], [38.8, -25.4], [38.8, -18], [38.2, -18]], [[33.5, -19], [35, -19.9], [38.5, -20.1], [42, -19.9], [43.5, -19], [43.5, -18.2], [42, -17.3], [35, -17.3], [33.5, -18.2]], [[38.2, -18], [38.8, -18], [38.8, -2.4], [38.2, -2.4]], [[34.9, -1.8], [36, -2.6], [41, -2.6], [42.1, -1.8], [41, -1.1], [36, -1.1]]];

  function armchairF(s, at) {
    const g = s.g, u = g.u;
    const chair = [S([6, -16.5], [4.6, -26], [8, -32.5], [14, -34.5], [20, -32.5], [23.4, -26], [22, -16.5]), S([6, -26], [2.2, -27], [1.2, -22], [3, -17]), S([22, -26], [25.8, -27], [26.8, -22], [25, -17]),
      S([3, -9], [1.6, -13], [4, -16.4], [8, -16.8]), S([25, -9], [26.4, -13], [24, -16.4], [20, -16.8]), S([3, -9], [14, -8.2], [25, -9]), S([3.4, -5.2], [14, -4.6], [24.6, -5.2]), L([3, -9], [3.4, -5.2]), L([25, -9], [24.6, -5.2]),
      S([8, -16.8], [14, -15.4], [20, -16.8]), L([5, -5], [4.2, 0]), L([23, -5], [23.8, 0]), fade(ell(11, -27, 0.45, 0.45, 6), 0.7), fade(ell(17, -27, 0.45, 0.45, 6), 0.7), fade(ell(14, -23, 0.45, 0.45, 6), 0.7)];
    const table = [ell(38.5, -19, 5, 0.9, 20), ell(38.5, -18.2, 5, 0.9, 20), L([38.5, -18], [38.5, -2.6]), ell(38.5, -1.8, 3.6, 0.7, 14), S([35.5, -2.2], [37, -3], [38.5, -3.6]), S([41.5, -2.2], [40, -3], [38.5, -3.6]), ell(38.5, -20, 1.8, 0.45, 10), L([38.5, -20.4], [38.5, -25]), L([35.4, -30.6], [41.6, -30.6]), L([35.4, -30.6], [34, -25.4]), L([41.6, -30.6], [43, -25.4]), S([34, -25.4], [38.5, -24.6], [43, -25.4])];
    const hull = [CHAIR_HULL, ...SIDE_TABLE_HULL];
    return [roomEl(s, {
      type: 'armchair', slot: 'fore', z: 2.5, trace: 18, pens: 3,
      frame: (age, tracing) => {
        const parts = [...chair, ...table];
        if (!tracing) { const p = 0.55 + 0.25 * Math.sin(age * 0.6); for (let i = -1; i <= 1; i++) parts.push(fade(L([38.5 + i * 2.2, -24.2], [38.5 + i * 3.4, -22 + i * 0.1]), 0.5 * p)); }
        return { parts, x: 0, y: foreY(g), k: u * foreK(g), hull };
      },
    }, at)];
  }

  function keystoneW(s, at) {
    const g = s.g, w = winGeom(g), t = w.t, out = (g.portrait ? 2.4 : 3.6) * t, parts = [];
    parts.push(arc(w.cx, w.spring, w.ww / 2 + out, w.rise + out, Math.PI, TAU, 56), L([w.x0 - out, w.sill], [w.x0 - out, w.spring]), L([w.x1 + out, w.sill], [w.x1 + out, w.spring]));
    const ks = [[w.cx - 1.6 * t, w.spring - w.rise - out], [w.cx + 1.6 * t, w.spring - w.rise - out], [w.cx + 1.1 * t, w.spring - w.rise - t], [w.cx - 1.1 * t, w.spring - w.rise - t]];
    parts.push(L(ks[0], ks[1]), L(ks[1], ks[2]), L(ks[2], ks[3]), L(ks[3], ks[0]));
    for (const sd of [-1, 1]) parts.push(L([w.cx + sd * (w.ww / 2 + out), w.spring + w.rise * 0.06], [w.cx + sd * (w.ww / 2 + out - 1.4 * t), w.spring + w.rise * 0.06]), fade(L([w.cx + sd * (w.ww / 2 + out), w.sill - t * 4], [w.cx + sd * (w.ww / 2 + out - 2.2 * t), w.sill - t * 4]), 0.6));
    return [roomEl(s, { type: 'keystone', slot: 'frame', z: 39, trace: 14, pens: 3, frame: () => ({ parts: slips(parts, 77, 0.003 * g.F), x: 0, y: 0, k: 1 }) }, at)];
  }

  function curtainsW(s, at) {
    const g = s.g, b = roomBase(g), w = b.w, phone = g.portrait, parts = [], hull = [], reach = (phone ? 0.03 : 0.06) * g.F, hang = (phone ? 0.02 : 0.05) * g.F;
    const rodY = Math.max(10, w.top - (phone ? 0.02 : 0.035) * g.F), bottom = b.floorY - 0.005 * g.F, tieT = 0.58, span = bottom - rodY;
    parts.push(L([w.x0 - reach, rodY], [w.x1 + reach, rodY]), ell(w.x0 - reach, rodY, 0.007 * g.F, 0.007 * g.F, 8), ell(w.x1 + reach, rodY, 0.007 * g.F, 0.007 * g.F, 8));
    for (const sd of [-1, 1]) {
      const edge = sd < 0 ? w.x0 - hang : w.x1 + hang, width = phone ? 0.25 * w.ww : Math.min(0.2 * w.ww, 0.1 * g.F * 1.6);
      const inner = tt => edge - sd * (width * (1 - 0.55 * Math.exp(-(((tt - tieT) / 0.16) ** 2)) + 0.25 * tt));
      const folds = [0, 0.55, 1].map(f => catmull(Array.from({ length: 10 }, (_, i) => { const tt = i / 9; return [lerp(edge, inner(tt), f) + sd * Math.sin(tt * 6 + f * 5) * 0.003 * g.F, rodY + 0.012 * g.F + (span - 0.012 * g.F) * tt]; })));
      folds.forEach((pts, i) => parts.push({ pts, a: i === 1 ? 0.7 : 1 }));
      hull.push([...folds[0], ...folds[2].slice().reverse()]);
      const ty = rodY + span * tieT;
      parts.push(L([edge, ty], [inner(tieT), ty + 0.004 * g.F]));
    }
    return [roomEl(s, { type: 'curtains', slot: 'frame', z: 39, trace: 14, pens: 4, frame: () => ({ parts, x: 0, y: 0, k: 1, hull }) }, at)];
  }

  function bookcaseLite(g) {
    const floorY = g.H * 0.9, x0 = g.W - 0.42 * g.F, x1 = g.W + 30, sh = 0.13 * g.F, pt = 0.012 * g.F, r = mulberry(71);
    const frame = [L([x0, floorY], [x0, -20]), L([x0 + pt, floorY - 0.02 * g.F], [x0 + pt, -20]), L([x0, floorY], [x1, floorY]), L([x0 + pt, floorY - 0.02 * g.F], [x1, floorY - 0.02 * g.F])], books = [];
    for (let y = floorY - 0.02 * g.F, j = 0; y > -sh; y -= sh, j++) {
      if (j > 0) frame.push(L([x0 + pt, y], [x1, y]));
      let x = x0 + pt + 0.004 * g.F;
      while (x < x1) {
        const roll = r();
        if (roll < 0.3) { x += 0.05 * g.F; continue; }
        if (roll < 0.32) { const w = 0.055 * g.F; for (let q = 0; q < 3; q++) { const bh = 0.012 * g.F, by = y - 0.006 * g.F - bh * (q + 1); books.push({ parts: rect(x + q * 0.003 * g.F, by, w - q * 0.006 * g.F, bh), w }); } x += w + 0.006 * g.F; continue; }
        const w = g.F * (0.014 + 0.016 * r()), h = (sh - 0.006 * g.F) * (0.6 + 0.32 * r()), by = y - 0.006 * g.F;
        const parts = [L([x, by], [x, by - h]), L([x, by - h], [x + w, by - h]), L([x + w, by - h], [x + w, by])];
        if (r() < 0.18) parts.push(fade(L([x + w * 0.15, by - h * 0.2], [x + w * 0.85, by - h * 0.2]), 0.6));
        books.push({ parts, w });
        x += w + (r() < 0.3 ? 0.004 * g.F : 0);
      }
    }
    const lx = x0 - 0.03 * g.F, ltop = Math.max(g.H * 0.08, floorY - 6.5 * sh), rail = [L([lx - 0.03 * g.F, floorY], [lx + 0.02 * g.F, ltop]), L([lx + 0.006 * g.F, floorY], [lx + 0.056 * g.F, ltop])];
    for (let i = 1; i < 10; i++) { const tt = i / 10; rail.push(L([lerp(lx - 0.03 * g.F, lx + 0.02 * g.F, tt), lerp(floorY, ltop, tt)], [lerp(lx + 0.006 * g.F, lx + 0.056 * g.F, tt), lerp(floorY, ltop, tt)])); }
    return { still: [...frame, ...books.flatMap(b => b.parts), ...rail], books, hull: [[[x0, floorY], [x0, -20], [x1, -20], [x1, floorY]]], floorY, x0 };
  }

  function phoneCase(g) {
    const b = roomBase(g), x0 = b.x0 + 0.03 * g.W, x1 = g.W + 30, top = 0.06 * g.H, floorY = b.floorY, pt = 0.01 * g.F, n = Math.max(5, Math.round((floorY - top) / (0.13 * g.F))), sh = (floorY - top) / n, r = mulberry(73), books = [];
    const frame = [L([x0, floorY], [x0, top]), L([x0 + pt, floorY], [x0 + pt, top + pt]), L([x0 - pt * 0.6, top], [x1, top]), L([x0 + pt, top + pt], [x1, top + pt])];
    for (let j = 0; j < n; j++) {
      const y = floorY - j * sh;
      if (j > 0) frame.push(L([x0 + pt, y], [x1, y]));
      let x = x0 + pt + (0.01 + r() * 0.06) * g.F;
      const stop = Math.min(g.W - 6, x + (0.15 + r() * 0.35) * (g.W - x0));
      while (x < stop) {
        const w = g.F * (0.012 + 0.012 * r()), h = (sh - 1.5 * pt) * (0.55 + 0.3 * r()), by = y - 0.004 * g.F;
        books.push({ parts: [L([x, by], [x, by - h]), L([x, by - h], [x + w, by - h]), L([x + w, by - h], [x + w, by])], w });
        x += w;
      }
    }
    return { still: [...frame, ...books.flatMap(q => q.parts)], books, hull: [[[x0 - pt * 0.6, floorY], [x0 - pt * 0.6, top], [x1, top], [x1, floorY]]], floorY, x0 };
  }

  function bookcaseEl(s, at) {
    const B = s.g.portrait ? phoneCase(s.g) : bookcaseLite(s.g);
    let slide = { book: null, at: -99 };
    return s.add({
      type: 'bookcase', slot: 'side', z: 6, born: at, trace: s.g.portrait ? 20 : 30, pens: 5,
      frame(age, tracing) {
        if (tracing) return { parts: B.still, x: 0, y: 0, k: 1, hull: B.hull };
        const cyc = Math.floor(age / 21);
        if (cyc !== slide.at) { const rr = mulberry(cyc * 31 + 5); slide = { at: cyc, book: B.books[Math.floor(rr() * B.books.length)] }; }
        const p = frac(age / 21), out = clamp01(Math.sin(Math.PI * clamp01((p - 0.1) / 0.35))), parts = B.still.slice();
        if (out > 0 && slide.book) parts.push(...move(slide.book.parts, ([x, y]) => [x - out * slide.book.w * 0.5, y - out * 2]).map(c => fade(c, 0.9)));
        return { parts, x: 0, y: 0, k: 1, hull: B.hull };
      },
    });
  }

  function leanFrames(s, cap) {
    const g = s.g, W = windowParts(g), B = roomBase(g);
    cap.window = { ...cap.window, frame: () => ({ parts: W.parts.filter((_, i) => ![7, 9, 11].includes(i)), x: 0, y: 0, k: 1 }) };
    const floor = [L([-10, B.floorY], [g.W + 10, B.floorY]), fade(L([-10, B.floorY - 0.012 * g.F], [B.x0, B.floorY - 0.012 * g.F]), 0.7)];
    for (let i = -6; i <= 6; i += 4) { const fx = g.W / 2 + i * 0.16 * g.F, dx = fx - g.W / 2, dy = B.floorY - g.hY, t2 = (g.H + 20 - g.hY) / dy; floor.push(fade(L([fx, B.floorY], [g.W / 2 + dx * t2, g.H + 20]), 0.5)); }
    cap.floor = { ...cap.floor, frame: () => ({ parts: floor, x: 0, y: 0, k: 1 }) };
  }

  function phoneWindowParts(g, w) {
    const { x0, x1, cx, spring, sill, rise, t, ww } = w, parts = [];
    parts.push(L([x0 - t, sill], [x0 - t, spring]), arc(cx, spring, ww / 2 + t, rise + t, Math.PI, TAU, 40), L([x1 + t, spring], [x1 + t, sill]));
    parts.push(L([x0, sill], [x0, spring]), arc(cx, spring, ww / 2, rise, Math.PI, TAU, 40), L([x1, spring], [x1, sill]));
    for (const o of [-t * 0.18, t * 0.18]) parts.push(fade(L([cx + o, sill], [cx + o, w.archY(cx + o)]), 0.8), fade(L([x0, spring + o], [x1, spring + o]), 0.8));
    parts.push(L([x0 - 2 * t, sill], [x1 + 2 * t, sill]), L([x0 - 2 * t, sill + 0.7 * t], [x1 + 2 * t, sill + 0.7 * t]), L([x0 - 2 * t, sill], [x0 - 2 * t, sill + 0.7 * t]), L([x1 + 2 * t, sill], [x1 + 2 * t, sill + 0.7 * t]));
    return slips(parts, 601, 0.004 * g.F);
  }

  function motesFrame(g, w, floorY, n) {
    const motes = Array.from({ length: n }, (_, i) => { const r = mulberry(i * 13 + 2); return [r(), r(), r() * TAU, 0.3 + r() * 0.5]; });
    return age => {
      const parts = [];
      for (const [a, b, ph, sp] of motes) {
        const t = frac(b + age * 0.004 * sp), x = lerp(w.x0, w.x1, a) - t * 0.25 * w.ww + Math.sin(age * 0.3 + ph) * 4, y = lerp(w.spring, floorY, t) + Math.sin(age * 0.5 + ph) * 3;
        parts.push({ pts: [[x, y], [x + 1.2, y + 0.6]], a: 0.5 + 0.5 * Math.sin(age * sp * 2 + ph) });
      }
      return { parts, x: 0, y: 0, k: 1 };
    };
  }

  function phoneFrames(s, cap) {
    const g = s.g, B = roomBase(g), parts = phoneWindowParts(g, B.w), table = cap.table.frame;
    cap.window = { ...cap.window, frame: () => ({ parts, x: 0, y: 0, k: 1 }) };
    const floor = [L([-10, B.floorY], [g.W + 10, B.floorY]), fade(L([-10, B.floorY - 0.008 * g.F], [B.x0, B.floorY - 0.008 * g.F]), 0.6)];
    cap.floor = { ...cap.floor, frame: () => ({ parts: floor, x: 0, y: 0, k: 1 }) };
    cap.motes = { ...cap.motes, frame: motesFrame(g, B.w, B.floorY, 6) };
    cap.table = { ...cap.table, frame: (age, tracing) => { const f = table(age, tracing); return { ...f, y: foreY(g), k: f.k * foreK(g) }; } };
  }

  function roomMoth(s) {
    const el = spawnMoth(s), frame = el.frame, g = s.g, K = foreK(g), y0 = foreY(g);
    if (g.portrait) el.frame = age => { const f = frame(age); return { ...f, x: f.x * K, y: y0 + (f.y - g.H) * K }; };
    return el;
  }

  const ROOMS = ['library', 'museum', 'mansion'];
  const VIEW = { library: seaView, museum: plazaView, mansion: gardenView };
  const SLOT_AT = { R: 34, F: 48, W: 24, V: 0 };
  const LIB_STAGES = ['pure', 'mixed', 'nearly'];

  function captureLibrary(s) {
    const list = [], cap = Object.create(s);
    cap.add = el => { list.push(el); return el; };
    libraryAnchors(cap, 0);
    const by = {};
    for (const el of list) by[el.type] = el;
    return { by, geom: cap.windowGeom, windowEl: by.window };
  }

  const ROOM_DESIGN = {
    library: { R: (s, at) => [bookcaseEl(s, at)], F: (s, at) => [s.add({ ...s.lib.proto.table, born: at })], W: () => [] },
    museum: { R: galleryR, F: benchF, W: keystoneW },
    mansion: { R: fireplaceR, F: armchairF, W: curtainsW },
  };

  function roomOf(L, slot) { return L.order.indexOf(slot) < L.k ? L.to : L.leg; }

  function roomEvents(L) {
    return roomOf(L, 'F') === 'library' ? { moth: { first: 6, every: [40, 80], max: () => 1, spawn: roomMoth } } : {};
  }

  function makeView(s, seed) {
    const v = Object.create(Scene.prototype);
    Object.assign(v, { stage: s.stage, dpr: s.dpr, inkSoft: true, floorOn: true, seed, changeAt: Infinity, g: s.g, module: {}, noteScene: { age: 0, reducedMotion: false } });
    let canvas = null, ctx = null;
    Object.defineProperty(v, 'canvas', { get() { if (!canvas) { canvas = document.createElement('canvas'); canvas.width = s.canvas.width; canvas.height = s.canvas.height; } return canvas; }, configurable: true });
    Object.defineProperty(v, 'ctx', { get() { return v.paintCtx ?? (ctx ??= v.canvas.getContext('2d')); }, configurable: true });
    Object.defineProperty(v, 'mask', { get: () => s.mask, configurable: true });
    v.blank('view');
    return v;
  }

  function shuffled(random, list) {
    const out = list.slice();
    for (let i = out.length - 1; i > 0; i--) { const j = Math.floor(random() * (i + 1)); [out[i], out[j]] = [out[j], out[i]]; }
    return out;
  }

  function attachView(s, v) {
    s.lib.view = v;
    Object.defineProperty(v, 'mask', { get: () => s.mask, configurable: true });
  }

  function drawViewItems(s) {
    const v = s.lib.view, now = v.t, ctx = s.ctx;
    const items = v.els.map(e => [e, e.zAt ? e.zAt(now - e.born) : e.z]).sort((x, y) => y[1] - x[1]);
    const accessor = Object.getOwnPropertyDescriptor(v, 'ctx')?.get, saved = accessor ? null : v.ctx;
    if (accessor) v.paintCtx = ctx; else v.ctx = ctx;
    try { for (const [e, z] of items) if (now >= e.born) v.drawOne(e, z, now, 1); }
    finally { if (accessor) v.paintCtx = null; else v.ctx = saved; }
  }

  function renderRoom(s, outside = 0) {
    const { ctx, g, dpr } = s, now = s.t;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.globalCompositeOperation = 'source-over';
    ctx.clearRect(0, 0, g.W, g.H);
    ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    if (s.lib.view) {
      drawViewItems(s);
      const o = s.windowGeom.opening;
      ctx.globalCompositeOperation = 'destination-out';
      ctx.fillStyle = '#000';
      ctx.beginPath(); ctx.rect(-2, -2, g.W + 4, g.H + 4); ctx.moveTo(o[0][0], o[0][1]);
      for (const p of o.slice(1)) ctx.lineTo(p[0], p[1]);
      ctx.closePath(); ctx.globalAlpha = 1 - outside; ctx.fill('evenodd'); ctx.globalAlpha = 1;
      ctx.globalCompositeOperation = 'source-over';
    }
    const items = s.els.map(e => [e, e.zAt ? e.zAt(now - e.born) : e.z]).sort((x, y) => y[1] - x[1]);
    for (const [e, z] of items) if (now >= e.born) s.drawOne(e, z, now, 1);
    if (s.inkSoft) {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.globalCompositeOperation = 'destination-out';
      ctx.globalAlpha = 0.62;
      ctx.drawImage(s.mask, 0, 0);
      ctx.globalAlpha = 1;
      ctx.globalCompositeOperation = 'source-over';
    }
  }

  function libraryOpen(s, entry) {
    const stageIdx = Math.max(0, LIB_STAGES.indexOf(entry.stage)), leg = ROOMS.includes(entry.variant) ? entry.variant : 'library';
    const random = mulberry((entry.seed ^ 0x11b7a) >>> 0), k = [0, 2, 3][stageIdx];
    if (s.g.portrait) s.g = phoneGeom(s.g, PORTRAIT_HY, s.g.u * 0.75);
    const cap = captureLibrary(s);
    if (s.g.portrait) phoneFrames(s, cap.by); else leanFrames(s, cap.by);
    s.lib = { leg, to: ROOMS[(ROOMS.indexOf(leg) + 1) % 3], k, order: shuffled(random, ['R', 'V', 'F', 'W']), random, clock: 0, xchg: null, proto: cap.by, slots: {}, view: null, carried: false };
    s.windowGeom = winGeom(s.g); s.windowEl = cap.windowEl;
    for (const type of ['window', 'floor', 'motes']) s.add({ ...cap.by[type] });
    const L = s.lib;
    for (const slot of ['R', 'F', 'W']) L.slots[slot] = ROOM_DESIGN[roomOf(L, slot)][slot](s, SLOT_AT[slot]);
    const v = makeView(s, s.seed + 5);
    VIEW[roomOf(L, 'V')].build(v, 0);
    L.slots.V = v.els.slice();
    attachView(s, v);
    if (entry.opening === false || entry.reducedMotion) v.fastForward(90);
    L.nextAt = 40 + random() * 25;
    s.setTheme({ id: 'library', name: 'Library', events: roomEvents(L) });
    s.render = function () { renderRoom(this); };
    return s.theme;
  }

  function startSlot(s) {
    const L = s.lib, slot = L.order[L.k], T0 = s.t + 0.2, owner = slot === 'V' ? L.view : s;
    const keepOcean = slot === 'V' && L.carried && (L.carryTags ?? []).includes('ocean');
    let end = T0 + 6;
    if (!keepOcean) {
      const olds = slot === 'V' ? L.view.els.slice() : L.slots[slot];
      olds.forEach((el, i) => { const dur = 11 + L.random() * 6, delay = (i % 7) * 0.8 + L.random() * 2; owner.retire(el, T0 + delay, dur, 'fade'); end = Math.max(end, T0 + delay + dur); });
      if (slot === 'V') {
        L.view.module = {};
        const before = new Set(L.view.els);
        VIEW[L.to].build(L.view, T0 + 3);
        L.slots.V = L.view.els.filter(e => !before.has(e));
      } else L.slots[slot] = ROOM_DESIGN[L.to][slot](s, T0 + 3);
      for (const el of L.slots[slot]) end = Math.max(end, el.born + (el.trace ?? 0) + (el.fadeIn ?? 0));
    }
    L.xchg = { slot, end: end + 2 };
    const events = roomEvents({ ...L, k: L.k + (slot === 'F' ? 1 : 0) });
    s.theme = { ...s.theme, events };
    if (!events.moth) delete s.next.moth;
  }

  function libraryUpdate(s, dt, { drifting }) {
    const L = s.lib;
    L.clock += dt;
    if (L.view) { L.view.noteScene.exitRequested = s.noteScene.exitRequested; R.advance(L.view, dt, drifting); }
    if (L.xchg) {
      if (s.t >= L.xchg.end) {
        L.xchg = null; L.k++;
        if (L.k >= 4) { L.leg = L.to; L.to = ROOMS[(ROOMS.indexOf(L.leg) + 1) % 3]; L.k = 0; L.order = shuffled(L.random, ['R', 'V', 'F', 'W']); }
        L.nextAt = L.clock + 12 + L.random() * 14;
      }
      return;
    }
    if (drifting && L.clock >= L.nextAt) startSlot(s);
  }

  R.registerScene({
    id: 'library',
    variants: ROOMS,
    stages: LIB_STAGES,
    fixedPoints: ['the arched window and its sill'],
    life: 'Dust motes, a moth, steam from the cup; in the museum a fountain, cars, a tram and strollers; in the mansion firelight, falling leaves and a butterfly. None of it changes the room.',
    settle: 90,
    open: libraryOpen,
    update: libraryUpdate,
    state(s) {
      const L = s.lib;
      return { variant: L.leg, stage: L.k === 0 ? 'pure' : L.k < 3 ? 'mixed' : 'nearly', tags: ['room', 'window', 'floodable'], calm: !L.xchg, handover: { scrollSpeed: 0, phase: s.t, room: L.leg } };
    },
    exits() { return ['T2', 'T3']; },
    nestedScenes(s) { return s.lib.view ? [s.lib.view] : []; },
  });

  /* ───────────────────────── T1: the coast becomes the view through the window ───────────────────────── */
  const T1_AT = { window: [4, 24], floor: [38, 8], bookcase: [26, 30], table: [36, 18], motes: [50, 0] };

  R.registerTransition({
    id: 'T1',
    accepts(a, b) {
      const tags = a.tags ?? [];
      return (tags.includes('outdoor') || tags.includes('ocean')) && !tags.includes('room') && b.id === 'library' && b.variant === 'library' && b.stage === 'pure';
    },
    create({ from, to, fromState, reducedMotion }) {
      const L = to.lib;
      L.view = null;
      const finish = () => { attachView(to, from); L.carried = true; L.carryTags = fromState.tags; L.nextAt = L.clock + 28 + L.random() * 20; };
      function paint(ctx, outside) {
        const view = L.view; L.view = from;
        try { renderRoom(to, outside); } finally { L.view = view; }
        ctx.drawImage(to.canvas, 0, 0, to.g.W, to.g.H);
      }
      if (reducedMotion) return { duration: 0.001, render(ctx) { paint(ctx, 0); }, finish };
      const base = to.t;
      for (const el of to.els) {
        const spec = T1_AT[el.type];
        if (spec) { el.born = base + spec[0]; el.trace = spec[1]; if (el.type === 'motes') el.fadeIn = 8; }
        else { el.born = base + 54; el.trace = 0; el.fadeIn = 4; }
      }
      return {
        duration: 60,
        render(ctx, p, elapsed) {
          paint(ctx, elapsed < 24 ? 1 : 1 - ease(clamp01((elapsed - 24) / 20)));
        },
        finish,
      };
    },
  });

  R.registerScene({
    id: 'coast',
    variants: ['coast', 'lake'],
    stages: STAGES,
    fixedPoints: ['near left bank (dune, then pine bank)', 'far right island (lighthouse island, then mountain crag)', 'horizon'],
    life: 'Waves breathe, boats and gulls cross, flowers open on the bank, a bee and butterflies visit; the lake has an eagle, a canoe, rising fish, goats and a train on the viaduct. None of it changes the landscape.',
    settle: 90,
    open: coastOpen,
    update: coastUpdate,
    state(s) {
      const c = s.cd, idx = c.dir > 0 ? c.land : 3 - c.land;
      return {
        variant: c.dir > 0 ? 'coast' : 'lake', stage: STAGES[idx], landscape: LAND_NAMES[c.land],
        tags: ['outdoor', 'water'], calm: !c.xchg && s.alive('train') === 0 && s.alive('goats') === 0,
        handover: { scrollSpeed: 0, phase: s.t, landscape: LAND_NAMES[c.land] },
      };
    },
    exits() { return ['T1', 'T2', 'T3']; },
    nestedScenes() { return []; },
  });
})();
