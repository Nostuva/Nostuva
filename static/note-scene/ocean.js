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
    const hs = g.H * (g.portrait ? 0.44 : 0.48), camH = 1.7, F = g.F, zOfY = y => (camH * F) / Math.max(y - hs, 1);
    return { W: g.W, H: g.H, F, hs, camH, portrait: g.portrait, roomy: g.portrait && g.W > 0.62 * g.H, ys: g.H * (g.portrait ? 0.085 : 0.078), ppm: z => F / z, floorY: z => hs + (camH * F) / z, zOfY, zAt: f => zOfY(f * g.H) };
  }

  function makeTide(sea) {
    const y1 = sea.ys, amp = 0.0042 * sea.F, tide = { rises: false, level: null, phase: 0, amp, endAt: -1e9 };
    tide.base = () => (tide.rises ? tide.level() : y1);
    tide.at = (x, t, tw = t) => {
      const q = tide.rises ? tide.phase + tw - t : tw;
      return tide.base() + amp * (Math.sin(x / (0.11 * sea.F) - q * 0.9) + 0.55 * Math.sin(x / (0.043 * sea.F) + q * 1.3 + 1.7));
    };
    return tide;
  }

  function clipAbove(poly, yMax) {
    const out = [];
    for (let i = 0; i < poly.length; i++) {
      const a = poly[i], b = poly[(i + 1) % poly.length], ina = a[1] <= yMax, inb = b[1] <= yMax;
      if (ina) out.push(a);
      if (ina !== inb) { const t = (yMax - a[1]) / (b[1] - a[1]); out.push([a[0] + (b[0] - a[0]) * t, yMax]); }
    }
    return out;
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
      const above = polys => polys?.map(poly => clipAbove(poly.map(([x, y]) => map(x, y)), top - 4)).filter(poly => poly.length > 2);
      return { ...f, parts, x: 0, y: 0, k: 1, dir: 1, rot: 0, lanes: undefined, hull: above(f.hull), holes: above(f.holes) };
    }
    s.els.slice().forEach((e, idx) => {
      const f0 = e.frame;
      e.frame = (age, tr) => { const f = f0(age, tr); return f && tide.base() - pad <= s.g.H + 4 ? submerge(f, s.t, idx) : f; };
      s.retire(e, c.retireAt, 10);
    });
  }

  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  function when(c, yb, yt, born, trace) {
    return { born: c.T0 + born, trace, flood: { yb, yt, trace } };
  }
  function put(s, c, el) { return s.add(el); }

  function surfaceEl(s, c) {
    const { sea, tide } = c, F = sea.F, W = sea.W, r = mulberry(91);
    const cuts = (seed, a, b) => { const q = mulberry(seed), out = []; let x = -0.02 * W; while (x < W * 1.02) { const len = rr(q, a, b) * F, gap = rr(q, 0.003, 0.011) * F; out.push([x, x + len]); x += len + gap; } return out; };
    const main = cuts(11, 0.07, 0.26), under = sea.portrait ? [] : cuts(23, 0.05, 0.18).filter((_, i) => i % 3 === 0), mirror = [cuts(31, 0.1, 0.3), cuts(37, 0.08, 0.22)];
    const ticks = Array.from({ length: Math.round(W / ((sea.portrait ? 0.3 : 0.14) * F)) }, () => ({ x: r() * (W + 80), len: rr(r, 0.018, 0.05) * F, sp: rr(r, 0.006, 0.016) * F, ph: r() * TAU, w: rr(r, 0.25, 0.5) }));
    const bubbles = Array.from({ length: sea.portrait ? 4 : 13 }, () => ({ x: r() * W, P: rr(r, 6, 12), ph: r(), r0: rr(r, 0.0035, 0.0075) * F }));
    const line = (a, b, f) => { const n = Math.max(2, Math.ceil((b - a) / (0.012 * F))); return { pts: Array.from({ length: n + 1 }, (_, i) => { const x = a + ((b - a) * i) / n; return [x, f(x)]; }) }; };
    const born = c.T0 + 0.5;
    return s.add({
      type: "surface", z: 0.4, born, fadeIn: 7,
      frame() {
        const t = s.t, parts = [];
        for (const [a, b] of main) parts.push(line(a, b, x => tide.at(x, t)));
        for (const [a, b] of under) parts.push({ ...line(a, b, x => tide.at(x - 0.035 * F, t, t * 0.85 + 2) + 0.012 * F), a: 0.5 });
        for (const k of ticks) {
          const x = ((k.x + k.sp * t) % (W + 80)) - 40, y = tide.at(x, t), b = 0.5 + 0.5 * Math.sin(t * k.w + k.ph);
          if (b > 0.1) parts.push({ pts: catmull([[x - k.len / 2, y + 0.004 * F], [x, y + 0.012 * F], [x + k.len / 2, y + 0.004 * F]]), a: b * 0.7 });
        }
        const wm = sea.portrait ? 0 : clamp01((0.28 * sea.H - tide.base(t)) / (0.2 * sea.H));
        if (wm > 0) [[0.016, 0.5, 0]].forEach(([off, al, i]) => { for (const [a, b] of mirror[i]) parts.push({ ...line(a, b, x => tide.at(x * 0.6 + 90 * i, t, t * 0.7 + 3 * i) - off * F), a: al * wm }); });
        if (tide.rises || t < tide.endAt + 6) {
          const fade = tide.rises ? 1 : clamp01((tide.endAt + 6 - t) / 6);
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
    const { sea, tide } = c, F = sea.F, W = sea.W, r = mulberry(53), n = sea.portrait ? (sea.roomy ? 2 : 1) : 4, slant = sea.portrait ? 0.16 : 0.34;
    const shafts = Array.from({ length: n }, (_, i) => ({
      x: sea.portrait ? W * (0.3 + 0.36 * i + rr(r, -0.04, 0.04)) : -0.12 * W + ((i + rr(r, 0.2, 0.8)) / n) * W * 1.1, w0: rr(r, 0.03, 0.07) * F, grow: rr(r, 1.3, 1.9), len: sea.portrait ? rr(r, 0.5, 0.62) : rr(r, 0.7, 0.92), ph: r() * TAU, om: rr(r, 0.05, 0.11), zc: rr(r, 6, 18),
    }));
    const dim = sea.portrait ? 0.45 : 1, presence = (k, t) => dim * (0.18 + 0.82 * sm(-0.25, 0.55, Math.sin(t * k.om + k.ph)));
    const born = c.T0 + 3;
    return put(s, c, {
      type: "light", z: 80, born, fadeIn: 12, role: "light",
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
    const { sea } = c, F = sea.F, W = sea.W, r = mulberry(29), area = W * (sea.H - sea.floorY(70)), n = Math.round(area / (F * F * (sea.portrait ? 0.034 : 0.012)));
    const marks = [];
    for (let i = 0; i < n; i++) {
      const z = Math.exp(lerp(Math.log(3), Math.log(55), Math.pow(r(), 0.72))), y = sea.floorY(z), x = r() * W, len = clamp(0.9 * sea.ppm(z) * rr(r, 0.6, 1.5), 8, (sea.portrait ? 0.1 : 0.22) * F), amp = len * rr(r, 0.04, 0.09);
      const a = Math.pow(clamp01((Math.log(60) - Math.log(z)) / (Math.log(60) - Math.log(3))), 1.3) * 0.9 + 0.08;
      marks.push({ y, a: a * rr(r, 0.6, 1), pts: bez([x - len / 2, y], [x, y - amp * 2], [x + len / 2, y - amp * 0.2], len > 60 ? 6 : 3) });
    }
    marks.sort((a, b) => b.y - a.y);
    const parts = marks.map(m => ({ pts: m.pts, a: m.a }));
    const top = sea.floorY(70), w = when(c, sea.H, top, 5, 30);
    return put(s, c, { type: "sand", z: 60, born: w.born, trace: w.trace, flood: w.flood, pens: 5, frame: () => ({ parts, x: 0, y: 0, k: 1, tone: 0.8 }) });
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
    return put(s, c, { type: "rock", z: o.z, born: w.born, trace: w.trace, flood: w.flood, pens: 2, frame: () => ({ parts: shape.parts, x: o.x, y: yb, k, hull: shape.hull, tone: toneSea(o.z) }) });
  }

  function phoneRock(s, c) {
    const { sea } = c;
    rockEl(s, c, { x: 0.34 * sea.W, z: sea.zAt(0.88), w: 0.95, h: 0.48, lift: 0, seed: 205, at: 8 });
    return null;
  }
  function reefEls(s, c) {
    if (c.sea.portrait) return phoneRock(s, c);
    const { sea } = c, r = mulberry(77), z0 = 4.1, k = sea.ppm(z0), x0 = sea.W * (sea.portrait ? 0.56 : 0.745), wM = (sea.W - x0) / k + 0.5, hM = (sea.H * (sea.portrait ? 0.2 : 0.37)) / k;
    const cap = x => hM * (0.2 + 0.8 * Math.pow(clamp01(x / wM), 1.4)), rocks = [];
    for (let row = 0; row < (sea.portrait ? 1 : 2); row++) {
      for (let x = -0.1 + row * 0.4; x < wM; ) {
        const w = rr(r, 0.9, 1.7), cx = x + w / 2, cp = cap(cx);
        rocks.push({ x: x0 + cx * k, w, h: clamp(cp * 0.42 * rr(r, 0.9, 1.15), 0.3, 1.2), lift: row * 0.32 * cp, z: z0 + 0.05 * row + rocks.length * 0.002, seed: 200 + rocks.length });
        x += w * rr(r, 0.95, 1.25);
      }
    }
    rocks.sort((a, b) => Math.abs(a.x - sea.W / 2) - Math.abs(b.x - sea.W / 2));
    rocks.forEach((q, i) => rockEl(s, c, { ...q, at: 8 + i * 0.7 }));
    return { x0, k, wM, hM };
  }

  function kelpEl(s, c, o) {
    const { sea } = c, F = sea.F, k = sea.ppm(o.z), r = mulberry(o.seed), bx = o.x, by = sea.floorY(o.z) - (o.lift ?? 0) * k;
    const bl = o.blade ?? 1, hSurf = (by - (sea.ys + 0.026 * F)) / k, R = o.bend ?? 0.7, arc = (Math.PI / 2) * R, standPh = r() * TAU, detail = k > 110, bn = k > 150 ? 12 : 7;
    const stalks = Array.from({ length: o.n }, (_, i) => {
      const hb = o.canopy ? hSurf - R : Math.min(rr(r, o.len[0], o.len[1]), hSurf - 0.5), len = o.canopy ? hb + arc + rr(r, ...(o.float ?? [1.0, 2.2])) : hb, nodes = [];
      for (let h = rr(r, 0.5, 0.8) * bl; h < len; h += rr(r, 0.95, 1.5) * (o.gap ?? (sea.portrait && !o.blade ? 1.5 : 1)) * bl) nodes.push({ h, side: nodes.length % 2 ? 1 : -1, L: rr(r, 0.6, 1.0) * bl, W: rr(r, 0.02, 0.032) * (o.blade ? 1.5 * bl : 1), ph: r() * TAU, om: rr(r, 0.012, 0.04), ang: rr(r, 0.45, 0.8) });
      return { dx: (i - (o.n - 1) / 2) * rr(r, 0.22, 0.34), hb, len, lean: rr(r, ...(o.lean ?? [0.08, 0.2])), amp: rr(r, 0.06, 0.1), curve: rr(r, ...(o.curve ?? [0.05, 0.09])), ph: rr(r, 0, TAU), sp: standPh + rr(r, -0.25, 0.25), nodes };
    });
    const stipe = (st, h, t, w) => {
      const u = Math.min(h, st.hb) / st.hb, span = st.hb;
      const x0 = st.dx + st.lean * u * u * span + st.curve * span * Math.pow(u, 0.7) * Math.sin(u * 4.2 + st.ph) + w * st.amp * span * Math.pow(u, 1.5) * (Math.sin(t * 0.42 - u * 2.2 + st.sp) + 0.3 * Math.sin(t * 0.9 - u * 3.5 + st.sp * 2));
      if (h <= st.hb) return [x0 * k, -h * k];
      const e = h - st.hb;
      if (e <= arc) { const a = e / R; return [(x0 + R * Math.sin(a)) * k, -(st.hb + R * (1 - Math.cos(a))) * k]; }
      return [(x0 + R + e - arc) * k, -(st.hb + R) * k];
    };
    function build(t, w, lanes, hull) {
      const parts = [];
      stalks.forEach(st => {
        const lane = [], push = p => { lane.push(parts.length); parts.push(p); };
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
            const blade = ribbon(cl, u => wd * Math.sin(Math.PI * Math.pow(u, 0.5)) * (1 - 0.35 * u));
            push({ pts: blade });
            hull.push(blade);
            if (detail) { const fl = ell(p2[0], p2[1] - 0.03 * k, Math.max(0.022 * k, 1.4), Math.max(0.032 * k, 1.8), 10); push(fl); hull.push(fl.pts); }
          }
        }
        if (o.blade && prev < st.len) push({ pts: Array.from({ length: 5 }, (_, i) => stipe(st, prev + ((st.len - prev) * i) / 4, t, w)) });
        lanes.push(lane);
      });
      return parts;
    }
    let cache = null;
    const top = Math.max(by - Math.max(...stalks.map(q => q.hb)) * k, sea.ys), w = when(c, by, top, o.at ?? 8, 30);
    const el = {
      type: "kelp", z: o.z, born: w.born, trace: w.trace, flood: w.flood, pens: o.n,
      frame(age, tracing) {
        const tone = toneSea(o.z);
        if (tracing) {
          if (!cache) { const lanes = [], hull = []; cache = { parts: build(0, 0, lanes, hull), lanes, hull }; }
          return { parts: cache.parts, lanes: cache.lanes, hull: cache.hull, x: bx, y: by, k: 1, tone };
        }
        const hull = [];
        return { parts: build(age, ease(clamp01((age - el.trace) / 10)), [], hull), hull, x: bx, y: by, k: 1, tone };
      },
    };
    return put(s, c, el);
  }

  function moteEl(s, c) {
    const { sea } = c, F = sea.F, W = sea.W, H = sea.H, n = sea.portrait ? 26 : 70, r = mulberry(17);
    const motes = Array.from({ length: n }, () => ({ x: r() * W, y: r() * H, ph: r() * TAU, sp: rr(r, 0.4, 1.2), z: Math.exp(rr(r, Math.log(4), Math.log(40))) }));
    return put(s, c, {
      type: "motes", z: 20, born: c.T0 + 6, fadeIn: 10, role: "motes",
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
      { x: 0.06, y: 0.97, canopy: true, float: [0.3, 0.5], bend: 0.3, blade: 0.42, gap: 2.6, lean: [0.0, 0.02], curve: [0.015, 0.03] },
      { x: 0.6, y: 0.57, top: 0.4, blade: 0.75, gap: 1.6 },
      { x: 0.86, y: 0.88, top: 0.3, blade: 0.5, gap: 2.2, lean: [-0.06, -0.02] },
      ...(sea.roomy ? [{ x: 0.3, y: 0.62, top: 0.47, blade: 0.7, gap: 1.6 }] : []),
    ].map(q => standAt(sea, q));
    return [
      { x: -0.005, z: 3.6, n: 1, canopy: true }, { x: 0.075, z: 5.2, n: 1, canopy: true }, { x: 0.2, z: 9, n: 1, len: [5, 8] }, { x: 0.34, z: 15, n: 1, len: [3.5, 5.5] }, { x: 0.12, z: 26, n: 1, len: [2.5, 4] },
      { x: 0.5, z: 34, n: 1, len: [2, 3.2] }, { x: 0.58, z: 42, n: 1, len: [1.6, 2.6] }, { x: 0.66, z: 12, n: 1, len: [4, 6.5] }, { x: 0.7, z: 4.0, n: 1, canopy: true },
      { x: 0.86, z: 4.15, n: 1, canopy: true, lift: 0.9 }, { x: 0.97, z: 4.2, n: 1, canopy: true, lift: 1.9 }, { x: 0.9, z: 20, n: 1, len: [3, 5] },
    ].map(q => ({ ...q, x: q.x * W }));
  }

  function standAt(sea, q) {
    const z = sea.zAt(q.y), L = q.top == null ? 0 : ((q.y - q.top) * sea.H) / sea.ppm(z);
    return { ...q, x: q.x * sea.W, z, n: 1, len: [L * 0.94, L] };
  }

  function placeAnchors(s, c) {
    const { sea } = c;
    surfaceEl(s, c);
    lightEl(s, c);
    sandEl(s, c);
    s.kelp.reef = reefEls(s, c);
    const mid = sea.W / 2;
    standsOf(sea).forEach((q, i) => {
      const base = { ...q, seed: 400 + i * 13, at: 7 + 16 * clamp01(Math.abs(q.x - mid) / mid) };
      const rock = q.lift && rockEl(s, c, { x: q.x, z: q.z - 0.05, w: rr(mulberry(i + 3), 1.0, 1.7), h: rr(mulberry(i + 9), 0.35, 0.6), lift: q.lift ?? 0, seed: 600 + i, at: base.at - 1 });
      s.kelp.stands[i] = { rock, kelp: kelpEl(s, c, base) };
    });
    if (!sea.portrait) moteEl(s, c);
  }


  function band(s, lo, hi) {
    const { tide, sea } = s.kelp;
    let a = lo;
    if (tide.rises) a = Math.max(a, tide.base() + 0.12 * sea.F);
    return a < hi ? [a, hi] : null;
  }
  function fin(s, el) {
    const K = s.kelp;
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
  function fishInto(out, cx, cy, psi, size, t, ph, fine, hull) {
    const flip = Math.cos(psi) < 0, ang = flip ? psi - Math.PI : psi, co = Math.cos(ang), si = Math.sin(ang), mx = flip ? -1 : 1;
    const draw = part => {
      const pts = part.pts.map(([x, y]) => { const w = clamp01((0.2 - x) / 0.75), yb = y + 0.07 * w * w * Math.sin(9 * x - 11 * t - ph), lx = x * mx * size, ly = yb * size; return [cx + lx * co - ly * si, cy + lx * si + ly * co]; });
      out.push({ pts, a: part.a });
      return pts;
    };
    const [top, bottom, tail, fin] = FISH.body.map(draw);
    hull?.push([...top, ...bottom.slice().reverse()], tail, fin);
    if (fine) FISH.fine.forEach(draw);
  }

  function spawnSchool(s, big) {
    const K = s.kelp, sea = K.sea, p = sea.portrait, r = s.rand, z = big ? rr(r, 5.5, 8.5) : p ? rr(r, 5.5, 8) : rr(r, 8, 17);
    const len = big ? rr(r, 0.26, 0.34) : rr(r, 0.11, 0.16), n = big ? 6 + Math.floor(r() * 4) : p ? 4 + Math.floor(r() * 3) : 11 + Math.floor(r() * 8);
    const kappa = s.fit(sea.ppm(z), len, big ? 26 : 13), px = len * kappa;
    const bandY = band(s, sea.ys + 0.14 * sea.H, Math.min(sea.floorY(z) - (p ? 0.45 : 1.2) * sea.ppm(z), sea.H * 0.88));
    if (!bandY) return null;
    const ymid = (bandY[0] + bandY[1]) / 2, half = (bandY[1] - bandY[0]) / 2 + 1, v = rr(r, 1.0, 1.5) * sea.ppm(z), edge = (big ? 3 : 5) * px + 40;
    const cr = crossing(s, r, kappa, edge, 0.86 * v), spread = big ? 3.2 : p ? 3.4 : 5, y0 = lerp(bandY[0], bandY[1], r()), ph0 = r() * TAU;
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
        const parts = [], hull = [], fine = px >= 22;
        for (const f of fish) {
          const bob = Math.sin(age * 0.8 + f.ph), q = rot2([f.u * (1 + 0.1 * bob), f.v + 0.12 * px * Math.sin(age * 0.9 + f.ph * 2)], st.psi);
          fishInto(parts, st.x + q[0], st.y + q[1], st.psi + 0.14 * Math.sin(age * 1.3 + f.ph), px * f.sc, age * (big ? 0.9 : 1.2), f.ph, fine, hull);
        }
        return { parts, hull, x: 0, y: 0, k: 1, tone: toneSea(z), alpha: 1 };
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
      pose(t) {
        const ph = (t * TAU) / 4.6, st = Math.sin(ph);
        const fl = [flipper([14, 8], 1.95 + 0.62 * Math.sin(ph - 0.6), 44, 8, 0.5 * Math.cos(ph - 0.6), 0.55), flipper([-40, 8], 1.7 + 0.25 * Math.sin(ph - 1), 22, 6, 0.3 * Math.cos(ph - 1)), flipper([20, 9], 1.95 + 0.62 * st, 48, 9, 0.5 * Math.cos(ph))];
        return { parts: [fl[0], ...still, fl[1], fl[2]], hull: [...hull, ...fl.map(f => f.pts)] };
      },
    };
  })();

  function spawnTurtle(s) {
    const K = s.kelp, sea = K.sea, p = sea.portrait, r = s.rand, z = p ? rr(r, 5.6, 7) : rr(r, 4.6, 7), kappa = s.fit(sea.ppm(z), 1.1, p ? 80 : 130), k = kappa * 0.0095;
    const bandY = band(s, sea.ys + 0.2 * sea.H, Math.min(sea.floorY(z) - (p ? 0.55 : 1.1) * sea.ppm(z), sea.H * 0.78));
    if (!bandY) return null;
    const y0 = lerp(bandY[0], bandY[1], r()), amp = (p ? 0.02 : 0.045) * sea.H, cr = crossing(s, r, kappa, 70 * k * 1.3, rr(r, 0.45, 0.65) * sea.ppm(z)), ph = r() * TAU;
    return fin(s, {
      type: "turtle", z, life: cr.life, endDur: 0,
      frame(age) {
        const y = clamp(y0 + amp * Math.sin(age * 0.13 + ph), bandY[0], bandY[1]), pose = TURTLE.pose(age + ph);
        return { parts: pose.parts, x: cr.x(age), y, k, dir: cr.dir, rot: 0.06 * Math.cos(age * 0.13 + ph) * 3, hull: pose.hull, tone: toneSea(z) };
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
    const K = s.kelp, sea = K.sea, p = sea.portrait, r = s.rand, z = p ? rr(r, 4.6, 6) : rr(r, 5, 12), R = rr(r, 0.2, 0.32), kappa = s.fit(sea.ppm(z), 2 * R, 34), k = kappa * R, v = rr(r, 0.09, 0.15) * kappa * (p ? 0.4 : 1), drift = 0.05 * kappa;
    const yEnd = sea.ys + (p ? 0.1 : 0.2) * sea.H, bandY = band(s, yEnd + 16 * v, Math.min(sea.floorY(z) - (p ? 0.3 : 0.8) * kappa, sea.H * 0.92));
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

  const CRAB_SHELL = [catmull([[-36, 0], [-33, -13], [-18, -21], [0, -23], [18, -21], [33, -13], [36, 0]]), catmull([[-36, 0], [-26, 9], [0, 13], [26, 9], [36, 0]])];
  const CRAB_HULL = [[...CRAB_SHELL[0], ...CRAB_SHELL[1].slice().reverse()], ell(-54, -37, 6, 8, 14).pts, ell(54, -37, 6, 8, 14).pts];
  function crabParts(lp, t) {
    const out = [{ pts: CRAB_SHELL[0] }, { pts: CRAB_SHELL[1] }, fade(S([-20, -14], [0, -17], [20, -14]), 0.5)];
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
    if (K.tide.rises && yf < K.tide.base() + 0.2 * sea.F) return null;
    const dir = r() < 0.5 ? 1 : -1, x0 = rr(r, 0.1, 0.9) * sea.W, vmax = 0.2 * kappa, ph = r() * TAU, life = rr(r, 26, 42);
    return fin(s, {
      type: "crab", z, life, endDur: 4, fadeIn: 3,
      frame(age) {
        const dx = dir * vmax * (0.45 * age + 0.8 * Math.sin(age * 0.45 + ph));
        return { parts: crabParts(dx / (0.035 * kappa), age), hull: CRAB_HULL, x: x0 + dx, y: yf - 21 * k, k, tone: toneSea(z) };
      },
    });
  }

  function spawnBubbles(s) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = rr(r, 3.8, 9), x0 = rr(r, 0.06, 0.94) * sea.W, yf = sea.floorY(z), kappa = sea.ppm(z);
    if (K.tide.rises && yf < K.tide.base() + 0.25 * sea.F) return null;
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
    const body = catmull([...up, [-28, 0], ...low.slice(1).reverse()], true);
    out.push({ pts: body });
    out.body = body;
    out.push(S([36, 0], [41, -3], [44, -7]), S([36, 0], [41, 3], [44, 7]));
    out.push(fade(S([24, 0], [4, -12 * (1 - 0.1 * Math.sin(ph))], [-10, -24 + 4 * Math.sin(ph - 1.6)]), 0.45), fade(S([24, 0], [4, 12 * (1 - 0.1 * Math.sin(ph))], [-10, 24 - 4 * Math.sin(ph - 1.6)]), 0.45), fade(L([30, 0], [-24, 0]), 0.35));
    out.push(S([-27, 0], [-52, 2 + 4 * Math.sin(t * 1.4)], [-80, -1 + 8 * Math.sin(t * 1.4 - 1)], [-112, 3 + 11 * Math.sin(t * 1.4 - 2)]));
    return out;
  }
  function spawnRay(s) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = rr(r, 7, 11), kappa = s.fit(sea.ppm(z), 2, 150), k = kappa * 0.0125;
    const bandY = band(s, sea.ys + 0.26 * sea.H, Math.min(sea.floorY(z) - 1.6 * sea.ppm(z), sea.H * 0.72));
    if (!bandY) return null;
    const y0 = lerp(bandY[0], bandY[1], r()), cr = crossing(s, r, kappa, 130 * k, rr(r, 0.7, 1.0) * sea.ppm(z)), ph = r() * TAU;
    return fin(s, {
      type: "ray", z, life: cr.life, endDur: 0,
      frame(age) {
        const parts = rayParts(age + ph);
        return { parts, x: cr.x(age), y: clamp(y0 + 0.04 * sea.H * Math.sin(age * 0.12 + ph), bandY[0], bandY[1]), k, dir: cr.dir, rot: 0.1 * Math.sin(age * 0.12 + ph + 1.2), hull: [parts.body], tone: toneSea(z) };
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
    const out = [], n = 3 + Math.floor(r() * 3), hull = [];
    out.hull = hull;
    for (let i = 0; i < n; i++) {
      const cx = (i - (n - 1) / 2) * h * 0.3 + (r() - 0.5) * h * 0.08, th = h * (0.55 + 0.45 * r()), tw = h * 0.12 * (0.8 + 0.4 * r());
      hull.push([[cx - tw, 0], [cx - tw * 1.1, -th * 0.5], [cx - tw * 0.9, -th], [cx - tw * 0.6, -th - tw * 0.25], [cx + tw * 0.6, -th - tw * 0.25], [cx + tw * 0.9, -th], [cx + tw * 1.1, -th * 0.5], [cx + tw, 0]]);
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
    if (K.tide.rises && yf < K.tide.base() + 0.2 * sea.F) return null;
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
        return { parts, hull: still.hull, x, y: yf, k: kappa * hM, rot: kind === "grass" ? 0 : w * 0.03 * Math.sin(age * 0.7 + ph), tone: toneSea(z) };
      },
    });
  }


  const SUB = (() => {
    const top = S([2.5, 0.05], [2.3, -0.55], [1.4, -0.9], [0, -0.98], [-1.4, -0.85], [-2.2, -0.45], [-2.55, -0.05]);
    const bot = S([2.5, 0.05], [2.3, 0.5], [1.4, 0.82], [0, 0.9], [-1.4, 0.75], [-2.2, 0.38], [-2.55, 0.05]);
    const still = [
      top, bot,
      S([-0.8, -0.97], [-0.75, -1.45], [-0.45, -1.62]), L([-0.45, -1.62], [0.4, -1.62]), S([0.4, -1.62], [0.7, -1.45], [0.85, -0.97]),
      L([0.05, -1.62], [0.05, -2.15]), L([0.05, -2.15], [0.42, -2.15]),
      ell(1.45, -0.05, 0.24, 0.24, 14), ell(0.7, -0.05, 0.24, 0.24, 14), ell(-0.05, -0.05, 0.24, 0.24, 14), ell(0.15, -1.22, 0.17, 0.17, 12),
      fade(S([-1.8, 0.2], [0, 0.3], [2.0, 0.22]), 0.5),
      S([-2.0, -0.5], [-2.6, -1.0], [-2.95, -1.1]), L([-2.95, -1.1], [-2.75, -0.1]),
      S([-2.0, 0.45], [-2.6, 0.95], [-2.9, 1.05]), L([-2.9, 1.05], [-2.72, 0.1]),
      ell(2.4, 0.45, 0.14, 0.12, 10),
    ];
    const hull = [[...top.pts, ...bot.pts.slice().reverse()], [[-0.8, -0.95], [-0.45, -1.62], [0.4, -1.62], [0.85, -0.95]], [[-2.0, -0.5], [-2.6, -1.0], [-2.95, -1.1], [-2.75, -0.1]], [[-2.0, 0.45], [-2.6, 0.95], [-2.9, 1.05], [-2.72, 0.1]]];
    function parts(t, beam, lite) {
      const out = (lite ? still.filter((_, i) => ![8, 9, 11].includes(i)) : still).slice(), c = Math.abs(Math.sin(t * 7.3));
      out.push(fade(L([-3.05, -0.55 * c], [-3.05, 0.55 * c]), 0.8));
      if (!lite) out.push(fade(L([-3.05, -0.55 * (1 - c)], [-3.05, 0.55 * (1 - c)]), 0.45));
      for (let j = 0; j < (lite ? 0 : 4); j++) {
        const q = ((t * 0.5 + j * 0.55) % 2.2) / 2.2, rad = 0.07 + 0.05 * q;
        out.push({ ...ell(-3.4 - q * 2.1, -0.15 - q * 0.9 + 0.12 * Math.sin(t * 2 + j), rad, rad, 8), a: 1 - q });
      }
      if (beam > 0.02) {
        const o = [2.55, 0.45], a0 = 0.34, len = 4.6;
        for (const sg of [-1, 1]) {
          const ang = a0 + sg * 0.17, p = i => [o[0] + Math.cos(ang) * len * i, o[1] + Math.sin(ang) * len * i];
          for (let i = 0; i < 3; i++) out.push({ pts: [p(i / 3), p((i + 1) / 3)], a: beam * [0.7, 0.42, 0.2][i] });
        }
        const e = [o[0] + Math.cos(a0) * len, o[1] + Math.sin(a0) * len];
        out.push({ pts: arc(e[0], e[1], 0.2, 0.75, -1.4, 1.4, 12).pts, a: 0.5 * beam });
      }
      return out;
    }
    return { parts, hull };
  })();

  const WHALE = (() => {
    const HW = [[0, 0.05], [0.03, 0.55], [0.1, 1.15], [0.25, 1.6], [0.42, 1.55], [0.6, 1.1], [0.78, 0.62], [0.92, 0.32], [1, 0.2]];
    const hw = u => {
      for (let i = 1; i < HW.length; i++) if (u <= HW[i][0]) { const a = HW[i - 1], b = HW[i]; return lerp(a[1], b[1], ease((u - a[0]) / (b[0] - a[0]))); }
      return HW.at(-1)[1];
    };
    function parts(t) {
      const N = 22, Ln = 14, sp = [], out = [], top = [], bot = [], nrm = [];
      for (let i = 0; i <= N; i++) { const u = i / N; sp.push([Ln / 2 - Ln * u, 1.0 * Math.pow(u, 1.7) * Math.sin(TAU * (0.6 * u - t / 7.5)) + 0.12 * Math.sin(TAU * t / 7.5)]); }
      sp.forEach((p, i) => {
        const a = sp[Math.max(0, i - 1)], b = sp[Math.min(N, i + 1)], dx = b[0] - a[0], dy = b[1] - a[1], d = Math.hypot(dx, dy) || 1, nx = -dy / d, ny = dx / d, w = hw(i / N);
        nrm.push([nx, ny, w]);
        top.push([p[0] + nx * w, p[1] + ny * w]); bot.push([p[0] - nx * w * 0.8, p[1] - ny * w * 0.8]);
      });
      out.push({ pts: catmull(top) }, { pts: catmull(bot) });
      const T = sp[N], ang = Math.atan2(sp[N][1] - sp[N - 1][1], sp[N][0] - sp[N - 1][0]), at = ([x, y]) => { const q = rot2([x, y], ang); return [T[0] + q[0], T[1] + q[1]]; };
      const fl = Math.sin(TAU * (t / 7.5 - 0.15)) * 0.25;
      const flA = catmull([[0, 0], [0.7, -0.5 + fl], [1.7, -1.7 + fl]].map(at)), flB = catmull([[0, 0], [0.7, 0.5 + fl], [1.7, 1.7 + fl]].map(at)), flC = catmull([[1.7, -1.7 + fl], [1.1, 0], [1.7, 1.7 + fl]].map(at));
      out.push({ pts: flA }, { pts: flB }, { pts: flC });
      const ri = Math.round(0.3 * N), root = bot[ri], sw = 0.25 * Math.sin(TAU * t / 7.5 + 1);
      const fp = ([x, y]) => [root[0] + x + sw * y * 0.3, root[1] + y];
      const pecA = catmull([[0, 0], [-0.5, 1.0], [-1.7, 2.2]].map(fp)), pecB = catmull([[-0.7, 0.1], [-1.3, 0.9], [-1.7, 2.2]].map(fp));
      out.push({ pts: pecA }, { pts: pecB });
      const di = Math.round(0.62 * N), dr = top[di], dorsal = catmull([[dr[0] + 0.3, dr[1] + 0.05], [dr[0] - 0.4, dr[1] - 0.75], [dr[0] - 1.1, dr[1] + 0.1]]);
      out.push({ pts: dorsal });
      for (let j = 1; j <= 4; j++) {
        const pts = [];
        for (let i = 2; i <= 9; i++) { const [nx, ny, w] = nrm[i]; pts.push([sp[i][0] - nx * w * (0.12 + 0.12 * j), sp[i][1] - ny * w * (0.12 + 0.12 * j)]); }
        out.push(fade(S(...pts), 0.4));
      }
      const h = nrm[4];
      out.push(fade(S(...[1, 2, 3, 4, 5].map(i => [sp[i][0] - nrm[i][0] * nrm[i][2] * 0.5, sp[i][1] - nrm[i][1] * nrm[i][2] * 0.5])), 0.8), ell(sp[3][0] - nrm[3][0] * hw(0.14) * 0.15, sp[3][1] - nrm[3][1] * hw(0.14) * 0.15 - 0.05, 0.1, 0.1, 8));
      return { parts: out, hull: [[...top, ...bot.slice().reverse()], [...flA, ...flC, ...flB.slice().reverse()], [...pecA, ...pecB.slice().reverse()], dorsal] };
    }
    return { parts };
  })();

  const WRECK = (() => {
    const gun = S([-6.6, -3.4], [-3.5, -2.9], [0.5, -3.0], [4, -3.6], [6.7, -4.6]);
    const stem = S([6.7, -4.6], [6.5, -2.6], [5.6, -0.6]);
    const keel = S([-6.2, -0.2], [-3, 0.35], [1, 0.4], [4, 0.1], [5.6, -0.6]);
    const gy = x => yOn(gun.pts, x), ky = x => yOn(keel.pts, x);
    const r = mulberry(5);
    const stern = [L([-6.6, -3.4], [-6.35, -2.2]), L([-6.35, -2.2], [-6.7, -1.4]), L([-6.7, -1.4], [-6.3, -0.6]), L([-6.3, -0.6], [-6.2, -0.2])];
    const mound = [S([-8.6, 0.55], [-4, -0.1], [2, 0.05], [8.4, 0.6]), fade(S([-7, 0.9], [-2, 0.55], [4, 0.7]), 0.55), fade(S([-5, 1.4], [0, 1.0], [6, 1.2]), 0.35)];
    const ribs = [-5.7, -4.8, -3.9, -3.0, -2.2].map(x => S([x, ky(x) - 0.05], [x - 0.25, (ky(x) + gy(x)) / 2], [x + 0.1, gy(x) + r() * 0.9]));
    const planks = [
      S([-1.5, -2.2], [1, -2.1], [4, -2.5], [6.3, -3.5]), S([-1.5, -1.3], [1, -1.2], [3.6, -1.5], [6.1, -2.3]), S([-1.5, -0.6], [1, -0.4], [3.6, -0.5], [5.6, -1.0]),
      fade(L([-1.5, gy(-1.5)], [-1.5, ky(-1.5)]), 0.7),
    ];
    const ports = [1.6, 3.0, 4.4].map(x => ell(x, (gy(x) + ky(x)) / 2 - 0.45, 0.22, 0.22, 12));
    const hullPoly = [...gun.pts.filter(p => p[0] >= -1.5), ...stem.pts.slice(1), ...keel.pts.filter(p => p[0] >= -1.5).reverse()];
    const mast = [L([1.2, -2.9], [0.9, -7.4]), L([1.4, -2.9], [1.2, -6.9]), L([0.9, -7.4], [1.2, -6.9]), L([-1.2, -6.1], [3.4, -5.7]), L([-1.2, -6.1], [-1.15, -5.85]),
      fade(S([-1.1, -6.0], [-0.9, -4.6], [-0.4, -3.4]), 0.7), fade(S([1.0, -5.9], [1.2, -4.8], [0.6, -3.6]), 0.55),
      fade(S([1.0, -7.2], [3.4, -6.0], [6.5, -4.6]), 0.7), fade(S([0.95, -7.0], [-2, -5.2], [-5.3, -3.3]), 0.7)];
    const bowsprit = [L([6.7, -4.6], [9.1, -5.8]), L([6.5, -4.1], [8.6, -5.2])];
    const weed = [-5.2, -3.4, 0.3, 4.6, 6.4].flatMap((x, i) => tuftM(x, gy(x) + 0.05, 1.3 + 0.4 * (i % 2)));
    return {
      keel: [keel, ...stern, ...mound], ribs, hull: [gun, stem, ...planks, ...ports, ...bowsprit], hullPoly: [hullPoly], mast, weed,
      moundHull: [[[-8.6, 0.55], [-4, -0.1], [2, 0.05], [8.4, 0.6], [4, 1.2], [-4, 1.2]]],
      thin: {
        keel: [keel, ...stern.filter((_, i) => i % 2 === 0), mound[0]], ribs: ribs.filter((_, i) => i % 2 === 0), hull: [gun, stem, planks[0], bowsprit[0]],
        mast: [mast[0], mast[1], mast[2], mast[7]], weed: weed.slice(0, 1),
      },
    };
  })();

  const CHEST = (() => {
    const body = [...rect(-0.6, -0.55, 1.2, 0.55), fade(L([-0.6, -0.47], [0.6, -0.47]), 0.6), fade(L([-0.35, -0.55], [-0.35, 0]), 0.7), fade(L([0.35, -0.55], [0.35, 0]), 0.7), ...rect(0.55, -0.4, 0.1, 0.17).map(c => fade(c, 0.9))];
    const sand = [fade(S([-1.2, 0.05], [0, -0.14], [1.3, 0.05]), 0.8), fade(S([-1.7, 0.3], [0, 0.14], [1.8, 0.3]), 0.5), fade(S([-1.0, 0.5], [0.2, 0.36], [1.3, 0.5]), 0.35)];
    const BOX = [[-0.6, -0.55], [0.6, -0.55], [0.6, 0], [-0.6, 0]];
    const lid = [S([0, 0], [0.1, -0.38], [0.6, -0.5], [1.1, -0.36], [1.2, 0]), L([0, 0], [1.2, 0]), fade(L([0.35, 0], [0.4, -0.46]), 0.7), fade(L([0.8, 0], [0.85, -0.44]), 0.7)];
    function parts(theta, t) {
      const out = [...body, ...sand], hinge = [-0.6, -0.55], c = Math.cos(theta), sn = Math.sin(theta), turn = ([x, y]) => [hinge[0] + x * c + y * sn, hinge[1] - x * sn + y * c];
      for (const ln of lid) out.push({ ...ln, pts: ln.pts.map(turn) });
      out.hull = [BOX, lid[0].pts.map(turn)];
      if (theta > 0.12) {
        const g = clamp01((theta - 0.12) / 0.5);
        out.push({ ...S([-0.55, -0.55], [-0.2, -0.82], [0.25, -0.84], [0.55, -0.55]), a: g });
        [[-0.3, -0.7], [0.0, -0.78], [0.3, -0.72], [-0.1, -0.64], [0.15, -0.66]].forEach(([x, y]) => out.push({ ...ell(x, y, 0.09, 0.05, 8), a: g }));
        [[-0.15, -0.95, 0], [0.2, -1.05, 2.1]].forEach(([x, y, ph]) => { const q = 0.5 + 0.5 * Math.sin(t * 1.5 + ph), l = 0.28 * q * g; out.push({ ...L([x - l, y], [x + l, y]), a: q * g }, { ...L([x, y - l], [x, y + l]), a: q * g }); });
      }
      return out;
    }
    return { parts, sand, hull: [BOX] };
  })();

  const CAVE = (() => {
    const mass = S([-8.5, 0], [-8.0, -2.2], [-6.4, -4.4], [-3.6, -6.6], [-0.5, -7.5], [2.8, -6.9], [5.6, -5.0], [7.6, -2.6], [8.6, 0]);
    const rr0 = mulberry(77);
    const cracks = [[-5.4, -3.0], [4.8, -3.4], [1.5, -6.4]].map(([x, y]) => fade(S([x, y], [x + 0.6, y - 0.9], [x + 0.3, y - 1.7]), 0.6));
    const tufts = [-6.8, 3.4, 6.4].flatMap(x => tuftM(x, yOn(mass.pts, x) + 0.1, 1.4));
    const dome = [mass, ...cracks, ...tufts];
    const archPts = [[-2.7, 0], [-2.7, -2.6], [-1.5, -4.2], [0.1, -4.6], [1.6, -4.1], [2.7, -2.4], [2.9, 0]];
    const arch = scale => S(...archPts.map(([x, y]) => [x * scale + (1 - scale) * 1.1, y * scale]));
    const mouth = [arch(1), fade(arch(0.74), 0.55), fade(arch(0.5), 0.3), fade(S([-2.7, 0], [0, 0.35], [2.9, 0]), 0.6)];
    const archSp = S(...archPts).pts, stal = [-1.8, -0.9, 0.2, 1.1, 1.9].map(x => { const y = yOn(archSp, x); return fade(L([x, y + 0.05], [x + 0.05, y + 0.5 + 0.3 * Math.abs(Math.sin(x * 3))]), 0.7); });
    return { dome, thin: { dome: [mass, cracks[0]], mouth: [mouth[0], mouth[1]] }, mouth: [...mouth, ...stal], domeHull: [[...mass.pts, [8.6, 0.2], [-8.5, 0.2]]], mouthHull: [archPts.map(p => p).concat([[2.9, 0.3], [-2.7, 0.3]])] };
  })();

  function spawnWhale(s) {
    const K = s.kelp, sea = K.sea, r = s.rand, z = sea.portrait ? rr(r, 10, 12) : rr(r, 30, 36), k = sea.portrait ? (0.4 * sea.W) / 14 : s.fit(sea.ppm(z), 14, 300);
    const y0 = sea.portrait ? lerp(0.22, 0.32, r()) * sea.H : lerp(sea.ys + 0.2 * sea.H, sea.ys + 0.46 * sea.H, r()), cr = crossing(s, r, k, 9.5 * k, rr(r, 0.7, 0.9) * k), ph = r() * TAU;
    return {
      type: "whale", z, life: cr.life, endDur: 0,
      frame(age) {
        const w = WHALE.parts(age * 0.9 + ph);
        return { parts: w.parts, hull: w.hull, x: cr.x(age), y: y0 + 0.02 * sea.H * Math.sin(age * 0.1 + ph), k, dir: cr.dir, rot: 0.03 * Math.sin(age * 0.11 + ph), tone: toneSea(z) + 0.18 };
      },
    };
  }

  const STAGES = ["forest", "floor", "wreck", "deep", "overgrown"];

  const CREATURES = ["school", "shoal", "turtle", "jelly", "crab", "bubbles", "boat", "ray", "whale"];
  const PHONE_CUT = /^(shoal|bubbles|boat|ray|coral)$/;
  function roomFor(s) { return !s.kelp.sea.portrait || CREATURES.reduce((n, t) => n + s.alive(t), 0) < 2; }
  function capped(spawn) { return s => (roomFor(s) ? spawn(s) : null); }
  function themeFor(stage, portrait) {
    const f = { school: 2, shoal: 12, turtle: 26, jelly: 14, crab: 22, bubbles: 10, boat: 12, ray: 80, coral: 16, whale: 28 };
    const all = {
      school: { first: f.school, every: [4, 9], max: g => (g.portrait ? 1 : 3), spawn: s => spawnSchool(s, false) },
      shoal: { first: f.shoal, every: [20, 34], max: () => 1, spawn: s => spawnSchool(s, true) },
      turtle: { first: f.turtle, every: [60, 100], max: () => 1, spawn: spawnTurtle },
      jelly: { first: f.jelly, every: [18, 34], max: g => (g.portrait ? 1 : 2), spawn: spawnJelly },
      crab: { first: f.crab, every: [34, 60], max: () => 1, spawn: spawnCrab },
      bubbles: { first: f.bubbles, every: [16, 28], max: g => (g.portrait ? 1 : 2), spawn: spawnBubbles },
      boat: { first: f.boat, every: [70, 120], max: () => 1, spawn: spawnBoat },
      ray: { first: f.ray, every: [120, 190], max: () => 1, spawn: spawnRay },
      coral: { first: f.coral, every: [10, 18], max: g => (g.portrait ? 0 : 4), spawn: spawnCoral },
      whale: { first: 10, every: [95, 150], max: () => 1, spawn: spawnWhale },
    };
    const keep = { forest: ["school", "shoal", "turtle", "jelly", "crab", "bubbles", "boat", "ray", "coral"], floor: ["school", "turtle", "jelly", "crab", "bubbles", "boat", "coral"],
      wreck: ["school", "shoal", "turtle", "jelly", "crab", "bubbles", "ray", "coral"], deep: ["school", "jelly", "bubbles", "ray", "whale", "turtle"], overgrown: ["school", "shoal", "jelly", "crab", "bubbles", "coral", "whale", "turtle"] }[stage];
    const cast = portrait ? keep.filter(k => !PHONE_CUT.test(k)) : keep;
    return { id: "kelp", name: "Kelp forest · " + stage, events: Object.fromEntries(cast.map(k => [k, { ...all[k], spawn: capped(all[k].spawn) }])) };
  }

  function layoutOf(sea) {
    const W = sea.W, p = sea.portrait;
    if (p) {
      const at = (x, y, width, span) => { const z = sea.zAt(y); return { x: x * W, z, f: (width * W) / span / sea.ppm(z) }; };
      return { wreck: at(0.62, 0.68, 0.7, 17), chest: at(0.68, 0.8, 0.14, 2.4), cave: at(0.99, 0.58, 0.45, 17), sub: { z: 4, sizeZ: 4, f: 0.22 } };
    }
    return {
      wreck: { x: W * (p ? 0.74 : 0.27), z: p ? 7 : 24, f: p ? 0.116 : 1 }, chest: { x: W * (p ? 0.5 : 0.56), z: p ? 6.5 : 15, f: p ? 0.5 : 1 }, cave: { x: W * (p ? 0.97 : 0.86), z: p ? 8 : 16, f: p ? 0.3 : 1 },
      sub: { z: p ? 4 : 15.5, sizeZ: p ? 4 : 34, f: p ? 0.22 : 1 },
    };
  }

  function subKeys(sea, lay, k) {
    const W = sea.W, H = sea.H, p = sea.portrait, wx = lay.wreck.x, cx = lay.chest.x, kx = lay.cave.x, fy = sea.floorY(lay.sub.sizeZ);
    const high = 0.19 * H, low = h => fy - h * k;
    if (p) {
      const y = low(1.0);
      return [
        { t: 0, x: -0.25 * W, y, lamp: 0 }, { t: 50, x: -0.25 * W, y, lamp: 0.6 }, { t: 75, x: 0.02 * W, y, lamp: 0.8 }, { t: 92, x: 0.2 * W, y, lamp: 0.6 }, { t: 106, x: 0.2 * W, y, lamp: 0.6 },
        { t: 126, x: cx - 0.25 * W, y, lamp: 1 }, { t: 160, x: cx - 0.25 * W, y, lamp: 1 }, { t: 196, x: kx - 0.3 * W, y, lamp: 1 }, { t: 212, x: kx - 0.3 * W, y, lamp: 0.8 }, { t: 246, x: 1.25 * W, y, lamp: 0.3 },
      ];
    }
    const hold = cx - 0.08 * W, cruise = high;
    return [
      { t: 0, x: -0.14 * W, y: cruise, lamp: 0 }, { t: 50, x: -0.14 * W, y: cruise, lamp: 0.6 }, { t: 78, x: wx - 0.03 * W, y: cruise, lamp: 0.9 }, { t: 94, x: hold, y: cruise, lamp: 0.9 }, { t: 106, x: hold, y: cruise, lamp: 0.6 },
      { t: 124, x: hold, y: low(1.4), lamp: 1 }, { t: 160, x: hold, y: low(1.4), lamp: 1 }, { t: 196, x: kx - 0.19 * W, y: low(1.7), lamp: 1 }, { t: 212, x: kx - 0.19 * W, y: low(1.7), lamp: 0.8 }, { t: 246, x: 1.2 * W, y: 0.3 * H, lamp: 0.3 },
    ];
  }
  function poseAt(keys, tau) {
    if (tau <= keys[0].t) return keys[0];
    for (let i = 1; i < keys.length; i++) if (tau <= keys[i].t) {
      const a = keys[i - 1], b = keys[i], u = ease((tau - a.t) / (b.t - a.t));
      return { x: lerp(a.x, b.x, u), y: lerp(a.y, b.y, u), lamp: lerp(a.lamp, b.lamp, u) };
    }
    return keys.at(-1);
  }

  function subEl(s) {
    if (s.kelp.sea.portrait) return null;
    const o = s.ocean, sea = s.kelp.sea, lay = o.lay.sub, k = s.fit(sea.ppm(lay.sizeZ) * lay.f, 6, sea.portrait ? 120 : 200), keys = subKeys(sea, o.lay, k);
    return s.add({
      type: "sub", z: lay.z, born: -300, life: Infinity,
      frame(age) {
        const p = poseAt(keys, o.tau), p2 = poseAt(keys, o.tau + 0.6), x = p.x;
        if (x < -3.3 * k || x > sea.W + 3.4 * k) return null;
        const y = p.y - 0.12 * k * Math.sin(s.t * 0.7), pitch = clamp((p2.y - p.y) / Math.max(40, Math.abs(p2.x - p.x) * 8 + 40), -0.12, 0.12);
        return { parts: SUB.parts(s.t, p.lamp, sea.portrait), hull: SUB.hull, x, y, k, rot: pitch, tone: toneSea(lay.sizeZ) + 0.26 };
      },
    });
  }

  function bornOf(s, live, delay) { return live ? s.t + delay : s.ocean.opening ? 6 + s.rand() * 16 : -300; }
  function anchorCtx(s, live) { return { sea: s.kelp.sea, tide: s.kelp.tide, T0: live ? s.t : s.ocean.opening ? 0 : -300 }; }
  function leave(s, live, i, keepRock) {
    const st = s.kelp.stands[i]; if (!st) return;
    for (const e of (keepRock ? [st.kelp] : [st.kelp, st.rock]).filter(Boolean)) live ? s.retire(e, s.t, 12, "untrace") : (s.els = s.els.filter(x => x !== e));
  }
  function piece(s, live, spec) {
    const sea = s.kelp.sea, k = spec.k ?? sea.ppm(spec.z), y = sea.floorY(spec.z);
    const parts = spec.parts && slips(spec.parts, spec.seed ?? 3, 0.02), born = bornOf(s, live, 0);
    return s.add({
      type: spec.type, z: spec.z, born, trace: spec.trace, pens: spec.pens ?? 2, endDur: 6,
      frame: age => { const d = spec.dyn?.(age); return { parts: d ?? parts, x: spec.x, y: y + (spec.dy ?? 0) * k, k, hull: d?.hull ?? spec.hull, tone: toneSea(spec.z) + (spec.tone ?? 0.14), rot: spec.rot ?? 0 }; },
    });
  }
  function regrow(s, live, i) {
    const sea = s.kelp.sea, W = sea.W, p = sea.portrait;
    if (p) {
      const q = [{ x: 0.8, y: 0.86, top: 0.26, blade: 0.6, gap: 1.9 }, { x: 0.36, y: 0.6, top: 0.44, blade: 0.75, gap: 1.6 }][i];
      if (q) kelpEl(s, anchorCtx(s, live), { ...standAt(sea, q), seed: 900 + i * 7, at: 0 });
      return;
    }
    const spec = [[0.19, 19, 2], [0.37, 13, 2], [0.56, 30, 2], [0.31, 36, 2]][i];
    if (!spec) return;
    const c = anchorCtx(s, live), z = spec[1];
    if (!p) rockEl(s, c, { x: spec[0] * W, z: z - 0.05, w: 1.3, h: 0.45, lift: 0, seed: 700 + i, at: 0 });
    kelpEl(s, c, { x: spec[0] * W, z, n: spec[2], len: [3.5 + (i % 2), 5.5], blade: 1, seed: 900 + i * 7, at: 0 });
  }

  function stepsOf(s) {
    const sea = s.kelp.sea, lay = s.ocean.lay, p = sea.portrait, W = sea.W;
    const wz = lay.wreck.z, kw = sea.ppm(wz) * lay.wreck.f, kc = s.fit(sea.ppm(lay.chest.z) * lay.chest.f, 1.4, p ? 56 : 64), kv = sea.ppm(lay.cave.z) * lay.cave.f;
    const rich = !p || sea.roomy, stands = p ? { A: [1], B: sea.roomy ? [3] : [], C: [], late: [2], later: [], bare: [] } : { A: [2], B: [3], C: [4], late: [11], later: [7], bare: [9, 10] };
    const wreckPiece = (type, name, trace, extra = {}) => (s2, live) => piece(s2, live, { type, parts: (p ? WRECK.thin : WRECK)[name], z: wz, x: lay.wreck.x, k: kw, trace, seed: 11, ...extra });
    return [
      { at: 35, ch: 1, dur: 10, run: (s2, l) => stands.A.forEach(i => leave(s2, l, i)) },
      { at: 43, ch: 1, dur: 10, run: (s2, l) => stands.B.forEach(i => leave(s2, l, i)) },
      { at: 51, ch: 1, dur: 10, run: (s2, l) => stands.C.forEach(i => leave(s2, l, i)) },
      { at: 58, ch: 1, dur: 9, run: wreckPiece("wreck", "keel", 16, { hull: WRECK.moundHull, dy: 0 }) },
      { at: 70, ch: 1, dur: 9, run: wreckPiece("wreck", "ribs", 14, { pens: 3 }) },
      { at: 85, ch: 2, dur: 9, run: wreckPiece("wreck", "hull", 18, { hull: WRECK.hullPoly, pens: 3 }) },
      { at: 97, ch: 2, dur: 8, run: wreckPiece("wreck", "mast", 14, { z: wz - 0.1 }) },
      { at: 108, ch: 2, dur: 6, run: wreckPiece("wreck", "weed", 10, { z: wz - 0.15, pens: 3 }) },
      { at: 112, ch: 2, dur: 8, run: (s2, l) => rich && piece(s2, l, { type: "chestmound", parts: CHEST.sand, z: lay.chest.z, x: lay.chest.x, k: kc, trace: 8, seed: 9 }) },
      { at: 120, ch: 2, dur: 8, run: (s2, l) => rich && piece(s2, l, { type: "chest", parts: null, dyn: age => CHEST.parts(chestLid(s2.ocean.tau), s2.t), z: lay.chest.z - 0.2, x: lay.chest.x, k: kc, trace: 10, hull: CHEST.hull, seed: 9 }) },
      { at: 148, ch: 3, dur: 8, run: (s2, l) => stands.late.forEach(i => leave(s2, l, i)) },
      { at: 156, ch: 3, dur: 7, run: () => {} },
      { at: 163, ch: 3, dur: 10, run: (s2, l) => rich && piece(s2, l, { type: "cave", parts: p ? CAVE.thin.dome : CAVE.dome, z: lay.cave.z, x: lay.cave.x, k: kv, trace: 24, hull: CAVE.domeHull, pens: 3, seed: 21 }) },
      { at: 178, ch: 3, dur: 10, run: (s2, l) => rich && piece(s2, l, { type: "cavemouth", parts: p ? CAVE.thin.mouth : CAVE.mouth, z: lay.cave.z - 0.3, x: lay.cave.x + 0.2 * kv, k: kv, trace: 16, hull: CAVE.mouthHull, pens: 3, seed: 22 }) },
      { at: 186, ch: 3, dur: 8, run: (s2, l) => stands.later.forEach(i => leave(s2, l, i)) },
      { at: 171, ch: 3, dur: 8, run: (s2, l) => stands.bare.forEach(i => leave(s2, l, i, true)) },
      { at: 214, ch: 4, dur: 14, run: (s2, l) => regrow(s2, l, 0) },
      { at: 226, ch: 4, dur: 14, run: (s2, l) => regrow(s2, l, 1) },
      { at: 238, ch: 4, dur: 14, run: (s2, l) => regrow(s2, l, 2) },
    ];
  }
  const chestLid = tau => ease(clamp01((tau - 156) / 6)) * 0.85;
  const ENTRY_TAU = [0, 77, 144, 204, 266];

  function open(s, entry) {
    const k = Math.max(0, STAGES.indexOf(entry.stage)), stage = STAGES[k], sea = seaGeo(s.g), tide = makeTide(sea), lay = layoutOf(sea);
    s.kelp = { sea, tide, clip: null, used: [], stands: [] };
    placeAnchors(s, { sea, tide, T0: 0 });
    s.ocean = { stage, tau: ENTRY_TAU[k], rate: 1, busy: 0, lay, queue: [], opening: entry.opening !== false };
    subEl(s);
    for (const step of stepsOf(s)) (step.ch <= k ? step.run(s, false) : s.ocean.queue.push(step));
    s.ocean.queue.sort((x, y) => x.at - y.at);
    return themeFor(stage, sea.portrait);
  }

  function update(s, dt, { drifting }) {
    const o = s.ocean;
    o.rate += ((drifting ? 1 : 0) - o.rate) * Math.min(1, dt * 0.9);
    o.tau += dt * o.rate;
    if (!drifting) return;
    while (o.queue.length && o.queue[0].at <= o.tau) {
      const step = o.queue.shift();
      step.run(s, true);
      o.busy = Math.max(o.busy, o.tau + Math.min(step.dur, 5));
      if (STAGES.indexOf(o.stage) < step.ch) { o.stage = STAGES[step.ch]; s.setTheme(themeFor(o.stage, s.kelp.sea.portrait)); }
    }
  }

  NoteScenes.registerScene({
    id: "kelp", variants: ["kelp"], stages: STAGES,
    fixedPoints: ["the surface line and light shafts at the top", "the reef and near kelp at the right edge", "the near kelp canopy at the left edge", "the sand floor"],
    life: "Kelp sways, schools turn, a turtle, jellyfish, a crab and bubbles live on their own paths; a whale crosses the deep.",
    settle: 90,
    open, update,
    state(s) {
      const o = s.ocean;
      return { variant: "kelp", stage: o.stage, tags: ["ocean", "water"], calm: o.tau >= o.busy && o.rate > 0.9, handover: { scrollSpeed: 0, phase: s.t, landscape: null } };
    },
    exits() { return ["T1", "T3"]; },
  });

  const FLOOD = 76;

  function scenesOf(scene) {
    const nested = scene.module.nestedScenes?.(scene) ?? (scene.lib?.view ? [scene.lib.view] : []);
    return [scene, ...nested];
  }

  NoteScenes.registerTransition({
    id: "T2",
    accepts: (from, to) => to.id === "kelp" && to.stage === "forest" && from.id !== "kelp" && (from.tags.includes("floodable") || from.id === "coast" || (from.id === "station" && from.variant === "river" && from.tags.includes("river"))),
    create({ from, to, helpers }) {
      const K = to.kelp, sea = K.sea, tide = K.tide, ctl = { u: 0 }, t0 = to.t;
      const yOf = u => lerp(sea.H * 1.05, sea.ys, 0.72 * clamp01(u / FLOOD) + 0.28 * ease(clamp01(u / FLOOD)));
      const tOf = y => { let lo = 0, hi = FLOOD; for (let i = 0; i < 22; i++) { const m = (lo + hi) / 2; if (yOf(m) > y) lo = m; else hi = m; } return hi; };
      tide.rises = true; tide.level = () => yOf(ctl.u); tide.phase = t0;
      const saved = to.els.map(e => [e, e.born, e.trace, e.fadeIn]);
      for (const e of to.els) {
        if (e.flood) {
          const { yb, yt, trace } = e.flood, b = Math.max(2, tOf(Math.min(yb, sea.H)) - 0.6), end = tOf(Math.max(yt, sea.ys));
          e.born = t0 + b; e.trace = clamp(end - b + 3, trace * 0.55, 95);
        } else if (e.type === "light") { e.born = t0 + FLOOD - 26; e.fadeIn = 20; }
        else if (e.type === "motes") { e.born = t0 + FLOOD - 40; e.fadeIn = 10; }
      }
      for (const sc of scenesOf(from)) {
        sc.theme = { ...sc.theme, events: {} };
        sink(sc, { tide, sea, retireAt: sc.t + FLOOD - 12 });
      }
      const below = (ctx) => {
        const pts = [], step = Math.max(14, sea.F * 0.014);
        for (let x = -20; x < sea.W + 40; x += step) pts.push([x, tide.at(x, to.t) - 2.5]);
        ctx.moveTo(-20, sea.H + 40);
        for (const [x, y] of pts) ctx.lineTo(x, y);
        ctx.lineTo(sea.W + 40, sea.H + 40);
        ctx.closePath();
      };
      const duration = Math.max(FLOOD + 2, ...to.els.filter(e => e.life === Infinity).map(e => e.born - t0 + Math.max(e.trace ?? 0, e.fadeIn ?? 0)));
      function settleTide() {
        if (!tide.rises) return;
        tide.rises = false; tide.endAt = to.t; tide.phase = to.t;
      }
      return {
        duration,
        update(dt) { ctl.u += dt; tide.phase = to.t; if (ctl.u >= FLOOD) settleTide(); },
        render(ctx, p) {
          if (p >= 1) return helpers.paint(to, ctx);
          if (ctl.u < FLOOD + 1) helpers.paint(from, ctx);
          helpers.paint(to, ctx, ctl.u < FLOOD ? { clip: below } : {});
        },
        finish() {
          if (ctl.u < FLOOD) for (const [e, b, tr, fi] of saved) { e.born = b; e.trace = tr; e.fadeIn = fi; }
          settleTide();
        },
      };
    },
  });

  const WATER_BODY = /^(surface|light|sand|motes)$/;
  const FLIP = 7;

  function bboxOf(e, scene) {
    try {
      const f = e.frame(Math.max(0, scene.t - e.born), false);
      if (!f || !f.parts) return null;
      const map = mapper(f);
      let x0 = 1e9, x1 = -1e9, y0 = 1e9, y1 = -1e9;
      for (const c of f.parts) for (const q of c.pts) { const [x, y] = map(q[0], q[1]); if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
      return x1 < x0 ? null : [x0, y0, x1, y1];
    } catch (error) { return null; }
  }
  const overlaps = (a, b, pad) => a[0] - pad < b[2] && a[2] + pad > b[0] && a[1] - pad < b[3] && a[3] + pad > b[1];

  function lattice(g, r) {
    const W = g.W, H = g.H, C = g.portrait ? 2 : 5, R = 5, rowsAt = [0, 0.2, 0.42, 0.7, 0.85, 1], F = g.F, edge = 24;
    const V = Array.from({ length: C + 1 }, (_, i) => Array.from({ length: R + 1 }, (_, j) => {
      const x = i === 0 ? -edge : i === C ? W + edge : (W * i) / C + (r() - 0.5) * 0.46 * (W / C);
      const y = j === 0 ? -edge : j === R ? H + edge : H * rowsAt[j] + (r() - 0.5) * 0.07 * H;
      return [x, y];
    }));
    const line = (P, Q) => Array.from({ length: 7 }, (_, k) => {
      const u = k / 6, w = Math.sin(Math.PI * u) * (r() - 0.5) * 0.05 * F, dx = Q[0] - P[0], dy = Q[1] - P[1], d = Math.hypot(dx, dy) || 1;
      return [P[0] + dx * u - (dy / d) * w, P[1] + dy * u + (dx / d) * w];
    });
    const hE = Array.from({ length: C }, (_, i) => Array.from({ length: R + 1 }, (_, j) => line(V[i][j], V[i + 1][j])));
    const vE = Array.from({ length: C + 1 }, (_, i) => Array.from({ length: R }, (_, j) => line(V[i][j], V[i][j + 1])));
    const cells = [], at = (i, j) => j * C + i;
    for (let j = 0; j < R; j++) for (let i = 0; i < C; i++) {
      const poly = [...hE[i][j], ...vE[i + 1][j].slice(1), ...hE[i][j + 1].slice().reverse().slice(1), ...vE[i][j].slice().reverse().slice(1)];
      const xs = poly.map(q => q[0]), ys = poly.map(q => q[1]);
      cells.push({ i, j, poly, box: [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)], nb: [], t: Infinity });
    }
    const edges = [];
    for (let j = 0; j < R; j++) for (let i = 0; i < C; i++) {
      if (i > 0) { edges.push({ a: at(i - 1, j), b: at(i, j), pts: vE[i][j] }); cells[at(i - 1, j)].nb.push(at(i, j)); cells[at(i, j)].nb.push(at(i - 1, j)); }
      if (j > 0) { edges.push({ a: at(i, j - 1), b: at(i, j), pts: hE[i][j] }); cells[at(i, j - 1)].nb.push(at(i, j)); cells[at(i, j)].nb.push(at(i, j - 1)); }
    }
    return { cells, edges };
  }

  function scatter(items, r) {
    const left = items.slice(), out = [];
    while (left.length) {
      let best = 0, bestD = -1;
      left.forEach((it, i) => {
        let d = 1e9;
        for (const q of out.slice(-3)) d = Math.min(d, Math.hypot(it.c[0] - q.c[0], it.c[1] - q.c[1]));
        d += r() * 200;
        if (d > bestD) { bestD = d; best = i; }
      });
      out.push(left.splice(best, 1)[0]);
    }
    return out;
  }

  function layerOf(scene) {
    const c = document.createElement("canvas");
    c.width = scene.canvas.width; c.height = scene.canvas.height;
    return c;
  }
  function tracePoly(ctx, poly) {
    ctx.beginPath();
    poly.forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
    ctx.closePath();
  }

  NoteScenes.registerTransition({
    id: "T3",
    accepts: (from, to) => from.id === "kelp" && to.id === "station" && to.variant === "rail",
    create({ from, to, seed }) {
      const r = mulberry(seed ^ 0x3a3a), rnd = (a, b) => a + (b - a) * r(), g = from.g, W = g.W, H = g.H, F = g.F;
      for (const sc of scenesOf(to)) sc.els = sc.els.filter(e => e.endAt == null && sc.t < sc.endAt(e));
      const saved = to.els.map(e => [e, e.born, e.trace, e.fadeIn]);
      const { cells, edges } = lattice(g, r);
      const outs = from.els.filter(e => e.endAt == null && from.t < from.endAt(e) && !WATER_BODY.test(e.type)).map(e => ({ e, box: bboxOf(e, from), life: Number.isFinite(e.life) && e.life <= 200 }));
      const ins = to.els.map(e => {
        const box = bboxOf(e, to), wide = !box || e.type === "rails" || box[2] - box[0] > 0.6 * W || /^(horizon|ground|snow|track2)$/.test(e.type);
        return { e, box, wide, life: Number.isFinite(e.life) && e.life <= 200, c: box ? [(box[0] + box[2]) / 2, (box[1] + box[3]) / 2] : [W / 2, H / 2] };
      });
      const rails = ins.find(i => i.e.type === "rails")?.box, near = rails ? [rails[0] + rails[2], rails[1] + rails[3]].map(v => v / 2) : [W / 2, 0.8 * H];
      const reserved = cells.filter(c => c.box[0] < near[0] + 0.12 * W && c.box[2] > near[0] - 0.12 * W && (c.box[1] + c.box[3]) / 2 > (rails ? lerp(rails[1], rails[3], 0.35) : 0.6 * H));
      const free = cells.length - reserved.length, gap = clamp(48 / free, 2.2, 4.6), pad = 0.05 * F;
      let cursor = 4;
      const flip = c => { if (c.t < Infinity || reserved.includes(c)) return c.t; cursor += gap * rnd(0.8, 1.2); c.t = cursor; return c.t; };
      const place = (e, at, cap) => {
        e.born = to.t + at; e.trace = e.trace > 0 ? clamp(e.trace * 0.8, 5, cap) : 0;
        if (!e.trace) e.fadeIn = Math.max(e.fadeIn ?? 0, 3);
      };
      const sites = scatter(ins.filter(i => !i.wide && !i.life && i.box), r);
      sites.forEach(it => {
        const need = cells.filter(c => overlaps(c.box, it.box, pad)), first = cursor;
        for (const c of need) flip(c);
        const ready = Math.max(0, ...need.map(c => (reserved.includes(c) ? 0 : c.t))) + FLIP + 0.5;
        for (const o of outs) if (!o.life && o.box && !o.gone && overlaps(o.box, it.box, pad)) { o.gone = true; o.end = Math.max(0.5, first - 1) + 6.5; from.retire(o.e, from.t + Math.max(0.5, first - 1), 6.5, "fade"); }
        place(it.e, Math.max(ready, first + 3), 16);
        cursor += gap * 0.4;
      });
      for (const c of cells.filter(c => c.t === Infinity && !reserved.includes(c)).sort((a, b) => b.nb.filter(n => cells[n].t < Infinity).length - a.nb.filter(n => cells[n].t < Infinity).length || r() - 0.5)) flip(c);
      reserved.forEach((c, k) => { c.t = cursor + 4 + k * gap * 0.6 + rnd(0, 1.5); });
      const lastFlip = Math.max(...cells.map(c => c.t)), lastFree = Math.max(...cells.filter(c => !reserved.includes(c)).map(c => c.t));
      for (const o of outs) {
        if (o.gone) continue;
        const span = Math.max(10, lastFree - 3);
        const at = o.life ? rnd(1, 0.38 * (lastFlip + 20)) : 3 + span * Math.pow(r(), 0.7), dur = o.life ? rnd(4, 7) : rnd(7, 10);
        from.retire(o.e, from.t + at, dur, "fade"); o.end = at + dur;
      }
      for (const o of outs) o.end ??= (o.life ? 0 : o.fixed ?? lastFree);
      const D = Math.round(lastFlip + FLIP + 16);
      for (const it of ins) {
        const e = it.e;
        if (e.type === "rails") place(e, lastFlip + FLIP * 0.8, 14);
        else if (it.life) place(e, rnd(0.3 * D, D - 24), 16);
        else if (it.wide) place(e, rnd(0, 3), 12);
      }
      for (const sc of scenesOf(to)) for (const k of Object.keys(sc.theme?.events ?? {})) sc.next[k] = sc.t + D * 0.55 + rnd(0, 0.25 * D);
      for (const sc of scenesOf(from)) sc.theme = { ...sc.theme, events: {} };
      const duration = Math.max(D, ...to.els.filter(e => e.life === Infinity).map(e => e.born - to.t + Math.max(e.trace ?? 0, e.fadeIn ?? 0)));
      const layerA = layerOf(from), layerB = layerOf(to), mask = layerOf(to);
      let elapsed = 0;
      return {
        duration,
        update(dt) { elapsed += dt; },
        render(ctx, p) {
          if (p >= 1) return NoteScenes.helpers.paint(to, ctx);
          const u = elapsed, a = cells.map(c => ease(clamp01((u - c.t) / FLIP))), dpr = from.dpr ?? 1;
          from.render(); to.render();
          const ca = layerA.getContext("2d"), cb = layerB.getContext("2d"), cm = mask.getContext("2d");
          ca.setTransform(1, 0, 0, 1, 0, 0); ca.globalCompositeOperation = "source-over"; ca.clearRect(0, 0, layerA.width, layerA.height);
          ca.drawImage(from.canvas, 0, 0);
          ca.setTransform(dpr, 0, 0, dpr, 0, 0); ca.globalCompositeOperation = "destination-out"; ca.fillStyle = ca.strokeStyle = "#000"; ca.lineWidth = 3;
          let any = false;
          cells.forEach((c, k) => { if (a[k] > 0.002) { any = true; ca.globalAlpha = a[k]; tracePoly(ca, c.poly); ca.fill(); ca.stroke(); } });
          ca.globalAlpha = 1;
          ctx.save(); ctx.drawImage(layerA, 0, 0, W, H);
          if (any) {
            cm.setTransform(1, 0, 0, 1, 0, 0); cm.clearRect(0, 0, mask.width, mask.height);
            cm.setTransform(dpr, 0, 0, dpr, 0, 0); cm.fillStyle = cm.strokeStyle = "#fff"; cm.lineWidth = 3;
            cells.forEach((c, k) => { if (a[k] > 0.002) { cm.globalAlpha = a[k]; tracePoly(cm, c.poly); cm.fill(); cm.stroke(); } });
            cm.globalAlpha = 1;
            cb.setTransform(1, 0, 0, 1, 0, 0); cb.globalCompositeOperation = "source-over"; cb.clearRect(0, 0, layerB.width, layerB.height);
            cb.drawImage(to.canvas, 0, 0); cb.globalCompositeOperation = "destination-in"; cb.drawImage(mask, 0, 0);
            ctx.drawImage(layerB, 0, 0, W, H);
          }
          ctx.lineCap = "round"; ctx.lineJoin = "round"; ctx.lineWidth = g.lw * 1.15;
          for (const e of edges) {
            const d = Math.abs(a[e.a] - a[e.b]);
            if (d < 0.03) continue;
            ctx.strokeStyle = `rgba(${INK},${(ALPHA * 1.5 * d).toFixed(3)})`;
            ctx.beginPath();
            e.pts.forEach(([x, y], k) => (k ? ctx.lineTo(x, y + 0.002 * F * Math.sin(u * 0.9 + x * 0.01)) : ctx.moveTo(x, y)));
            ctx.stroke();
          }
          ctx.restore();
        },
        finish() { if (elapsed < D) for (const [e, b, tr, fi] of saved) { e.born = b; e.trace = tr; e.fadeIn = fi; } },
      };
    },
  });
})();
