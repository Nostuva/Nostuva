(() => {
  const rr = (r, a, b) => a + (b - a) * r();
  const pick = (r, list) => list[Math.floor(r() * list.length)];
  const sm = (a, b, v) => ease(clamp01((v - a) / (b - a)));
  const rot2 = ([x, y], a) => { const c = Math.cos(a), s = Math.sin(a); return [x * c - y * s, x * s + y * c]; };
  const gauss = r => (r() + r() + r() - 1.5) / 0.7;
  const toneSea = z => 0.4 + 0.6 * clamp01((Math.log(55) - Math.log(Math.max(z, 3.4))) / (Math.log(55) - Math.log(3.4)));
  const bez = (a, b, c, n) => Array.from({ length: n + 1 }, (_, i) => { const t = i / n, u = 1 - t; return [u * u * a[0] + 2 * u * t * b[0] + t * t * c[0], u * u * a[1] + 2 * u * t * b[1] + t * t * c[1]]; });
  function ribbon(c, wf) {
    const n = c.length, left = [], right = [];
    for (let i = 0; i < n; i++) {
      const a = c[Math.max(0, i - 1)], b = c[Math.min(n - 1, i + 1)], dx = b[0] - a[0], dy = b[1] - a[1], d = Math.hypot(dx, dy) || 1, w = wf(i / (n - 1));
      left.push([c[i][0] - (dy / d) * w, c[i][1] + (dx / d) * w]);
      right.push([c[i][0] + (dy / d) * w, c[i][1] - (dx / d) * w]);
    }
    return [...left, ...right.reverse(), left[0]];
  }

  function seaGeo(g) {
    const hs = g.H * 0.48, camH = 1.7, F = g.F;
    return { W: g.W, H: g.H, F, hs, camH, portrait: g.portrait, ys: g.H * (g.portrait ? 0.062 : 0.078), ppm: z => F / z, floorY: z => hs + (camH * F) / z, zOfY: y => (camH * F) / Math.max(y - hs, 1) };
  }

  function makeTide(sea, T0, rises) {
    const t0 = T0 + 1.5, dur = 76, y0 = sea.H * 1.05, y1 = sea.ys, amp = 0.0042 * sea.F;
    const shape = u => 0.72 * u + 0.28 * ease(u);
    const yOf = u => lerp(y0, y1, shape(u));
    const base = t => (rises ? yOf(clamp01((t - t0) / dur)) : y1);
    const tOf = y => { let lo = 0, hi = 1; for (let i = 0; i < 22; i++) { const m = (lo + hi) / 2; if (yOf(m) > y) lo = m; else hi = m; } return t0 + dur * hi; };
    const at = (x, t, tw = t) => base(t) + amp * (Math.sin(x / (0.11 * sea.F) - tw * 0.9) + 0.55 * Math.sin(x / (0.043 * sea.F) + tw * 1.3 + 1.7));
    return { base, at, tOf, amp, rises, tEnd: rises ? t0 + dur : 0 };
  }

  function belowTide(tide, sea) {
    let key = -1, pts = [];
    return (ctx, now) => {
      if (now > tide.tEnd + 1) { ctx.rect(-20, -20, sea.W + 40, sea.H + 40); return; }
      if (key !== now) {
        key = now;
        pts = [];
        for (let x = -20; x < sea.W + 40; x += Math.max(14, sea.F * 0.014)) pts.push([x, tide.at(x, now) + 1]);
      }
      ctx.moveTo(-20, sea.H + 40);
      for (const [x, y] of pts) ctx.lineTo(x, y);
      ctx.lineTo(sea.W + 40, sea.H + 40);
      ctx.closePath();
    };
  }

  function sink(s, c) {
    const { tide, sea } = c, D = 0.2 * sea.F, step = 0.012 * sea.F, A = 0.0045 * sea.F, pad = 1.7 * tide.amp;
    const qa = d => (d <= 0 ? 1 : Math.round(Math.pow(clamp01(1 - d / D), 1.4) * 8) / 8);
    function displace([x, y], d, now, ph) {
      if (d <= 0) return [x, y];
      const m = sm(0, 0.06 * sea.F, d), k = d / D;
      const dx = m * (A * (1 + 1.8 * k) * Math.sin(y / (0.045 * sea.F) + now * 1.5 + ph) + 0.6 * A * Math.sin(y / (0.017 * sea.F) - now * 2.4) + 0.012 * sea.F * k * Math.sin(now * 0.8 + ph * 1.7)) + 0.12 * d * m;
      const dy = -0.3 * d * m + m * 0.003 * sea.F * Math.sin(x / (0.05 * sea.F) + now * 1.8);
      return [x + dx, y + dy];
    }
    function submerge(f, now, idx) {
      const map = mapper(f), top = tide.base(now) - pad, bot = tide.base(now) + pad, parts = [];
      let pi = 0;
      for (const c of f.parts) {
        pi++;
        const p = c.pts, n = p.length;
        if (n < 2) continue;
        const m = new Array(n);
        let lo = 1e9, hi = -1e9;
        for (let i = 0; i < n; i++) { const q = map(p[i][0], p[i][1]); m[i] = q; if (q[1] < lo) lo = q[1]; if (q[1] > hi) hi = q[1]; }
        if (hi <= top) { parts.push({ pts: m, a: c.a }); continue; }
        if (lo >= bot + D) continue;
        const base = c.a ?? 1, ph = (idx * 7 + pi) * 1.37;
        let run = null, rq = -1;
        for (let i = 1; i < n; i++) {
          const a = m[i - 1], b = m[i], len = Math.hypot(b[0] - a[0], b[1] - a[1]);
          const k = Math.max(a[1], b[1]) <= top ? 1 : Math.max(1, Math.ceil(len / step));
          for (let j = 0; j < k; j++) {
            const p0 = [lerp(a[0], b[0], j / k), lerp(a[1], b[1], j / k)], p1 = [lerp(a[0], b[0], (j + 1) / k), lerp(a[1], b[1], (j + 1) / k)];
            const d0 = p0[1] - tide.at(p0[0], now), d1 = p1[1] - tide.at(p1[0], now), q = qa((d0 + d1) / 2);
            if (q <= 0) { run = null; continue; }
            if (!run || rq !== q) { run = { pts: [displace(p0, d0, now, ph)], a: q * base }; rq = q; parts.push(run); }
            run.pts.push(displace(p1, d1, now, ph));
          }
        }
      }
      const hull = f.hull ? f.hull.map(poly => poly.map(([x, y]) => { const q = map(x, y); return [q[0], Math.min(q[1], top - 4)]; })) : undefined;
      return { ...f, parts, x: 0, y: 0, k: 1, dir: 1, rot: 0, lanes: undefined, hull };
    }
    s.els.slice().forEach((e, idx) => {
      const f0 = e.frame;
      e.frame = (age, tr) => { const f = f0(age, tr); return f ? submerge(f, s.t, idx) : f; };
      s.retire(e, tide.tEnd - 8, 10);
    });
  }

  function when(c, yb, yt, born, trace) {
    if (!c.tide.rises) return { born: c.T0 + born, trace };
    const b = Math.max(c.T0 + 2, c.tide.tOf(Math.min(yb, c.sea.H)) - 0.6), e = c.tide.tOf(Math.max(yt, c.sea.ys));
    return { born: b, trace: clamp(e - b + 3, trace * 0.55, 95) };
  }
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  function put(s, c, el) {
    if (c.tide.rises) el.clipPath = c.clip;
    return s.add(el);
  }

  function surfaceEl(s, c) {
    const { sea, tide } = c, F = sea.F, W = sea.W, r = mulberry(91);
    const cuts = (seed, a, b) => { const q = mulberry(seed), out = []; let x = -0.02 * W; while (x < W * 1.02) { const len = rr(q, a, b) * F, gap = rr(q, 0.003, 0.011) * F; out.push([x, x + len]); x += len + gap; } return out; };
    const main = cuts(11, 0.07, 0.26), under = cuts(23, 0.05, 0.18), mirror = [cuts(31, 0.1, 0.3), cuts(37, 0.08, 0.22)];
    const ticks = Array.from({ length: Math.round(W / (0.075 * F)) }, () => ({ x: r() * (W + 80), len: rr(r, 0.018, 0.05) * F, sp: rr(r, 0.006, 0.016) * F, ph: r() * TAU, w: rr(r, 0.25, 0.5) }));
    const bubbles = Array.from({ length: sea.portrait ? 6 : 13 }, () => ({ x: r() * W, P: rr(r, 6, 12), ph: r(), r0: rr(r, 0.0035, 0.0075) * F }));
    const line = (a, b, f) => { const n = Math.max(2, Math.ceil((b - a) / (0.012 * F))); return { pts: Array.from({ length: n + 1 }, (_, i) => { const x = a + ((b - a) * i) / n; return [x, f(x)]; }) }; };
    const born = tide.rises ? c.T0 : c.T0 + 0.5;
    return s.add({
      type: "surface", z: 0.4, born, fadeIn: tide.rises ? 3 : 7,
      frame() {
        const t = s.t, parts = [];
        for (const [a, b] of main) parts.push(line(a, b, x => tide.at(x, t)));
        for (const [a, b] of under) parts.push({ ...line(a, b, x => tide.at(x - 0.035 * F, t, t * 0.85 + 2) + 0.012 * F), a: 0.5 });
        for (const k of ticks) {
          const x = ((k.x + k.sp * t) % (W + 80)) - 40, y = tide.at(x, t), b = 0.5 + 0.5 * Math.sin(t * k.w + k.ph);
          if (b > 0.1) parts.push({ pts: catmull([[x - k.len / 2, y + 0.004 * F], [x, y + 0.012 * F], [x + k.len / 2, y + 0.004 * F]]), a: b * 0.7 });
        }
        const wm = clamp01((0.28 * sea.H - tide.base(t)) / (0.2 * sea.H));
        if (wm > 0) [[0.016, 0.5, 0], [0.04, 0.3, 1]].forEach(([off, al, i]) => { for (const [a, b] of mirror[i]) parts.push({ ...line(a, b, x => tide.at(x * 0.6 + 90 * i, t, t * 0.7 + 3 * i) - off * F), a: al * wm }); });
        if (tide.rises && t < tide.tEnd + 12) {
          const fade = clamp01((tide.tEnd + 12 - t) / 6);
          for (const b of bubbles) {
            const p = frac(t / b.P + b.ph), d = (1 - p) * 0.16 * F, x = b.x + 0.004 * F * Math.sin(t * 2 + b.ph * 9), y = tide.at(x, t) + d, rad = b.r0 * (0.7 + 0.5 * p);
            if (p < 0.9) { parts.push({ ...ell(x, y, rad, rad, 10), a: fade }, { pts: arc(x, y, rad * 0.62, rad * 0.62, 3.6, 4.6, 5).pts, a: 0.7 * fade }); }
            else { const q = (p - 0.9) / 0.1, w = rad * (1 + 3.5 * q), yy = tide.at(x, t); parts.push({ pts: catmull([[x - w, yy + 0.004 * F], [x, yy - 0.003 * F * q], [x + w, yy + 0.004 * F]]), a: (1 - q) * fade }); }
          }
        }
        return { parts, x: 0, y: 0, k: 1, tone: 1.7 };
      },
    });
  }

  function lightEl(s, c) {
    const { sea, tide } = c, F = sea.F, W = sea.W, r = mulberry(53), n = sea.portrait ? 4 : 8, slant = 0.34;
    const shafts = Array.from({ length: n }, (_, i) => ({
      x: -0.12 * W + ((i + rr(r, 0.2, 0.8)) / n) * W * 1.1, w0: rr(r, 0.03, 0.07) * F, grow: rr(r, 1.3, 1.9), len: rr(r, 0.7, 0.92), ph: r() * TAU, om: rr(r, 0.05, 0.11), zc: rr(r, 6, 18),
    }));
    const presence = (k, t) => 0.18 + 0.82 * sm(-0.25, 0.55, Math.sin(t * k.om + k.ph));
    const born = tide.rises ? tide.tEnd - 26 : c.T0 + 3;
    return put(s, c, {
      type: "light", z: 80, born, fadeIn: tide.rises ? 20 : 12,
      frame() {
        const t = s.t, parts = [];
        for (const k of shafts) {
          const p = presence(k, t), top = sea.ys + 0.006 * F, bottom = top + (sea.H * k.len - top), sway = 0.02 * F * Math.sin(t * 0.12 + k.ph), w = k.w0 * (1 + 0.15 * Math.sin(t * 0.2 + k.ph));
          for (const [off, al] of [[-1, 1], [1, 1], [0, 0.5]]) {
            const pts = [0, 0.33, 0.66, 1].map(f => [k.x + sway + off * w * (1 + (k.grow - 1) * f) * 0.5 + slant * f * (bottom - top), top + f * (bottom - top)]);
            for (let i = 0; i < 3; i++) parts.push({ pts: [pts[i], pts[i + 1]], a: al * p * [0.7, 0.4, 0.16][i] });
          }
          const yf = sea.floorY(k.zc), xf = k.x + sway + slant * (yf - top);
          for (let j = 0; j < 3; j++) {
            const rx = F * (0.03 + 0.022 * j) * (0.8 + 0.4 * k.grow / 1.9), ry = rx * 0.17;
            const pts = Array.from({ length: 22 }, (_, i) => { const a = (i / 21) * TAU; return [xf + Math.cos(a) * rx * (1 + 0.12 * Math.sin(3 * a + t * 0.8 + j)), yf + Math.sin(a) * ry * (1 + 0.18 * Math.sin(2 * a - t * 0.9 + j))]; });
            parts.push({ pts, a: p * (0.75 - 0.18 * j) });
          }
        }
        return { parts, x: 0, y: 0, k: 1, tone: 0.95 };
      },
    });
  }

  function sandEl(s, c) {
    const { sea } = c, F = sea.F, W = sea.W, r = mulberry(29), area = W * (sea.H - sea.floorY(70)), n = Math.round(area / (F * F * 0.0026));
    const marks = [];
    for (let i = 0; i < n; i++) {
      const z = Math.exp(lerp(Math.log(3), Math.log(55), Math.pow(r(), 0.72))), y = sea.floorY(z), x = r() * W, len = clamp(0.9 * sea.ppm(z) * rr(r, 0.6, 1.5), 8, 0.22 * F), amp = len * rr(r, 0.04, 0.09);
      const a = Math.pow(clamp01((Math.log(60) - Math.log(z)) / (Math.log(60) - Math.log(3))), 1.3) * 0.9 + 0.08;
      marks.push({ y, a: a * rr(r, 0.6, 1), pts: bez([x - len / 2, y], [x, y - amp * 2], [x + len / 2, y - amp * 0.2], len > 60 ? 6 : 3) });
    }
    marks.sort((a, b) => b.y - a.y);
    const parts = marks.map(m => ({ pts: m.pts, a: m.a }));
    const top = sea.floorY(70), w = when(c, sea.H, top, 5, 30);
    return put(s, c, { type: "sand", z: 60, born: w.born, trace: w.trace, pens: 5, frame: () => ({ parts, x: 0, y: 0, k: 1, tone: 0.8 }) });
  }

  function rockShape(r, w, h) {
    const N = 14, pts = [];
    for (let i = 0; i < N; i++) {
      const a = (i / N) * TAU, j = 0.9 + 0.2 * r();
      let y = -h * 0.5 + Math.sin(a) * h * 0.55 * j;
      if (y > h * 0.06) y = h * 0.06 + (y - h * 0.06) * 0.15;
      pts.push([Math.cos(a) * (w / 2) * j, y]);
    }
    const contour = catmull(pts, true), parts = [{ pts: contour }];
    const upper = pts.filter(p => p[1] < -h * 0.45);
    for (let q = 0; q < 2 && upper.length; q++) {
      const [x, y] = upper[Math.floor(r() * upper.length)];
      parts.push(fade(S([x, y], [x * 0.88 + w * 0.02, y * 0.7], [x * 0.92 - w * 0.03, y * 0.38]), 0.7));
    }
    parts.push(fade(S([-0.32 * w, -0.34 * h], [0, -0.42 * h], [0.32 * w, -0.3 * h]), 0.5));
    for (let q = 0; q < 2 && upper.length; q++) {
      const [x, y] = upper[Math.floor(r() * upper.length)], n = 3 + Math.floor(r() * 2);
      for (let i = 0; i < n; i++) { const L = rr(r, 0.14, 0.34), dx = (i - (n - 1) / 2) * 0.05; parts.push(S([x + dx * 0.5, y + 0.02], [x + dx + 0.03, y - L * 0.5], [x + dx + 0.07 + 0.03 * i, y - L]));  }
    }
    return { parts: slips(parts, Math.floor(r() * 1e6), 0.012), hull: [contour] };
  }

  function rockEl(s, c, o) {
    const { sea } = c, r = mulberry(o.seed), k = sea.ppm(o.z), shape = rockShape(r, o.w, o.h), yb = sea.floorY(o.z) - o.lift * k, w = when(c, yb, yb - o.h * k, o.at ?? 9, 10);
    return put(s, c, { type: "rock", z: o.z, born: w.born, trace: w.trace, pens: 2, frame: () => ({ parts: shape.parts, x: o.x, y: yb, k, hull: shape.hull, tone: toneSea(o.z) }) });
  }

  function reefEls(s, c) {
    const { sea } = c, r = mulberry(77), z0 = 4.1, k = sea.ppm(z0), x0 = sea.W * (sea.portrait ? 0.56 : 0.745), wM = (sea.W - x0) / k + 0.5, hM = (sea.H * (sea.portrait ? 0.2 : 0.37)) / k;
    const cap = x => hM * (0.2 + 0.8 * Math.pow(clamp01(x / wM), 1.4)), rocks = [];
    for (let row = 0; row < 3; row++) {
      for (let x = -0.1 + row * 0.4; x < wM; ) {
        const w = rr(r, 0.9, 1.7), cx = x + w / 2, cp = cap(cx);
        rocks.push({ x: x0 + cx * k, w, h: clamp(cp * 0.42 * rr(r, 0.9, 1.15), 0.3, 1.2), lift: row * 0.32 * cp, z: z0 + 0.05 * row + rocks.length * 0.002, seed: 200 + rocks.length });
        x += w * rr(r, 0.65, 0.9);
      }
    }
    rocks.sort((a, b) => Math.abs(a.x - sea.W / 2) - Math.abs(b.x - sea.W / 2));
    rocks.forEach((q, i) => rockEl(s, c, { ...q, at: 8 + i * 0.7 }));
    return { x0, k, wM, hM };
  }

  function kelpEl(s, c, o) {
    const { sea } = c, F = sea.F, k = sea.ppm(o.z), r = mulberry(o.seed), bx = o.x, by = sea.floorY(o.z) - (o.lift ?? 0) * k;
    const hSurf = (by - (sea.ys + 0.026 * F)) / k, R = 0.7, arc = (Math.PI / 2) * R, standPh = r() * TAU, detail = k > 110, bn = k > 150 ? 12 : 7;
    const stalks = Array.from({ length: o.n }, (_, i) => {
      const hb = o.canopy ? hSurf - R : Math.min(rr(r, o.len[0], o.len[1]), hSurf - 0.5), len = o.canopy ? hb + arc + rr(r, 1.0, 2.2) : hb, nodes = [];
      for (let h = rr(r, 0.5, 0.8); h < len; h += rr(r, 0.5, 0.78)) nodes.push({ h, side: nodes.length % 2 ? 1 : -1, L: rr(r, 0.6, 1.0), W: rr(r, 0.02, 0.032), ph: r() * TAU, om: rr(r, 0.012, 0.04), ang: rr(r, 0.45, 0.8) });
      return { dx: (i - (o.n - 1) / 2) * rr(r, 0.22, 0.34), hb, len, lean: rr(r, 0.08, 0.2), amp: rr(r, 0.06, 0.1), curve: rr(r, 0.05, 0.09), ph: rr(r, 0, TAU), sp: standPh + rr(r, -0.25, 0.25), nodes };
    });
    const stipe = (st, h, t, w) => {
      const u = Math.min(h, st.hb) / st.hb, span = st.hb;
      const x0 = st.dx + st.lean * u * u * span + st.curve * span * Math.pow(u, 0.7) * Math.sin(u * 4.2 + st.ph) + w * st.amp * span * Math.pow(u, 1.5) * (Math.sin(t * 0.42 - u * 2.2 + st.sp) + 0.3 * Math.sin(t * 0.9 - u * 3.5 + st.sp * 2));
      if (h <= st.hb) return [x0 * k, -h * k];
      const e = h - st.hb;
      if (e <= arc) { const a = e / R; return [(x0 + R * Math.sin(a)) * k, -(st.hb + R * (1 - Math.cos(a))) * k]; }
      return [(x0 + R + e - arc) * k, -(st.hb + R) * k];
    };
    function build(t, w, lanes) {
      const parts = [];
      stalks.forEach(st => {
        const lane = [], push = p => { lane.push(parts.length); parts.push(p); };
        for (const sg of [-1, 1]) push({ pts: S([0, 0], [sg * 0.12 * k, 0.05 * k], [sg * 0.26 * k, 0.12 * k]), a: 0.7 });
        let prev = 0;
        for (const nd of st.nodes) {
          const seg = Array.from({ length: 7 }, (_, i) => stipe(st, prev + ((nd.h - prev) * i) / 6, t, w)), p2 = seg[6];
          push({ pts: seg });
          prev = nd.h;
          const sc = lerp(1, 0.2 + 0.8 * sm(-0.55, 0.45, Math.sin(t * nd.om + nd.ph)), w), floating = nd.h > st.hb + arc * 0.5;
          if (sc > 0.3) {
            const ln = nd.L * k * sc, wd = Math.max(nd.W * k * sc, 0.7);
            let cl;
            if (floating) cl = Array.from({ length: bn + 1 }, (_, i) => { const u = i / bn; return [p2[0] + u * ln * 1.3, p2[1] + 0.006 * F + 0.008 * F * u * Math.sin(u * 5 + nd.ph + t * 0.9 * w)]; });
            else {
              const a = -Math.PI / 2 + nd.side * nd.ang, d0 = [Math.cos(a), Math.sin(a)], d1 = rot2([0.55, -0.83], w * 0.3 * Math.sin(t * 0.9 + nd.ph));
              cl = Array.from({ length: bn + 1 }, (_, i) => {
                const u = i / bn, wv = 0.07 * ln * Math.sin(u * 7 + nd.ph + t * 1.1 * w) * u, f = u - 0.45 * u * u, g = 0.95 * u * u;
                return [p2[0] + (d0[0] * f + d1[0] * g) * ln + wv, p2[1] + (d0[1] * f + d1[1] * g) * ln];
              });
            }
            push({ pts: ribbon(cl, u => wd * Math.sin(Math.PI * Math.pow(u, 0.5)) * (1 - 0.35 * u)) });
            if (detail) push(ell(p2[0], p2[1] - 0.03 * k, Math.max(0.022 * k, 1.4), Math.max(0.032 * k, 1.8), 10));
          }
        }
        lanes.push(lane);
      });
      return parts;
    }
    let cache = null;
    const top = Math.max(by - Math.max(...stalks.map(q => q.hb)) * k, sea.ys), w = when(c, by, top, o.at ?? 8, 30);
    const el = {
      type: "kelp", z: o.z, born: w.born, trace: w.trace, pens: o.n,
      frame(age, tracing) {
        const tone = toneSea(o.z);
        if (tracing) {
          if (!cache) { const lanes = []; cache = { parts: build(0, 0, lanes), lanes }; }
          return { parts: cache.parts, lanes: cache.lanes, x: bx, y: by, k: 1, tone };
        }
        return { parts: build(age, ease(clamp01((age - el.trace) / 10)), []), x: bx, y: by, k: 1, tone };
      },
    };
    return put(s, c, el);
  }

  function moteEl(s, c) {
    const { sea } = c, F = sea.F, W = sea.W, H = sea.H, n = sea.portrait ? 26 : 70, r = mulberry(17);
    const motes = Array.from({ length: n }, () => ({ x: r() * W, y: r() * H, ph: r() * TAU, sp: rr(r, 0.4, 1.2), z: Math.exp(rr(r, Math.log(4), Math.log(40))) }));
    return put(s, c, {
      type: "motes", z: 20, born: c.tide.rises ? c.tide.tEnd - 40 : c.T0 + 6, fadeIn: 10,
      frame() {
        const t = s.t, parts = [];
        for (const m of motes) {
          const x = (((m.x + t * 0.012 * F * m.sp / (m.z / 8)) % (W + 40)) + W + 40) % (W + 40) - 20, y = (((m.y - t * 0.006 * F * m.sp / (m.z / 8) + Math.sin(t * 0.3 + m.ph) * 3) % H) + H) % H, l = clamp(0.012 * F / (m.z / 6), 1, 2.6);
          if (y < sea.ys + 6) continue;
          parts.push({ pts: [[x, y], [x + l, y + l * 0.45]], a: 0.35 + 0.65 * Math.abs(Math.sin(t * m.sp * 0.7 + m.ph)) });
        }
        return { parts, x: 0, y: 0, k: 1, tone: 1 };
      },
    });
  }

  function standsOf(sea) {
    const W = sea.W;
    if (sea.portrait) return [
      { x: 0.0, z: 3.2, n: 2, canopy: true }, { x: 1.0, z: 3.4, n: 2, canopy: true }, { x: 0.15, z: 5.6, n: 2, canopy: true }, { x: 0.9, z: 4.8, n: 1, canopy: true, lift: 0.5 },
      { x: 0.42, z: 14, n: 2, len: [3, 5] }, { x: 0.66, z: 21, n: 2, len: [2.5, 4] },
    ].map(q => ({ ...q, x: q.x * W }));
    return [
      { x: -0.005, z: 3.6, n: 3, canopy: true }, { x: 0.075, z: 5.2, n: 2, canopy: true }, { x: 0.2, z: 9, n: 2, len: [5, 8] }, { x: 0.34, z: 15, n: 2, len: [3.5, 5.5] }, { x: 0.12, z: 26, n: 2, len: [2.5, 4] },
      { x: 0.5, z: 34, n: 2, len: [2, 3.2] }, { x: 0.58, z: 42, n: 2, len: [1.6, 2.6] }, { x: 0.66, z: 12, n: 2, len: [4, 6.5] }, { x: 0.7, z: 4.0, n: 2, canopy: true },
      { x: 0.86, z: 4.15, n: 2, canopy: true, lift: 0.9 }, { x: 0.97, z: 4.2, n: 3, canopy: true, lift: 1.9 }, { x: 0.9, z: 20, n: 2, len: [3, 5] },
    ].map(q => ({ ...q, x: q.x * W }));
  }

  function placeAnchors(s, c) {
    const { sea } = c;
    surfaceEl(s, c);
    lightEl(s, c);
    sandEl(s, c);
    const reef = reefEls(s, c);
    s.kelp.reef = reef;
    const mid = sea.W / 2;
    standsOf(sea).forEach((q, i) => {
      const base = { ...q, seed: 400 + i * 13, at: 7 + 16 * clamp01(Math.abs(q.x - mid) / mid) };
      rockEl(s, c, { x: q.x, z: q.z - 0.05, w: rr(mulberry(i + 3), 1.0, 1.7), h: rr(mulberry(i + 9), 0.35, 0.6), lift: q.lift ?? 0, seed: 600 + i, at: base.at - 1 });
      kelpEl(s, c, base);
    });
    moteEl(s, c);
  }


  function band(s, lo, hi) {
    const { tide, sea } = s.kelp;
    let a = lo;
    if (tide.rises && s.t < tide.tEnd + 2) a = Math.max(a, tide.base(s.t) + 0.12 * sea.F);
    return a < hi ? [a, hi] : null;
  }
  function fin(s, el) {
    const K = s.kelp;
    if (el && K.tide.rises && s.t < K.tide.tEnd + 1) el.clipPath = K.clip;
    return el;
  }
  function crossing(s, r, kappa, halfPx, v) {
    const dir = r() < 0.5 ? 1 : -1, span = s.kelp.sea.W + 2 * halfPx, startIn = s.t < 4 ? span * rr(r, 0.2, 0.5) : 0;
    return { dir, startIn, life: (span - startIn) / v, x: age => (dir > 0 ? -halfPx + startIn + v * age : s.kelp.sea.W + halfPx - startIn - v * age) };
  }

  const FISH = (() => {
    const mk = (pts, a) => ({ pts: catmull(pts), a });
    return {
      body: [
        mk([[0.5, 0.01], [0.4, -0.075], [0.2, -0.145], [0, -0.155], [-0.2, -0.11], [-0.36, -0.045]]),
        mk([[0.5, 0.01], [0.38, 0.07], [0.18, 0.13], [-0.02, 0.135], [-0.2, 0.09], [-0.36, 0.04]]),
        { pts: [[-0.36, -0.045], [-0.56, -0.17], [-0.49, 0], [-0.56, 0.17], [-0.36, 0.045]] },
        mk([[0.12, -0.152], [0.03, -0.235], [-0.12, -0.15]]),
      ],
      fine: [mk([[0.27, -0.09], [0.23, 0], [0.27, 0.08]], 0.7), { pts: ell(0.38, -0.03, 0.017, 0.017, 8).pts }, mk([[0.2, -0.01], [0, 0], [-0.25, 0]], 0.45), mk([[0.2, 0.03], [0.1, 0.1], [0.05, 0.07]], 0.7)],
    };
  })();
  function fishInto(out, cx, cy, psi, size, t, ph, fine) {
    const flip = Math.cos(psi) < 0, ang = flip ? psi - Math.PI : psi, co = Math.cos(ang), si = Math.sin(ang), mx = flip ? -1 : 1;
    const draw = part => {
      const pts = part.pts.map(([x, y]) => { const w = clamp01((0.2 - x) / 0.75), yb = y + 0.07 * w * w * Math.sin(9 * x - 11 * t - ph), lx = x * mx * size, ly = yb * size; return [cx + lx * co - ly * si, cy + lx * si + ly * co]; });
      out.push({ pts, a: part.a });
    };
    FISH.body.forEach(draw);
    if (fine) FISH.fine.forEach(draw);
  }

  function spawnSchool(s, big) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = big ? rr(r, 5.5, 8.5) : rr(r, 8, 17);
    const len = big ? rr(r, 0.26, 0.34) : rr(r, 0.11, 0.16), n = big ? 6 + Math.floor(r() * 4) : 11 + Math.floor(r() * 8);
    const kappa = s.fit(sea.ppm(z), len, big ? 26 : 13), px = len * kappa;
    const bandY = band(s, sea.ys + 0.14 * sea.H, Math.min(sea.floorY(z) - 1.2 * sea.ppm(z), sea.H * 0.88));
    if (!bandY) return null;
    const ymid = (bandY[0] + bandY[1]) / 2, half = (bandY[1] - bandY[0]) / 2 + 1, v = rr(r, 1.0, 1.5) * sea.ppm(z), edge = (big ? 3 : 5) * px + 40;
    const cr = crossing(s, r, kappa, edge, 0.86 * v), spread = big ? 3.2 : 5, y0 = lerp(bandY[0], bandY[1], r()), ph0 = r() * TAU;
    const fish = Array.from({ length: n }, () => ({ u: gauss(r) * spread * 0.55 * px, v: gauss(r) * spread * 0.26 * px, ph: r() * TAU, sc: rr(r, 0.88, 1.12) }));
    const bursts = Array.from({ length: 2 + Math.floor(r() * 2) }, () => ({ at: rr(r, 3, cr.life - 7), dur: rr(r, 2.5, 4), amp: (r() < 0.5 ? -1 : 1) * rr(r, 0.7, 1.1) }));
    let st = null;
    const reset = () => { st = { a: 0, x: cr.x(0), y: y0, psi: cr.dir > 0 ? 0 : Math.PI }; };
    const advance = () => {
      const a = st.a, dev = clamp(0.26 * Math.sin(a * 0.4 + ph0) + bursts.reduce((q, b) => q + b.amp * Math.pow(Math.sin(Math.PI * clamp01((a - b.at) / b.dur)), 1.2), 0) + 0.9 * clamp((st.y - ymid) / half, -1, 1), -1.15, 1.15);
      const vx = cr.dir * v * Math.cos(dev), vy = -v * Math.sin(dev);
      st.psi = Math.atan2(vy, vx); st.x += vx * 0.1; st.y += vy * 0.1; st.a += 0.1;
    };
    return fin(s, {
      type: big ? "shoal" : "school", z, life: cr.life * 1.1, endDur: 3, fadeIn: 2.5,
      frame(age) {
        if (!st || age < st.a - 0.3) reset();
        while (st.a < age) advance();
        const parts = [], fine = px >= 22;
        for (const f of fish) {
          const bob = Math.sin(age * 0.8 + f.ph), p = rot2([f.u * (1 + 0.1 * bob), f.v + 0.12 * px * Math.sin(age * 0.9 + f.ph * 2)], st.psi);
          fishInto(parts, st.x + p[0], st.y + p[1], st.psi + 0.14 * Math.sin(age * 1.3 + f.ph), px * f.sc, age * (big ? 0.9 : 1.2), f.ph, fine);
        }
        return { parts, x: 0, y: 0, k: 1, tone: toneSea(z), alpha: 1 };
      },
    });
  }

  const TURTLE = (() => {
    const shell = catmull([[-50, 6], [-47, -8], [-34, -22], [-10, -30], [14, -27], [30, -14], [36, 0]]), under = catmull([[-50, 6], [-40, 13], [-15, 17], [12, 15], [30, 9], [36, 0]]);
    const head = [[30, -12], [42, -15], [54, -13], [63, -7], [62, -1], [53, 3], [42, 6], [32, 7]];
    const ticks = Array.from({ length: 8 }, (_, i) => { const x = -44 + i * 10, y = yOn(under, x); return fade(L([x, y - 0.5], [x + 1.6, y - 5.5]), 0.6); });
    const still = [
      { pts: shell }, { pts: under },
      fade(S([-30, -18], [-26, -6], [-27, 7]), 0.7), fade(S([-12, -28], [-8, -14], [-9, 13]), 0.7), fade(S([10, -25], [12, -12], [10, 11]), 0.7), fade(S([-38, -6], [-10, -12], [26, -8]), 0.5),
      S(...head.slice(0, 4)), S(...head.slice(3)), ell(55, -8, 1.7, 1.7, 8), fade(S([63, -5], [57, -3], [51, -2]), 0.7), fade(S([32, -6], [34, -2], [33, 5]), 0.6), S([-50, 5], [-57, 8], [-62, 14]), ...ticks,
    ];
    const hull = [[...shell, ...under.slice().reverse()], head];
    function flipper(root, ang, len, wid, bend, a) {
      const lead = [[0, -0.3], [0.26, -0.55], [0.6, -0.5], [0.87, -0.28], [1, 0]], trail = [[0, 0.4], [0.22, 0.6], [0.52, 0.5], [0.8, 0.25], [1, 0]];
      const place = ([u, v]) => { const p = rot2([u * len, v * wid + bend * u * u * len * 0.22], ang); return [root[0] + p[0], root[1] + p[1]]; };
      const pts = [...catmull(lead).map(place), ...catmull(trail).reverse().map(place)];
      return { pts: [...pts, pts[0]], a };
    }
    return {
      hull,
      parts(t) {
        const ph = (t * TAU) / 4.6, st = Math.sin(ph);
        return [flipper([14, 8], 1.95 + 0.62 * Math.sin(ph - 0.6), 44, 8, 0.5 * Math.cos(ph - 0.6), 0.55), ...still, flipper([-40, 8], 1.7 + 0.25 * Math.sin(ph - 1), 22, 6, 0.3 * Math.cos(ph - 1)), flipper([20, 9], 1.95 + 0.62 * st, 48, 9, 0.5 * Math.cos(ph))];
      },
    };
  })();

  function spawnTurtle(s) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = rr(r, 4.6, 7), kappa = s.fit(sea.ppm(z), 1.1, 130), k = kappa * 0.0095;
    const bandY = band(s, sea.ys + 0.2 * sea.H, Math.min(sea.floorY(z) - 1.1 * sea.ppm(z), sea.H * 0.78));
    if (!bandY) return null;
    const y0 = lerp(bandY[0], bandY[1], r()), amp = 0.045 * sea.H, cr = crossing(s, r, kappa, 70 * k * 1.3, rr(r, 0.45, 0.65) * sea.ppm(z)), ph = r() * TAU;
    return fin(s, {
      type: "turtle", z, life: cr.life, endDur: 0,
      frame(age) {
        const y = clamp(y0 + amp * Math.sin(age * 0.13 + ph), bandY[0], bandY[1]);
        return { parts: TURTLE.parts(age + ph), x: cr.x(age), y, k, dir: cr.dir, rot: 0.06 * Math.cos(age * 0.13 + ph) * 3, hull: TURTLE.hull, tone: toneSea(z) };
      },
    });
  }

  function jellyParts(t, ph) {
    const p = Math.sin((t * TAU) / 1.9 + ph), bw = 1 + 0.1 * p, hb = 0.64 * (1 - 0.2 * p), out = [];
    out.push(S([-bw, 0], [-bw * 0.92, -hb * 0.62], [-bw * 0.55, -hb * 0.94], [0, -hb], [bw * 0.55, -hb * 0.94], [bw * 0.92, -hb * 0.62], [bw, 0]));
    for (let i = 0; i < 8; i++) { const x0 = -bw + (2 * bw * i) / 8, x1 = -bw + (2 * bw * (i + 1)) / 8; out.push(S([x0, 0], [(x0 + x1) / 2, 0.075], [x1, 0])); }
    out.push(fade(S([-bw * 0.8, 0], [-bw * 0.3, -hb * 0.36], [bw * 0.3, -hb * 0.36], [bw * 0.8, 0]), 0.45));
    out.push(fade(ell(-0.2, -hb * 0.42, 0.2, 0.13, 14), 0.7), fade(ell(0.2, -hb * 0.42, 0.2, 0.13, 14), 0.7), fade(ell(0, -hb * 0.62, 0.17, 0.1, 12), 0.7), fade(ell(0, -hb * 0.26, 0.17, 0.1, 12), 0.7));
    for (let j = 0; j < 4; j++) {
      const x0 = (j - 1.5) * 0.2, pts = Array.from({ length: 7 }, (_, i) => [x0 + 0.11 * Math.sin(t * 1.3 - i * 0.8 + j * 1.7 + ph) * (i / 6) * 1.3, 0.06 + i * 0.2 * (1 + 0.12 * p)]);
      out.push({ pts: catmull(pts), a: 0.85 }, { pts: catmull(pts.map(([x, y], i) => [x + 0.05 + 0.025 * Math.sin(i + j), y])), a: 0.4 });
    }
    for (let i = 0; i < 14; i++) { const x = -bw + (2 * bw * (i + 0.5)) / 14, sw = Math.sin(t * 1.6 + i * 1.1 + ph); out.push(fade(S([x, 0.06], [x + 0.02 * sw, 0.2], [x + 0.04 * sw, 0.3 + 0.08 * sw]), 0.35)); }
    return { parts: out, hull: [[[-bw, 0.05], [-bw * 0.92, -hb * 0.62], [-bw * 0.55, -hb * 0.94], [0, -hb], [bw * 0.55, -hb * 0.94], [bw * 0.92, -hb * 0.62], [bw, 0.05]]] };
  }

  function spawnJelly(s) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = rr(r, 5, 12), R = rr(r, 0.2, 0.32), kappa = s.fit(sea.ppm(z), 2 * R, 34), k = kappa * R, v = rr(r, 0.09, 0.15) * kappa, drift = 0.05 * kappa;
    const yEnd = sea.ys + 0.2 * sea.H, bandY = band(s, yEnd + 16 * v, Math.min(sea.floorY(z) - 0.8 * kappa, sea.H * 0.92));
    if (!bandY) return null;
    const y0 = lerp(bandY[0], bandY[1], r()), x0 = rr(r, 0.04, 0.96) * sea.W, ph = r() * TAU;
    return fin(s, {
      type: "jelly", z, life: (y0 - yEnd) / v, endDur: 4, fadeIn: 3,
      frame(age) {
        const jp = jellyParts(age, ph);
        return { parts: jp.parts, hull: jp.hull, x: x0 + drift * age + 0.12 * kappa * Math.sin(age * 0.35 + ph), y: y0 - v * age - 0.05 * kappa * Math.sin((age * TAU) / 1.9 + ph), k, rot: 0.08 * Math.sin(age * 0.4 + ph), tone: toneSea(z) };
      },
    });
  }

  function crabParts(lp, t) {
    const out = [{ pts: catmull([[-36, 0], [-33, -13], [-18, -21], [0, -23], [18, -21], [33, -13], [36, 0]]) }, { pts: catmull([[-36, 0], [-26, 9], [0, 13], [26, 9], [36, 0]]) }, fade(S([-20, -14], [0, -17], [20, -14]), 0.5)];
    for (const sg of [-1, 1]) {
      out.push(L([sg * 9, -21], [sg * 10, -29]), ell(sg * 10, -31, 2.3, 2.3, 8));
      for (let i = 0; i < 3; i++) {
        const ph = lp * TAU + i * 2.1 + (sg > 0 ? 0 : Math.PI), lift = Math.max(0, Math.sin(ph));
        out.push(S([sg * 33, 1 + 4 * i], [sg * (47 + 13 * i), -7 + 5 * i - 4 * lift], [sg * (58 + 16 * i + 3 * Math.cos(ph)), 21 - 6 * lift]));
      }
      const gap = 1.5 + 1.5 * Math.sin(t * 0.9 + sg);
      out.push(S([sg * 30, -8], [sg * 47, -17], [sg * 53, -30]), ell(sg * 54, -37, 6, 8, 14), S([sg * (51 - gap), -44], [sg * (50 - gap), -51], [sg * 53, -55]), S([sg * (58 + gap), -43], [sg * (60 + gap), -50], [sg * 56, -55]));
    }
    return out;
  }
  function spawnCrab(s) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = rr(r, 3.8, 7), U = 0.0024, kappa = s.fit(sea.ppm(z), 0.34, 52), k = kappa * U, yf = sea.floorY(z);
    if (K.tide.rises && yf < K.tide.base(s.t) + 0.2 * sea.F) return null;
    const dir = r() < 0.5 ? 1 : -1, x0 = rr(r, 0.1, 0.9) * sea.W, vmax = 0.2 * kappa, ph = r() * TAU, life = rr(r, 26, 42);
    return fin(s, {
      type: "crab", z, life, endDur: 4, fadeIn: 3,
      frame(age) {
        const dx = dir * vmax * (0.45 * age + 0.8 * Math.sin(age * 0.45 + ph));
        return { parts: crabParts(dx / (0.035 * kappa), age), x: x0 + dx, y: yf - 21 * k, k, tone: toneSea(z) };
      },
    });
  }

  function spawnBubbles(s) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = rr(r, 3.8, 9), x0 = rr(r, 0.06, 0.94) * sea.W, yf = sea.floorY(z), kappa = sea.ppm(z);
    if (K.tide.rises && yf < K.tide.base(s.t) + 0.25 * sea.F) return null;
    const rise = rr(r, 0.26, 0.34) * kappa, gap = rr(r, 0.7, 1.1), emit = 14, travel = (yf - sea.ys) / rise, count = Math.floor(emit / gap);
    const seeds = Array.from({ length: count }, (_, i) => ({ t0: i * gap + r() * 0.3, ph: r() * TAU, gr: rr(r, 0.8, 1.3) }));
    return fin(s, {
      type: "bubbles", z, life: emit + travel + 1, endDur: 0,
      frame(age) {
        const parts = [];
        for (const b of seeds) {
          const a = age - b.t0;
          if (a < 0) continue;
          const x = x0 + 0.012 * kappa * a + 0.035 * kappa * Math.sin(a * 2.6 + b.ph) * Math.min(1, a / 2), surf = K.tide.at(x, s.t), y = yf - rise * a * (1 + 0.04 * a), rad = Math.max(1.6, (0.012 + 0.014 * clamp01(a / travel) * b.gr) * kappa);
          if (y > surf + 2) parts.push(ell(x, y, rad, rad, 10), { pts: arc(x, y, rad * 0.62, rad * 0.62, 3.6, 4.6, 5).pts, a: 0.7 });
          else { const q = (surf + 2 - y) / (rise * 0.5); if (q < 1) parts.push({ pts: catmull([[x - rad * (1 + 3 * q), surf + 3], [x, surf - 2 * q], [x + rad * (1 + 3 * q), surf + 3]]), a: 1 - q }); }
        }
        return { parts, x: 0, y: 0, k: 1, tone: toneSea(z) };
      },
    });
  }

  const BOAT = (() => {
    const keel = S([-2.5, 0.03], [-2.35, 0.55], [-1.0, 0.92], [0.9, 0.9], [2.2, 0.52], [2.9, 0]);
    const parts = [
      keel, fade(S([-2.3, 0.08], [-2.0, 0.4], [-0.9, 0.64], [0.8, 0.63], [1.9, 0.37], [2.55, 0.06]), 0.6), fade(S([-1.7, 0.05], [-1.2, 0.2], [0.3, 0.32], [1.4, 0.19], [2.0, 0.04]), 0.5), L([-2.55, 0], [2.95, 0]), S([-2.5, 0.03], [-2.52, 0.0], [-2.55, -0.02]),
      L([-2.5, 0.2], [-2.66, 0.95]), L([-2.38, 0.2], [-2.52, 0.95]), L([-2.78, 0.62], [-2.3, 0.62]), L([-2.66, 0.95], [-2.52, 0.95]), ell(-2.59, 1.06, 0.04, 0.12, 8),
    ];
    return { parts, hull: [[...keel.pts, [2.9, -0.02], [-2.5, -0.02]]] };
  })();
  function spawnBoat(s) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = rr(r, 17, 28), len = rr(r, 4.2, 6), kappa = s.fit(sea.ppm(z), len, 70), k = (kappa * len) / 5.4;
    const cr = crossing(s, r, kappa, 3.4 * k, rr(r, 1.6, 2.6) * sea.ppm(z)), ph = r() * TAU;
    return fin(s, {
      type: "boat", z, life: cr.life, endDur: 0,
      frame(age) {
        const x = cr.x(age), parts = BOAT.parts.slice();
        for (let i = 0; i < 6; i++) { const q = (age * 0.8 + i * 0.5) % 3, rad = 0.03 + 0.012 * q; parts.push({ ...ell(-2.8 - q * 0.9, 1.05 - q * 0.3 + 0.05 * Math.sin(age * 3 + i), rad, rad, 8), a: 1 - q / 3 }); }
        return { parts, x, y: K.tide.at(x, s.t) + 0.002 * sea.F * Math.sin(age + ph), k, dir: cr.dir, rot: 0.03 * Math.sin(age * 0.9 + ph), hull: BOAT.hull, tone: toneSea(z) };
      },
    });
  }

  function rayParts(t) {
    const ph = t * 1.85, out = [];
    const side = sg => [[36, 0], [31, sg * 7], [19, sg * 19], [6, sg * 31], [-6, sg * 39], [-15, sg * 37], [-16, sg * 27], [-19, sg * 15], [-24, sg * 6]].map(([x, y], i) => {
      const tipness = Math.pow(clamp01((i - 1) / 5), 1.3);
      return [x, y * (1 - 0.14 * Math.sin(ph) * tipness) + sg * 7 * tipness * Math.sin(ph - i * 0.8)];
    });
    const up = side(-1), low = side(1);
    out.push({ pts: catmull([...up, [-28, 0], ...low.slice(1).reverse()], true) });
    out.push(S([36, 0], [41, -3], [44, -7]), S([36, 0], [41, 3], [44, 7]));
    out.push(fade(S([24, 0], [4, -12 * (1 - 0.1 * Math.sin(ph))], [-10, -24 + 4 * Math.sin(ph - 1.6)]), 0.45), fade(S([24, 0], [4, 12 * (1 - 0.1 * Math.sin(ph))], [-10, 24 - 4 * Math.sin(ph - 1.6)]), 0.45), fade(L([30, 0], [-24, 0]), 0.35));
    out.push(S([-27, 0], [-52, 2 + 4 * Math.sin(t * 1.4)], [-80, -1 + 8 * Math.sin(t * 1.4 - 1)], [-112, 3 + 11 * Math.sin(t * 1.4 - 2)]));
    return out;
  }
  const RAY_HULL = [[[36, 1], [22, 12], [4, 28], [-8, 38], [-15, 33], [-19, 15], [-28, 0], [-19, -15], [-15, -33], [-8, -38], [4, -28], [22, -12], [36, -1]]];
  function spawnRay(s) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = rr(r, 7, 11), kappa = s.fit(sea.ppm(z), 2, 150), k = kappa * 0.0125;
    const bandY = band(s, sea.ys + 0.26 * sea.H, Math.min(sea.floorY(z) - 1.6 * sea.ppm(z), sea.H * 0.72));
    if (!bandY) return null;
    const y0 = lerp(bandY[0], bandY[1], r()), cr = crossing(s, r, kappa, 130 * k, rr(r, 0.7, 1.0) * sea.ppm(z)), ph = r() * TAU;
    return fin(s, {
      type: "ray", z, life: cr.life, endDur: 0,
      frame(age) {
        return { parts: rayParts(age + ph), x: cr.x(age), y: clamp(y0 + 0.04 * sea.H * Math.sin(age * 0.12 + ph), bandY[0], bandY[1]), k, dir: cr.dir, rot: 0.1 * Math.sin(age * 0.12 + ph + 1.2), hull: RAY_HULL, tone: toneSea(z) };
      },
    });
  }

  function staghorn(r, h) {
    const out = [];
    (function grow(x, y, ang, len, d) {
      const x2 = x + Math.sin(ang) * len, y2 = y - Math.cos(ang) * len, bend = (r() - 0.5) * 0.25 * len;
      out.push(S([x, y], [(x + x2) / 2 + bend, (y + y2) / 2], [x2, y2]));
      if (d <= 0) return;
      const n = d > 1 ? 2 : 2 + Math.floor(r() * 2);
      for (let i = 0; i < n; i++) grow(x2, y2, ang + (i - (n - 1) / 2) * rr(r, 0.42, 0.6) + (r() - 0.5) * 0.2 + 0.05, len * rr(r, 0.62, 0.78), d - 1);
    })(0, 0, (r() - 0.5) * 0.2, h * 0.42, 3);
    out.push(S([-0.05 * h, 0], [0, -0.05 * h], [0.05 * h, 0]));
    return out;
  }
  function seaFan(r, h) {
    const out = [], n = 9, spread = 1.5, base = [0, -0.14 * h], rays = [];
    for (let i = 0; i < n; i++) {
      const f = i / (n - 1) - 0.5, ang = f * spread, len = h * (0.86 + 0.14 * r()) * (1 - 0.3 * Math.abs(f) * 2), wob = (r() - 0.5) * 0.1 * len;
      const at = t => [base[0] + Math.sin(ang) * len * t + wob * Math.sin(t * 3), base[1] - Math.cos(ang) * len * t];
      rays.push(at);
      out.push(S(at(0), at(0.5), at(1)));
      for (const t of [0.45, 0.7]) { const [x, y] = at(t), d = f < 0 ? -1 : 1; out.push(S([x, y], [x + d * 0.04 * h, y - 0.08 * h], [x + d * 0.08 * h, y - 0.12 * h])); }
    }
    for (const t of [0.5, 0.8]) out.push(fade(S(...rays.map(f => f(t))), 0.5));
    out.push(S([0, 0], [0.012 * h, -0.07 * h], base), S([-0.07 * h, 0], [0, -0.04 * h], [0.07 * h, 0]));
    return out;
  }
  function tubes(r, h) {
    const out = [], n = 3 + Math.floor(r() * 3);
    for (let i = 0; i < n; i++) {
      const cx = (i - (n - 1) / 2) * h * 0.3 + (r() - 0.5) * h * 0.08, th = h * (0.55 + 0.45 * r()), tw = h * 0.12 * (0.8 + 0.4 * r());
      out.push(S([cx - tw, 0], [cx - tw * 1.1, -th * 0.5], [cx - tw * 0.9, -th]), S([cx + tw, 0], [cx + tw * 1.1, -th * 0.5], [cx + tw * 0.9, -th]), ell(cx, -th, tw * 0.9, tw * 0.28, 16), fade(arc(cx, -th + tw * 0.1, tw * 0.7, tw * 0.2, 0, Math.PI, 10), 0.6), arc(cx, 0, tw, tw * 0.25, 0, Math.PI, 10));
      out.push(fade(S([cx - tw * 0.4, -th * 0.08], [cx - tw * 0.45, -th * 0.5], [cx - tw * 0.4, -th * 0.9]), 0.4), fade(S([cx + tw * 0.35, -th * 0.08], [cx + tw * 0.4, -th * 0.5], [cx + tw * 0.35, -th * 0.9]), 0.4));
    }
    return out;
  }
  function grassOf(r, h) {
    const blades = Array.from({ length: 7 + Math.floor(r() * 3) }, () => ({ x: (r() - 0.5) * h * 0.5, len: h * rr(r, 0.55, 1), lean: rr(r, 0.04, 0.2), ph: r() * TAU }));
    return (t, w) => blades.map(b => { const sw = w * 0.06 * b.len * Math.sin(t * 0.8 + b.ph); return S([b.x, 0], [b.x + (b.lean * 0.4 * b.len) + sw * 0.4, -b.len * 0.55], [b.x + b.lean * b.len + sw, -b.len]); });
  }

  function spawnCoral(s) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = Math.exp(rr(r, Math.log(3.8), Math.log(15))), kind = pick(r, ["stag", "stag", "fan", "tubes", "tubes", "grass", "grass"]);
    const hM = kind === "grass" ? rr(r, 0.45, 0.9) : kind === "tubes" ? rr(r, 0.3, 0.55) : rr(r, 0.4, 0.85), kappa = s.fit(sea.ppm(z), hM, 32), yf = sea.floorY(z);
    if (K.tide.rises && yf < K.tide.base(s.t) + 0.2 * sea.F) return null;
    K.used = K.used.filter(u => s.t < u.until);
    let x = 0, ok = false;
    for (let i = 0; i < 8 && !ok; i++) { x = rr(r, 0.03, 0.97) * sea.W; ok = K.used.every(u => Math.abs(u.x - x) > 0.07 * sea.F || Math.abs(u.z - z) > 3); }
    if (!ok) return null;
    const life = rr(r, 90, 150), seed = Math.floor(r() * 1e6), mr = mulberry(seed), ph = r() * TAU;
    K.used.push({ x, z, until: s.t + life + 10 });
    const live = kind === "grass" ? grassOf(mr, 1) : null, still = kind === "stag" ? staghorn(mr, 1) : kind === "fan" ? seaFan(mr, 1) : kind === "tubes" ? tubes(mr, 1) : live(0, 0);
    const parts0 = slips(still, seed, 0.012), trace = rr(r, 6, 10);
    return fin(s, {
      type: "coral", z, life, trace, pens: 1, endDur: 6,
      frame(age, tracing) {
        const w = tracing ? 0 : ease(clamp01((age - trace) / 8));
        const parts = live && !tracing ? live(age, w) : parts0;
        return { parts, x, y: yf, k: kappa * hM, rot: kind === "grass" ? 0 : w * 0.03 * Math.sin(age * 0.7 + ph), tone: toneSea(z) };
      },
    });
  }

  function theme(first) {
    const wrap = f => s => fin(s, f(s));
    return {
      id: "h", name: "Kelp forest",
      events: {
        school: { first: first.school, every: [3, 7], max: g => (g.portrait ? 3 : 5), spawn: s => spawnSchool(s, false) },
        shoal: { first: first.shoal, every: [14, 26], max: () => 1, spawn: s => spawnSchool(s, true) },
        turtle: { first: first.turtle, every: [50, 90], max: () => 1, spawn: spawnTurtle },
        jelly: { first: first.jelly, every: [14, 28], max: g => (g.portrait ? 2 : 3), spawn: spawnJelly },
        crab: { first: first.crab, every: [30, 55], max: () => 1, spawn: spawnCrab },
        bubbles: { first: first.bubbles, every: [14, 26], max: g => (g.portrait ? 1 : 2), spawn: spawnBubbles },
        boat: { first: first.boat, every: [55, 100], max: () => 1, spawn: spawnBoat },
        ray: { first: first.ray, every: [110, 180], max: () => 1, spawn: spawnRay },
        coral: { first: first.coral, every: [7, 14], max: g => (g.portrait ? 5 : 9), spawn: spawnCoral },
      },
    };
  }
  const FIRST = { school: 2, shoal: 12, turtle: 26, jelly: 14, crab: 22, bubbles: 10, boat: 12, ray: 80, coral: 16 };
  const DURING = { school: 30, shoal: 48, turtle: 66, jelly: 30, crab: 20, bubbles: 24, boat: 64, ray: 1e9, coral: 14 };
  const AFTER = { school: 2, shoal: 14, turtle: 30, jelly: 8, crab: 14, bubbles: 10, boat: 16, ray: 100, coral: 6 };

  function open(s) {
    const sea = seaGeo(s.g), tide = makeTide(sea, 0, false);
    s.kelp = { sea, tide, clip: null, used: [] };
    placeAnchors(s, { sea, tide, T0: 0, clip: null });
    return theme(FIRST);
  }

  function transition(s, T0) {
    const sea = seaGeo(s.g), tide = makeTide(sea, T0, true), clip = belowTide(tide, sea), c = { sea, tide, T0, clip };
    s.kelp = { sea, tide, clip, used: [] };
    sink(s, c);
    placeAnchors(s, c);
    return { at: tide.tEnd + 1, during: theme(DURING), after: theme(AFTER) };
  }

  OPTIONS.push({
    id: "h", letter: "H", scene: "Kelp forest", mechanism: "The tide comes in",
    summary: "A waterline enters at the bottom of the screen and rises steadily to the top over about 80 seconds. It is drawn: a moving surface line with ripples and a few bubbles breaking from below. Under it the library's lines waver, lift, loosen and thin out; the sand, the reef and the kelp draw themselves in with pens just under the line. When it reaches the top it is the sea surface seen from below, and light shafts come down.",
    watch: [
      "6 to 30 s: the line rises through the floor and the table; the lower lines waver and drift up as they thin out; sand ripples and kelp holdfasts are drawn under the line.",
      "30 to 80 s: it passes the window and the bookcase; the kelp stalks climb with the line and the fish begin to swim in the flooded part.",
      "About 70 to 85 s: the last lines at the top fade, the line settles as the surface and the light shafts come down with caustics on the sand.",
      "After: a school turns together, a turtle glides through, jellyfish rise, a crab walks the sand, bubbles climb from a vent, a boat's hull passes under the surface, and now and then a ray glides through. Corals and eelgrass are drawn and fade; kelp blades grow and shrink.",
    ],
    open,
    transition,
  });
})();
