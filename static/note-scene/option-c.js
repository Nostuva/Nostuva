(() => {
  const ZD = { farshore: 5200, massif: 5000, hills: 2600, fall: 2800, mist: 2300, cloud: 3500, shimmer: 9e4, reflect: 8.5e4 };
  const viaZ = g => (g.portrait ? 260 : 380);
  const cragZ = g => (g.portrait ? 50 : 60);
  const ease5 = p => p * p * p * (p * (6 * p - 15) + 10);

  function viaGeo(g) {
    const z = viaZ(g), k = g.ppm(z);
    return { z, k, cx: g.W / 2 - Math.min(0.32 * g.F, 0.2 * g.W), y0: g.yOnWater(z), deck: 25, xe: 150 };
  }

  function rough(pts, r, amp, step) {
    const out = [pts[0]];
    for (let i = 1; i < pts.length; i++) {
      const [ax, ay] = pts[i - 1], [bx, by] = pts[i], d = Math.hypot(bx - ax, by - ay) || 1, n = Math.max(1, Math.round(d / step));
      for (let j = 1; j < n; j++) {
        const t = j / n, o = (r() - 0.5) * amp;
        out.push([lerp(ax, bx, t) - ((by - ay) / d) * o, lerp(ay, by, t) + ((bx - ax) / d) * o]);
      }
      out.push([bx, by]);
    }
    return out;
  }

  function pine(x, y, h, w, n, r, detail) {
    const yy = i => y - h * (0.16 + (0.84 * i) / n), tips = Array.from({ length: n }, (_, i) => w * (1 - (0.74 * i) / n) * (0.88 + 0.24 * r()));
    const left = [], right = [];
    for (let i = 0; i < n; i++) {
      left.push([x - tips[i], yy(i)]);
      right.push([x + tips[i], yy(i)]);
      if (i < n - 1) {
        const nx = tips[i] * (0.28 + 0.12 * r()), ny = yy(i + 1) + (yy(i) - yy(i + 1)) * 0.1;
        left.push([x - nx, ny]);
        right.push([x + nx, ny]);
      }
    }
    const outline = [...left, [x + (r() - 0.5) * w * 0.1, y - h], ...right.reverse()];
    const parts = [{ pts: outline }, L([x, y], [x, yy(0)])];
    if (detail) {
      parts.push(fade(S([x - tips[0], yy(0)], [x, yy(0) + h * 0.035], [x + tips[0], yy(0)]), 0.6));
      for (let i = 0; i < n; i++) for (const sg of [-1, 1]) {
        const top = yy(i + 1), base = yy(i);
        parts.push(fade(S([x, top + (base - top) * 0.12], [x + sg * tips[i] * 0.5, base - (base - top) * 0.45], [x + sg * tips[i] * 0.95, base]), 0.5));
      }
    }
    return { parts, hull: outline };
  }

  function grassOf(spots, r) {
    const tufts = [];
    for (const [bx, by, n, s] of spots) for (let j = 0; j < n; j++) tufts.push({ bx: bx + j * 0.45 - n * 0.2, by, len: (5 + r() * 5) * s, lean: 0.15 + r() * 0.5, ph: r() * TAU });
    return t => tufts.map(b => {
      const sway = t == null ? 0 : Math.sin(t * 0.8 + b.ph * 0.3 + b.bx * 0.15) * 0.06 + Math.sin(t * 2.1 + b.ph) * 0.015;
      return S([b.bx, b.by], [b.bx + (b.lean + sway) * b.len * 0.3, b.by - b.len * 0.55], [b.bx + (b.lean + sway) * b.len, b.by - b.len * (1 - b.lean * 0.25)]);
    });
  }

  function lanesByDir(parts) {
    const a = [], b = [];
    parts.forEach((c, i) => (c.dir < 0 ? a : b).push(i));
    return [a, b];
  }

  function farshoreOf(g) {
    const r = mulberry(7), segs = [];
    for (const dir of [-1, 1]) {
      let x = g.W / 2;
      while (dir < 0 ? x > -10 : x < g.W + 10) {
        const len = (0.05 + r() * 0.16) * g.F, gap = (0.002 + r() * 0.005) * g.F, x2 = x + dir * len;
        segs.push({ pts: [[x, g.hY + (r() - 0.5) * 0.6], [lerp(x, x2, 0.5), g.hY + (r() - 0.5) * 0.8], [x2, g.hY + (r() - 0.5) * 0.6]], dir, core: 1 });
        x = x2 + dir * gap;
      }
    }
    return { parts: segs, tone: 0.8 };
  }

  function massifOf(g) {
    const { W, F, hY } = g, r = mulberry(88), px = W - Math.min(0.5 * F, 0.55 * W);
    const Lp = [[0, 0.36], [0.05, 0.325], [0.085, 0.335], [0.15, 0.285], [0.2, 0.295], [0.29, 0.225], [0.34, 0.235], [0.45, 0.175], [0.53, 0.18], [0.65, 0.12], [0.8, 0.092], [0.97, 0.068], [1.2, 0.045], [1.5, 0.028], [1.9, 0.012], [2.6, 0]];
    const Rp = [[0.06, 0.325], [0.1, 0.335], [0.18, 0.28], [0.25, 0.285], [0.33, 0.22], [0.42, 0.2], [0.55, 0.14], [0.75, 0.09], [1, 0.05]];
    const at = (d, h, s) => [px + s * d * F, hY - h * F];
    const raw = [...Lp.slice().reverse().map(([d, h]) => at(d, h, -1)), ...Rp.map(([d, h]) => at(d, h, 1))];
    const sil = rough(raw.map(([x, y]) => [x, hY - (hY - y) * 1.1]), r, 0.018 * F, 0.04 * F), parts = [{ pts: sil, core: 1 }];
    const snowY = hY - 0.215 * F;
    let xl = px, xr = px;
    while (xl > -F && yOn(sil, xl) < snowY) xl -= 3;
    while (xr < W + F && yOn(sil, xr) < snowY) xr += 3;
    const snow = [];
    for (let x = xl, i = 0; x <= xr; x += (0.014 + r() * 0.04) * F, i++) snow.push([x, snowY + (r() - 0.5) * (0.008 + 0.018 * r()) * F + Math.sin(x / (0.31 * F)) * 0.016 * F]);
    parts.push({ pts: snow, core: 1 });
    for (let i = 0; i < snow.length; i += 2) if (r() < 0.6) parts.push(fade(L([snow[i][0], snow[i][1]], [snow[i][0] + (r() - 0.5) * 0.01 * F, snow[i][1] + (0.02 + r() * 0.035) * F]), 0.55));
    for (let d = -0.55; d <= 0.5; d += 0.06 + r() * 0.04) {
      const x = px + d * F, y0 = yOn(sil, x) + 0.025 * F, y1 = Math.min(y0 + (0.06 + r() * 0.1) * F, hY - 0.03 * F), x1 = x + (r() - 0.5) * 0.035 * F;
      if (y1 - y0 > 0.02 * F) parts.push(fade(S([x, y0], [lerp(x, x1, 0.4) + (r() - 0.5) * 0.01 * F, (y0 + y1) / 2], [x1, y1]), 0.5 + r() * 0.3));
    }
    for (const d of [-0.16, -0.33, 0.2]) {
      const x = px + d * F, y0 = yOn(sil, x) + 0.012 * F, e = [x + (d < 0 ? -1 : 1) * 0.12 * F, hY - 0.035 * F];
      parts.push(fade(S([x, y0], [lerp(x, e[0], 0.5) + 0.01 * F, lerp(y0, e[1], 0.5)], e), 0.8));
    }
    for (const [dx, dy, w] of [[-0.05, 0.245, 0.09], [0.12, 0.2, 0.07], [-0.2, 0.19, 0.06]]) parts.push(fade(arc(px + dx * F, hY - dy * F, w * F, w * 0.25 * F, Math.PI, TAU, 14), 0.5));
    const hull = [[...sil, [sil.at(-1)[0], hY - 2], [sil[0][0], hY - 2]]];
    return { parts: slips(parts, 311, 0.0022 * F), hull, tone: 0.95, sil, px };
  }

  function hillsOf(g) {
    const { F, hY } = g, r = mulberry(91);
    const pts = [[-0.1, 0.2], [0.06, 0.215], [0.18, 0.2], [0.27, 0.21], [0.4, 0.155], [0.52, 0.145], [0.64, 0.098], [0.8, 0.082], [1, 0.048], [1.2, 0.03], [1.45, 0.006], [1.7, 0]].map(([x, h]) => [x * F, hY - h * F]);
    const sil = catmull(pts), parts = [{ pts: sil, core: 1 }];
    for (const [a, b, h] of [[0.02, 0.4, 0.13], [0.12, 0.62, 0.1], [0.45, 0.9, 0.055]]) parts.push(fade(S([a * F, hY - h * F], [lerp(a, b, 0.5) * F, hY - (h + 0.012) * F], [b * F, hY - (h - 0.01) * F]), 0.5));
    for (let i = 0; i < 9; i++) { const x = (0.05 + r() * 1.1) * F, y = yOn(sil, x) + 0.012 * F; parts.push(...tuftM(x, y + r() * 0.03 * F, 0.012 * F)); }
    const hull = [[...sil, [sil.at(-1)[0], hY - 2], [sil[0][0], hY - 2]]];
    return { parts: slips(parts, 191, 0.002 * F), hull, tone: 0.85 };
  }

  function viaductOf() {
    const N = 21, xe = 150, span = (2 * xe) / N, pierTop = 3.4, baseW = 5.2, spring = 13.5, oh = (span - pierTop) / 2, rise = oh * 0.92, deck = 25;
    const xp = j => (j - N / 2) * span, parts = [], holes = [];
    for (let j = 0; j <= N; j++) parts.push(L([xp(j) - pierTop / 2, -spring], [xp(j) - baseW / 2, 0]), L([xp(j) + pierTop / 2, -spring], [xp(j) + baseW / 2, 0]));
    for (let j = 0; j < N; j++) {
      const c = (xp(j) + xp(j + 1)) / 2, ow = span - baseW;
      parts.push(arc(c, -spring, oh, rise, Math.PI, TAU, 22), fade(arc(c, -spring, oh - 0.55, rise - 0.55, Math.PI, TAU, 22), 0.55));
      holes.push([[c + ow / 2, 0], ...Array.from({ length: 17 }, (_, i) => { const t = (Math.PI * i) / 16; return [c + oh * Math.cos(t), -spring - rise * Math.sin(t)]; }), [c - ow / 2, 0]]);
    }
    parts.push(L([-xe - 4, -deck], [xe + 4, -deck]), L([-xe - 4, -deck - 1.5], [xe + 4, -deck - 1.5]), fade(L([-xe - 4, -deck + 2.6], [xe + 4, -deck + 2.6]), 0.55));
    for (let x = -xe; x <= xe; x += span / 2) parts.push(fade(L([x, -deck], [x, -deck - 1.5]), 0.5));
    return { parts: slips(parts, 77, 0.3), hull: [[[-xe - 4, -deck - 1.5], [xe + 4, -deck - 1.5], [xe + 4, 0], [-xe - 4, 0]], ...holes], piers: Array.from({ length: N + 1 }, (_, j) => xp(j)) };
  }

  function headlandsOf(g) {
    const { k, cx, y0 } = viaGeo(g), r = mulberry(131);
    const leftTop = [[-760, -44], [-640, -50], [-520, -55], [-430, -52], [-340, -48], [-270, -45], [-215, -39], [-178, -33], [-156, -27.4]];
    const rightTop = [[156, -27.4], [188, -33], [232, -41], [292, -47], [352, -51], [422, -48], [486, -41], [548, -32], [610, -22], [664, -11], [708, -3], [740, 0]];
    const lt = catmull(leftTop), rt = catmull(rightTop), parts = [{ pts: lt }, { pts: rt }], hull = [[...lt, [-157, 0], [-760, 0]], [...rt, [740, 0], [157, 0]]];
    parts.push(fade(S([-156, -27.4], [-159, -14], [-157, 0]), 0.8), fade(S([156, -27.4], [159, -14], [157, 0]), 0.8));
    for (const [a, b] of [[-760, -158], [158, 740]]) for (let x = a; x < b; ) { const len = 20 + r() * 70; parts.push(fade(L([x, 0.2], [Math.min(b, x + len), 0.2]), 0.8)); x += len + 3 + r() * 8; }
    for (const [top, a, b] of [[lt, -740, -175], [rt, 170, 725]]) {
      for (let x = a + r() * 6; x < b; x += 6 + r() * r() * 46) {
        const h = 13 + r() * r() * 26 + 4, p = pine(x, yOn(top, x) + 0.8, h, h * (0.2 + 0.06 * r()), h > 26 ? 4 : 3, r, h > 26);
        parts.push(...p.parts); hull.push(p.hull);
      }
      for (let x = a + 8; x < b; x += 17 + r() * 18) {
        const h = 12 + r() * 9, by = yOn(top, x) + 7 + r() * 16, p = pine(x, Math.min(by, -1.5), h, h * 0.22, 3, r, false);
        parts.push(...p.parts); hull.push(p.hull);
      }
      for (let x = a; x < b; x += 24 + r() * 30) parts.push(...tuftM(x, 0.2, 2.4));
      for (let i = 0; i < 7; i++) { const x = lerp(a, b, r()), y = yOn(top, x) + 3; parts.push(fade(S([x, y], [x + 4, y + 7], [x + 2, y + 14 + r() * 8]), 0.45)); }
    }
    return { parts, hull, lt, rt, k, cx, y0 };
  }

  function waterfallOf(g, m) {
    const { F, hY } = g, d = Math.min(0.27 * F, m.px * 0.55), x = m.px - d, y0 = yOn(m.sil, x) + 0.03 * F, y1 = hY - 0.05 * F;
    const line = o => S([x + o, y0], [x + o + 0.004 * F, lerp(y0, y1, 0.35)], [x + o - 0.002 * F, lerp(y0, y1, 0.7)], [x + o + 0.003 * F, y1]);
    const still = slips([line(0), fade(line(0.0035 * F), 0.7), L([x - 0.012 * F, y0], [x + 0.016 * F, y0]), fade(S([x - 0.05 * F, y0 - 0.05 * F], [x - 0.02 * F, y0 - 0.02 * F], [x, y0]), 0.6)], 52, 0.002 * F);
    const live = age => {
      const out = [];
      for (let i = 0; i < 9; i++) {
        const s = frac(age * 0.3 + i / 9), y = lerp(y0, y1, s);
        out.push({ pts: [[x + 0.0017 * F, y], [x + 0.002 * F, y + 0.022 * F]], a: 0.75 * Math.sin(Math.PI * s) });
      }
      return [...still, ...out];
    };
    return { still, live, x, y0, y1 };
  }

  function cragOf(g) {
    const r = mulberry(171), k = g.ppm(cragZ(g)), ox = g.W + (g.portrait ? 8 : -1) * k, oy = g.yOnWater(cragZ(g));
    const top = [[-27, 0], [-25.5, -2.2], [-23, -4.3], [-21, -5.4], [-18.5, -5.5], [-16.5, -7.2], [-14.2, -8.4], [-11.8, -8.5], [-10, -11], [-8, -12.2], [-5.5, -12.3], [-4, -15], [-1.5, -16.2], [1.5, -16.8], [4, -17.6], [7, -18]];
    const sil = rough(top, r, 0.5, 1.6), parts = [{ pts: sil }];
    for (const [a, b, h] of [[-24, -9, 2.6], [-20, -4, 5.4], [-15, 3, 9], [-8, 5, 13]]) parts.push(fade(S([a, -h], [lerp(a, b, 0.5), -h - 0.5], [b, -h + 0.3]), 0.5));
    for (let i = 0; i < 9; i++) { const x = lerp(-24, 5, r()), y = yOn(sil, x) + 0.6; parts.push(fade(L([x, y], [x + (r() - 0.5) * 0.8, y + 1.5 + r() * 2.5]), 0.55)); }
    for (const [x, rr] of [[-25, 1.6], [-22.5, 1.1], [-17, 0.9]]) parts.push(fade(arc(x, 0.1, rr, rr * 0.55, Math.PI, TAU, 12), 0.6));
    for (const x of [-19.4, -13, -6.8, -2.5, 2]) parts.push(...tuftM(x, yOn(sil, x) + 0.1, 0.9));
    const ledges = [-19.8, -13.1, -6.8], hull = [[...sil, [7, 0], [-27, 0]]];
    return { still: slips(parts, 183, 0.15), hull, sil, ledges, k, ox, oy };
  }

  function bankOf(g) {
    const r = mulberry(211), top = [[-3, -30], [2, -33.5], [8, -35.2], [14, -33.6], [20, -30.2], [26, -25.6], [32, -20.2], [38, -14.8], [44, -9.8], [50, -5.8], [56, -3], [62, -1.2], [68, -0.3]];
    const tp = catmull(top), parts = [{ pts: tp }], hull = [[...tp, [68, 3], [-3, 3]]];
    for (const [x, h] of [[1, 46], [20, 32], [33, 22], [43, 14]]) { const p = pine(x, yOn(tp, x) + 0.8, h, h * 0.23, 6, r, true); parts.push(...p.parts); hull.push(p.hull); }
    for (const [x, rr] of [[36, 2.4], [46, 2], [55, 1.6], [62, 1.2]]) parts.push(fade(arc(x, yOn(tp, x) + 0.3, rr, rr * 0.5, Math.PI, TAU, 12), 0.5));
    for (const [a, b, h] of [[3, 30, -22], [6, 36, -16], [14, 46, -9]]) parts.push(fade(S([a, h], [lerp(a, b, 0.5), h + 1.5], [b, h + 5 + (a + b) * 0.05]), 0.4));
    const blades = grassOf([[15, yOn(tp, 15) + 0.6, 7, 0.55], [24, yOn(tp, 24) + 0.6, 6, 0.5], [34, yOn(tp, 34) + 0.6, 6, 0.5], [41, yOn(tp, 41) + 0.6, 5, 0.45], [48, yOn(tp, 48) + 0.6, 5, 0.4], [57, yOn(tp, 57) + 0.6, 4, 0.35]], r);
    const still = slips(parts, 402, 0.3), tracing = [...still, ...blades(null)];
    return { tracing, live: t => [...still, ...blades(t)], hull };
  }

  function shimmerFrame(g) {
    const marks = swellMarks(g, 29);
    return age => {
      const parts = [];
      for (const m of marks) {
        const x = ((m.x + m.drift * age) % (g.W + 80)) - 40, b = 0.5 + 0.5 * Math.sin(age * m.w + m.ph), l = m.len;
        if (b < 0.08) continue;
        const pts = m.near ? [[x - l / 2, m.y], [x - l / 4, m.y - l * 0.07], [x, m.y], [x + l / 4, m.y + l * 0.05], [x + l / 2, m.y]] : [[x - l / 2, m.y], [x, m.y + l * 0.04], [x + l / 2, m.y]];
        parts.push({ pts: m.near ? catmull(pts) : pts, a: b * toneOf(m.z) * 0.8 });
      }
      return { parts, x: 0, y: 0, k: 1, tone: 1 };
    };
  }

  function reflectFrame(g, H, V) {
    const r = mulberry(61), marks = [], cap = 0.14 * g.F;
    for (const top of [H.lt, H.rt]) for (let lx = top[0][0]; lx <= top.at(-1)[0]; lx += 9 + r() * 14) {
      const x = H.cx + lx * H.k;
      if (x < -60 || x > g.W + 60) continue;
      const depth = Math.min(-yOn(top, lx) * H.k * 0.8, cap);
      for (let i = 0; i < 2; i++) marks.push({ x, y: H.y0 + 3 + r() * depth, len: (0.012 + r() * 0.03) * g.F, ph: r() * TAU, w: 0.25 + r() * 0.35, fall: 1 - depth / (cap * 1.4) });
    }
    for (const p of V.piers) for (let i = 0; i < 3; i++) marks.push({ x: H.cx + p * H.k, y: H.y0 + 4 + i * 0.012 * g.F, len: 0.014 * g.F * (1 - i * 0.2), ph: r() * TAU, w: 0.3 + r() * 0.3, fall: 0.8 });
    for (let j = 0; j < V.piers.length - 1; j++) {
      const c = (V.piers[j] + V.piers[j + 1]) / 2, w = 0.8 * 10.9 * H.k;
      for (const [d, q] of [[13.5, 1], [19, 0.55]]) marks.push({ x: H.cx + c * H.k, y: H.y0 + d * H.k * 0.9, len: w * q, ph: r() * TAU, w: 0.25 + r() * 0.3, fall: 0.7 });
    }
    return age => ({
      parts: marks.map(m => {
        const x = m.x + 5 * Math.sin(age * 0.2 + m.ph) + age * 1.2 * (g.F / 1440), b = 0.5 + 0.5 * Math.sin(age * m.w + m.ph);
        return { pts: [[x - m.len / 2, m.y], [x, m.y + 0.6], [x + m.len / 2, m.y]], a: b * m.fall * 0.8 };
      }),
      x: 0, y: 0, k: 1, tone: 0.9,
    });
  }

  function mistFrame(g) {
    const r = mulberry(47), n = g.portrait ? 4 : 8;
    const wisps = Array.from({ length: n }, () => ({ x: r() * g.W, y: g.hY - (0.01 + r() * 0.12) * g.F, len: (0.2 + r() * 0.3) * g.F, ph: r() * TAU, sp: 0.6 + r() * 0.8 }));
    return age => ({
      parts: wisps.map(w => {
        const x = ((w.x + 2.6 * (g.F / 1440) * w.sp * age) % (g.W + w.len * 2)) - w.len, s = Math.sin(age * 0.2 + w.ph) * 0.004 * g.F;
        return { ...S([x, w.y], [x + w.len * 0.3, w.y - s], [x + w.len * 0.65, w.y + s], [x + w.len, w.y]), a: 0.35 + 0.25 * Math.sin(age * 0.15 + w.ph) };
      }),
      x: 0, y: 0, k: 1, tone: 0.7,
    });
  }

  function anchorSet(s) {
    const g = s.g, V = viaductOf(), Vg = viaGeo(g), H = headlandsOf(g), M = massifOf(g), Hi = hillsOf(g), F = farshoreOf(g), Fa = waterfallOf(g, M), C = cragOf(g), B = bankOf(g);
    const lanesF = lanesByDir(F.parts);
    const set = {
      farshore: { z: ZD.farshore, abs: { ...F, lanes: lanesF } },
      massif: { z: ZD.massif, abs: M },
      hills: { z: ZD.hills, abs: Hi },
      headlands: { z: Vg.z + 2, frame: () => ({ parts: H.parts, x: Vg.cx, y: Vg.y0, k: Vg.k, hull: H.hull, tone: 0.9 }) },
      viaduct: { z: Vg.z, frame: () => ({ parts: V.parts, x: Vg.cx, y: Vg.y0, k: Vg.k, hull: V.hull, tone: 0.95 }) },
      fall: { z: ZD.fall, frame: (age, tr) => ({ parts: tr ? Fa.still : Fa.live(age), x: 0, y: 0, k: 1, tone: 0.8 }) },
      crag: { z: cragZ(g), frame: () => ({ parts: C.still, x: C.ox, y: C.oy, k: C.k, hull: C.hull, tone: 1 }) },
      bank: { z: 60, frame: (age, tr) => ({ parts: tr ? B.tracing : B.live(age), x: 0, y: g.H, k: g.u, hull: B.hull, tone: 1 }) },
      shimmer: { z: ZD.shimmer, frame: shimmerFrame(g), ambient: 1 },
      reflect: { z: ZD.reflect, frame: reflectFrame(g, H, V), ambient: 1 },
      mist: { z: ZD.mist, frame: mistFrame(g), ambient: 1 },
    };
    for (const [type, d] of Object.entries(set)) {
      d.type = type;
      if (d.abs) d.frame = (d.abs.lanes ? () => ({ parts: d.abs.parts, lanes: d.abs.lanes, x: 0, y: 0, k: 1, tone: d.abs.tone }) : () => ({ parts: d.abs.parts, x: 0, y: 0, k: 1, hull: d.abs.hull, tone: d.abs.tone }));
    }
    s.vz = { via: Vg, crag: C, cragEl: null, viaEl: null };
    return set;
  }

  const OPEN = {
    farshore: [0.3, 7, 2], massif: [3, 26, 4], hills: [7, 18, 3], headlands: [12, 22, 4], viaduct: [16, 26, 5], fall: [24, 10, 2], crag: [24, 20, 4], bank: [30, 24, 5],
    shimmer: [4, 0, 0, 9], reflect: [16, 0, 0, 10], mist: [34, 0, 0, 12],
  };
  const TRANS = {
    headlands: [24, 22, 4], viaduct: [26, 26, 5], fall: [28, 10, 2], crag: [30, 20, 4], bank: [34, 24, 5],
    shimmer: [22, 0, 0, 10], reflect: [36, 0, 0, 10], mist: [40, 0, 0, 12],
  };
  const CORE = { farshore: [0.5, 9.5, 2], massif: [0.5, 9.5, 2], hills: [0.5, 9.5, 2] };
  const REST = { massif: [15, 15, 4], hills: [16, 12, 3] };

  function place(s, d, t, T0 = 0, wrap = null) {
    const [born, trace, pens, fadeIn] = t, el = { type: d.type, z: d.z, born: T0 + born, trace, pens, frame: d.frame };
    if (fadeIn) el.fadeIn = fadeIn;
    if (wrap) wrap(el);
    return s.add(el);
  }

  function splitBand(parts, y0, y1) {
    const inside = [], outside = [], inBand = y => y >= y0 && y <= y1;
    for (const c of parts) {
      if (!c.core) { outside.push(c); continue; }
      const pieces = [];
      let cur = null;
      for (let i = 1; i < c.pts.length; i++) {
        const a = c.pts[i - 1], b = c.pts[i], ts = [0, 1];
        for (const y of [y0, y1]) { const t = (y - a[1]) / (b[1] - a[1]); if (t > 0 && t < 1) ts.push(t); }
        ts.sort((p, q) => p - q);
        for (let j = 1; j < ts.length; j++) {
          const p = [lerp(a[0], b[0], ts[j - 1]), lerp(a[1], b[1], ts[j - 1])], q = [lerp(a[0], b[0], ts[j]), lerp(a[1], b[1], ts[j])], st = inBand((p[1] + q[1]) / 2);
          if (!cur || cur.st !== st) { cur = { st, pts: [p] }; pieces.push(cur); }
          cur.pts.push(q);
        }
      }
      for (const p of pieces) if (p.pts.length > 1) (p.st ? inside : outside).push({ ...c, pts: p.pts, core: p.st ? 1 : 0 });
    }
    return { inside, outside };
  }

  function cameraOf(s, T0) {
    const g = s.g, u = g.u, P = { x: 36 * u, y: g.H - 22.75 * u }, sig0 = (6.4 * u) / g.W, bandH = (1.5 * u) / sig0;
    const cy = Math.max(g.hY - 0.17 * g.F, g.hY + 6 - bandH / 2), C = { x: g.W / 2, y: cy }, t1 = T0 + 10, t2 = T0 + 24;
    const at = t => {
      const e = ease5(clamp01((t - t1) / (t2 - t1)));
      return { e, V: Math.pow(sig0, 1 - e), Z: Math.pow(sig0, -e), sx: (C.x - P.x) * e, sy: (C.y - P.y) * e };
    };
    return { P, C, sig0, at, band: [cy - bandH / 2, cy + bandH / 2] };
  }

  function wrapLibrary(s, el, cam, T0) {
    const f0 = el.frame, { P } = cam, isTable = el.type === "table";
    el.frame = (age, tracing) => {
      const f = f0(age, tracing);
      if (!f) return f;
      const c = cam.at(s.t);
      let parts = f.parts;
      if (isTable) {
        const fadeOut = 1 - clamp01((s.t - T0) / 5);
        parts = parts.map(p => (p.a === 0.35 && p.pts[0][0] > 33 ? { ...p, a: 0.35 * fadeOut } : p));
      }
      return { ...f, parts, x: P.x + c.Z * (f.x - P.x) + c.sx, y: P.y + c.Z * (f.y - P.y) + c.sy, k: f.k * c.Z, hull: c.e > 0.3 ? null : f.hull };
    };
  }

  function wrapValley(s, el, cam) {
    const f0 = el.frame, { P, C } = cam;
    el.frame = (age, tracing) => {
      const f = f0(age, tracing), c = cam.at(s.t);
      if (!f || c.e >= 1) return f;
      return { ...f, x: P.x + c.V * (f.x - C.x) + c.sx, y: P.y + c.V * (f.y - C.y) + c.sy, k: f.k * c.V };
    };
  }

  function followWindow(s, cam) {
    const base = s.windowGeom;
    if (!base) return;
    const { P } = cam;
    s.windowGeom = Object.create(base, {
      opening: { get: () => { const c = cam.at(s.t); return base.opening.map(([x, y]) => [P.x + c.Z * (x - P.x) + c.sx, P.y + c.Z * (y - P.y) + c.sy]); } },
    });
  }

  function sketchWater(g, cam) {
    const r = mulberry(33), parts = [];
    for (let i = 0; i < 7; i++) {
      const y = g.hY + (0.02 + 0.026 * i) * g.F, len = (0.25 + r() * 0.35) * g.W, x = lerp(0.1 * g.W, 0.9 * g.W - len, r());
      parts.push({ pts: [[x, y], [x + len / 2, y + 1], [x + len, y]], core: 1, a: 0.7 });
    }
    return splitBand(parts, cam.band[0], cam.band[1]).inside;
  }

  function transition(s, T0) {
    const g = s.g, cam = cameraOf(s, T0), set = anchorSet(s);
    for (const e of s.els.slice()) {
      wrapLibrary(s, e, cam, T0);
      s.retire(e, T0 + (e.type === "table" ? 17 : 12.5), 6);
    }
    followWindow(s, cam);
    s.skyBox = null;
    const wrap = el => wrapValley(s, el, cam);
    for (const key of ["farshore", "massif", "hills"]) {
      const d = set[key], { inside, outside } = splitBand(d.abs.parts, cam.band[0], cam.band[1]), order = ["farshore", "massif", "hills"].indexOf(key);
      const lanes = key === "farshore" ? lanesByDir(inside) : undefined;
      const [born, trace, pens] = CORE[key], zPre = 2.43 - order * 0.01, switchAt = T0 + 15;
      const core = s.add({ type: key, z: d.z, zAt: () => (s.t < switchAt ? zPre : d.z), born: T0 + born, trace, pens, frame: () => ({ parts: inside, lanes, x: 0, y: 0, k: 1, hull: d.abs.hull, tone: d.abs.tone }) });
      wrap(core);
      if (outside.length && REST[key]) {
        const [rb, rt, rp] = REST[key];
        wrap(s.add({ type: key, z: d.z, born: T0 + rb, trace: rt, pens: rp, frame: () => ({ parts: outside, x: 0, y: 0, k: 1, tone: d.abs.tone }) }));
      }
    }
    const sw = sketchWater(g, cam);
    if (sw.length) {
      const el = s.add({ type: "sketchwater", z: 2.3, born: T0 + 1, trace: 8, pens: 1, frame: () => ({ parts: sw, x: 0, y: 0, k: 1, tone: 0.7 }) });
      wrap(el);
      s.retire(el, T0 + 19, 5);
    }
    for (const [key, t] of Object.entries(TRANS)) {
      const el = place(s, set[key], t, T0, wrap);
      if (key === "crag") s.vz.cragEl = el;
      if (key === "viaduct") s.vz.viaEl = el;
    }
    return { at: T0 + 26, after: theme(AFTER) };
  }

  function open(s) {
    const set = anchorSet(s);
    for (const [key, t] of Object.entries(OPEN)) {
      const el = place(s, set[key], t);
      if (key === "crag") s.vz.cragEl = el;
      if (key === "viaduct") s.vz.viaEl = el;
    }
    return theme(FIRST);
  }

  function eagleParts(f) {
    const out = [];
    for (const sg of [-1, 1]) {
      const m = ([x, y]) => [x * sg, y];
      out.push({ pts: catmull([[0.09, -0.04], [0.38, -0.15 + f], [0.78, -0.11 + f * 1.6], [1.06, -0.01 + f * 2.2]].map(m)) });
      out.push({ pts: catmull([[1.06, -0.01 + f * 2.2], [0.88, 0.12 + f * 1.6], [0.5, 0.15 + f * 0.7], [0.12, 0.16]].map(m)) });
      for (const [a, b] of [[[0.93, 0.05], [1.12, 0.13]], [[0.86, 0.1], [1.03, 0.2]], [[0.78, 0.13], [0.93, 0.24]], [[0.68, 0.145], [0.8, 0.26]]]) out.push(fade({ pts: [m([a[0], a[1] + f * 1.8]), m([b[0], b[1] + f * 1.8])] }, 0.8));
    }
    out.push(ell(0, 0.08, 0.085, 0.3, 16), ell(0, -0.27, 0.06, 0.07, 10), L([0, -0.3], [0.04, -0.26]));
    out.push(L([-0.08, 0.36], [-0.15, 0.68]), L([0, 0.38], [0, 0.72]), L([0.08, 0.36], [0.15, 0.68]), S([-0.15, 0.68], [0, 0.74], [0.15, 0.68]));
    return out;
  }

  function spawnEagle(s) {
    const g = s.g, r = s.rand, z0 = 520, R = 70, T = 28 + r() * 8, ph = r() * TAU, cx0 = g.W * (g.portrait ? 0.5 : 0.24), alt = g.camH + 0.27 * z0;
    const off = 2.5 * R * g.ppm(z0) + 0.35 * g.W, zOf = age => z0 + R * Math.sin((age / T) * TAU + ph);
    return {
      type: "eagle", z: z0, zAt: zOf, life: 110 + r() * 50, endDur: 8, fadeIn: 2,
      frame(age) {
        const a = (age / T) * TAU + ph, z = zOf(age), k = s.fit(g.ppm(z), 2.1, 22);
        const x = cx0 + 1.4 * (g.F / 1440) * age - off * (1 - ease(clamp01(age / 20))) + R * Math.cos(a) * g.ppm(z);
        return { parts: eagleParts(0.03 * Math.sin(age * 0.8 + ph)), x, y: g.yAt(z, alt + 3 * Math.sin(age * 0.4 + ph)), k, rot: 0.28 * Math.cos(a) };
      },
    };
  }

  function spawnCloudV(s) {
    const g = s.g, r = s.rand, w = g.portrait ? (0.25 + r() * 0.18) * g.W : (0.07 + r() * 0.07) * Math.min(g.W, 2.2 * g.F);
    const { parts, hull } = cloudShape(r, w), others = s.els.filter(e => e.type === "cloud").map(e => e.cx);
    let x0 = lerp(-w * 0.3, g.W - w * 0.7, r());
    for (let i = 0; i < 6 && others.some(o => Math.abs(o - x0) < w); i++) x0 = lerp(-w * 0.3, g.W - w * 0.7, r());
    const y = g.hY - (0.1 + r() * 0.1) * g.F + w * 0.1, drift = (2.4 * g.F) / 1440;
    return { type: "cloud", z: ZD.cloud + y * 0.001, cx: x0, trace: 9, pens: 2, life: 150 + r() * 120, endDur: 12, frame: age => ({ parts, x: x0 + drift * age, y, k: 1, hull, tone: 0.72 }) };
  }

  const CANOE = (() => {
    const hull = [[-2.4, -0.28], [2.4, -0.32], [1.6, 0.1], [-1.6, 0.1]];
    const still = slips([S([-2.4, -0.28], [-1.2, -0.1], [0, -0.06], [1.2, -0.1], [2.4, -0.32]), S([-2.4, -0.28], [-1.6, 0.1], [0, 0.18], [1.6, 0.1], [2.4, -0.32]), fade(S([-2.2, -0.2], [0, -0.02], [2.1, -0.24]), 0.6),
      S([0.3, -0.1], [0.22, -0.55], [0.26, -0.95]), ell(0.26, -1.15, 0.15, 0.17, 10), S([0.26, -1.0], [0.4, -0.85], [0.55, -0.75])], 91, 0.04);
    return { still, hull: [hull, [[0.05, -0.1], [0.08, -1.0], [0.45, -1.0], [0.5, -0.1]]] };
  })();

  function spawnCanoe(s) {
    const g = s.g, r = s.rand, z = lerp(22, 48, r()), k = s.fit(g.ppm(z), 4.8, 22), dir = r() < 0.5 ? 1 : -1, v = lerp(0.85, 1.25, r()) * k;
    const half = 3.2 * k * 1.3, span = g.W + half * 2, startIn = s.t < 4 ? span * (0.2 + r() * 0.3) : 0, life = (span - startIn) / v, y = g.yOnWater(z), ph = r() * TAU;
    return {
      type: "canoe", z, life, endDur: 0,
      frame(age) {
        const along = startIn + v * age, x = dir > 0 ? -half + along : g.W + half - along, sw = Math.sin(age * 1.9 + ph), parts = [...CANOE.still];
        parts.push(S([0.5, -1.0], [0.45 + sw * 0.4, -0.5], [0.4 + sw * 0.95, 0.12]), fade(L([0.4 + sw * 0.95 - 0.12, 0.1], [0.4 + sw * 0.95 + 0.12, 0.14]), 0.8));
        for (const [o, sc] of [[0, 1], [0.5, 0.7]]) {
          const e = Math.sin(age * 0.8 + o * 3 + ph) * 0.05;
          parts.push(fade(S([-2.6, 0.12], [-5 - o * 2, 0.08 + e], [-9 * sc - 2, 0.2 + o * 0.15]), 0.55), fade(S([-2.6, 0.2], [-5 - o * 2, 0.3 - e], [-9 * sc - 2, 0.45 + o * 0.2]), 0.45));
        }
        return { parts, x, y: y + 0.04 * k * Math.sin(age * 0.9 + ph), k, dir, hull: CANOE.hull };
      },
    };
  }

  function spawnRise(s) {
    const g = s.g, r = s.rand, z = lerp(14, 60, r()), k = s.fit(g.ppm(z), 0.6, 12), flat = g.camH / z, x = lerp(g.W * 0.12, g.W * 0.88, r()), y = g.yOnWater(z);
    return {
      type: "rise", z, life: 7, endDur: 0,
      frame(age) {
        const parts = [], h = age < 0.7 ? Math.sin((Math.PI * age) / 0.7) : 0;
        if (h > 0) parts.push(arc(0, 0, 0.3, 0.32 * h, Math.PI, TAU, 14), ...[-0.3, 0.05, 0.35].map(sx => fade(L([sx, -0.05], [sx * 1.5, -0.4 * h - 0.1]), 0.7)));
        for (let i = 0; i < 3; i++) {
          const q = clamp01((age - 0.35 - i * 0.7) / 3.6);
          if (q > 0 && q < 1) parts.push(fade(arc(0, 0.02, 0.2 + 2.1 * q, (0.2 + 2.1 * q) * flat * 1.4, 0, TAU, 28), (1 - q) * 0.85));
        }
        return { parts, x, y, k };
      },
    };
  }

  const WHEEL = (x, r) => ell(x, -r, r, r, 12);
  function trainParts(ramp, t) {
    const out = [], car = (x0, len, a) => {
      out.push({ pts: [[x0, -0.9], [x0 - len, -0.9], [x0 - len, -3.6], [x0, -3.6], [x0, -0.9]], a }, { ...S([x0, -3.6], [x0 - len / 2, -3.95], [x0 - len, -3.6]), a },
        { pts: [[x0 - 0.5, -2.35], [x0 - len + 0.5, -2.35]], a: 0.6 * a }, { pts: [[x0 - 0.5, -3.1], [x0 - len + 0.5, -3.1]], a: 0.6 * a });
      for (let w = x0 - 2.4; w > x0 - len + 1; w -= 2.4) out.push({ pts: [[w, -3.1], [w, -2.35]], a: 0.5 * a });
      for (const bx of [x0 - 2.5, x0 - 3.7, x0 - len + 3.7, x0 - len + 2.5]) out.push({ ...WHEEL(bx, 0.4), a });
    };
    const a0 = ramp(-5.5), sw = Math.sin(t * 6) * 0.12;
    out.push({ pts: [[0, -0.9], [-9.2, -0.9], [-9.2, -3.3], [-0.4, -3.3], [0, -3.0], [0, -0.9]], a: a0 }, { pts: [[-0.4, -3.3], [-0.6, -4.1], [-1.4, -4.1], [-1.2, -3.3]], a: a0 }, { ...S([-4, -3.3], [-4.2, -3.9], [-4.7, -3.9], [-4.9, -3.3]), a: a0 });
    out.push({ pts: [[-8.2, -3.3], [-8.2, -4.4], [-11.4, -4.4], [-11.4, -0.9]], a: a0 }, { pts: [[-8.2, -3.3], [-11.4, -3.3]], a: 0.7 * a0 });
    for (const x of [-2.2, -3.9, -5.6]) out.push({ ...WHEEL(x, 0.55), a: a0 });
    out.push({ pts: [[-2.2, -0.55 + sw], [-5.6, -0.55 - sw]], a: 0.7 * a0 }, { ...WHEEL(-0.8, 0.35), a: a0 });
    for (let i = 0; i < 5; i++) car(-12.4 - i * 16, 15.2, ramp(-12.4 - i * 16 - 7.6));
    return out;
  }

  function spawnTrain(s) {
    const g = s.g, r = s.rand, V = s.vz.via, dir = r() < 0.5 ? 1 : -1, k = s.fit(V.k, 3.7, 17), rho = k / V.k, v = 11 * rho, xe = 154;
    const total = 2 * xe + 92 * rho + 12, railY = V.y0 - V.deck * V.k, wind = 3.2 * V.k, rise = 1.7 * V.k, puffs = Math.ceil(total / v / 1.1) + 20;
    const front = age => dir * (-xe + v * age) * 1;
    return {
      type: "train", z: V.z - 0.5, life: total / v, endDur: 0,
      frame(age) {
        const xf = front(age), ramp = lx => {
          const xi = xf + dir * lx * rho, a1 = clamp01((dir * (xi - (dir > 0 ? -xe : xe))) / 8), a2 = clamp01((dir * ((dir > 0 ? xe : -xe) - xi)) / 8);
          return Math.min(a1, a2);
        };
        const parts = trainParts(ramp, age), x = V.cx + xf * V.k;
        for (let n = 0; n < puffs; n++) {
          const te = n * 1.1, ag = age - te;
          if (ag < 0 || ag > 10) continue;
          const xe0 = front(te) + dir * -0.9 * rho;
          if (Math.abs(front(te)) > xe) continue;
          const px = V.cx + xe0 * V.k + wind * ag, py = railY - 4.2 * k - rise * ag, lx = ((px - x) / k) * dir, ly = (py - railY) / k, rad = (0.7 + 0.4 * ag) * (0.8 + 0.4 * ((n * 7) % 5) / 4), a = 0.75 * (1 - ag / 10);
          const cl = cloudShape(mulberry(n * 17 + 3), rad * 4);
          parts.push(...cl.parts.map(c => ({ ...c, a: (c.a ?? 1) * a, pts: c.pts.map(([qx, qy]) => [lx + (qx - rad * 2) * dir, ly + qy]) })));
        }
        return { parts, x, y: railY, k, dir };
      },
    };
  }

  function goatParts(moving, t, dip) {
    const hx = 0.5, hy = -0.8, rot = ([x, y]) => { const a = dip * 0.9, dx = x - hx, dy = y - hy; return [hx + dx * Math.cos(a) - dy * Math.sin(a), hy + dx * Math.sin(a) + dy * Math.cos(a)]; };
    const sw = moving ? Math.sin(t * 5) * 0.14 : 0, head = pts => pts.map(rot);
    return [
      S([-0.55, -0.72], [-0.3, -0.86], [0.2, -0.85], [0.55, -0.74]), S([-0.5, -0.55], [0, -0.5], [0.45, -0.56]), S([-0.55, -0.72], [-0.62, -0.62], [-0.5, -0.55]), S([0.55, -0.74], [0.62, -0.62], [0.45, -0.56]),
      { pts: catmull(head([[0.5, -0.8], [0.62, -0.95], [0.72, -1.02]])) }, { pts: catmull(head([[0.5, -0.62], [0.62, -0.78], [0.74, -0.88]])) },
      { pts: catmull(head([[0.72, -1.02], [0.86, -1.04], [0.97, -0.97], [0.98, -0.9], [0.9, -0.86], [0.8, -0.85], [0.74, -0.88]])) },
      { pts: catmull(head([[0.76, -1.02], [0.7, -1.22], [0.52, -1.28]])) }, { pts: head([[0.9, -0.86], [0.88, -0.7]]) }, L([-0.55, -0.72], [-0.62, -0.84]),
      L([0.4, -0.56], [0.42 + sw, 0]), L([0.28, -0.55], [0.3 - sw, 0]), S([-0.38, -0.55], [-0.32, -0.3], [-0.42 - sw, 0]), S([-0.48, -0.55], [-0.44, -0.3], [-0.5 + sw, 0]),
    ];
  }

  function spawnGoats(s) {
    const g = s.g, r = s.rand, C = s.vz.crag, rho = s.fit(C.k, 1.3, 16) / C.k, xS = (g.W - C.ox) / C.k + 3, n = 2 + Math.floor(r() * 2), v = 0.8;
    const ledges = C.ledges.slice().sort(() => r() - 0.5).slice(0, n);
    const herd = ledges.map((xT, i) => ({ xT: xT + (r() - 0.5) * 1.5, delay: i * (4 + r() * 6), stay: 25 + r() * 35, ph: r() * 10, nod: 6 + r() * 6 }));
    for (const q of herd) { q.walk = Math.abs(xS - q.xT) / v; q.total = q.delay + 2 * q.walk + q.stay; }
    const life = Math.max(...herd.map(q => q.total));
    return {
      type: "goats", z: cragZ(g) - 0.5, life, endDur: 0,
      frame(age) {
        const parts = [];
        for (const q of herd) {
          const a = age - q.delay;
          if (a < 0 || a > 2 * q.walk + q.stay) continue;
          let x = q.xT, moving = false, f = 1;
          if (a < q.walk) { x = lerp(xS, q.xT, a / q.walk); moving = true; f = -1; }
          else if (a > q.walk + q.stay) { x = lerp(q.xT, xS, (a - q.walk - q.stay) / q.walk); moving = true; f = 1; }
          const still = !moving, dip = still ? clamp01(Math.sin(((age + q.ph) / q.nod) * TAU) * 2) : 0, y = yOn(C.sil, x);
          for (const c of goatParts(moving, age + q.ph, dip)) parts.push({ ...c, pts: c.pts.map(([px, py]) => [x + f * px * rho, y + py * rho]) });
        }
        return { parts, x: C.ox, y: C.oy, k: C.k };
      },
    };
  }

  const FIRST = { eagle: 3, cloud: 6, canoe: 16, rise: 24, train: 46, goats: 52 };
  const AFTER = { eagle: 4, cloud: 10, canoe: 24, rise: 30, train: 40, goats: 54 };

  function theme(first) {
    const viaDone = s => s.vz.viaEl && s.t >= s.vz.viaEl.born + s.vz.viaEl.trace, cragDone = s => s.vz.cragEl && s.t >= s.vz.cragEl.born + s.vz.cragEl.trace;
    return {
      id: "c", name: "Mountain lake",
      events: {
        eagle: { first: first.eagle, every: [110, 190], max: () => 1, spawn: s => spawnEagle(s) },
        cloud: { first: first.cloud, every: [45, 90], max: g => (g.portrait ? 2 : 3), spawn: s => spawnCloudV(s) },
        canoe: { first: first.canoe, every: [130, 220], max: () => 1, spawn: s => spawnCanoe(s) },
        rise: { first: first.rise, every: [14, 32], max: () => 1, spawn: s => spawnRise(s) },
        train: { first: first.train, every: [70, 130], max: () => 1, spawn: s => (viaDone(s) ? spawnTrain(s) : null) },
        goats: { first: first.goats, every: [60, 120], max: () => 1, spawn: s => (cragDone(s) ? spawnGoats(s) : null) },
      },
    };
  }

  window.VALLEY = { anchorSet, place, theme, open, FIRST, AFTER, OPEN };
  OPTIONS.push({
    id: "c", letter: "C", scene: "Mountain lake", mechanism: "Through the book",
    summary: "A small peak and a lake trace themselves on the right page of the open book on the reading table, then the camera falls into the page: the room slides away and the page drawing grows until it is the valley. Pens then draw in the viaduct, the shore forest, the crag and the near bank, and a train, an eagle, goats, a canoe and rising fish arrive.",
    watch: [
      "0 to 10 s: the sketch of a peak and lake draws itself on the right page of the book, bottom left (zoom the 3440 view to see it).",
      "10 to 24 s: the slow push into the page. Shelves, window and table slide out past the edges and thin; the sketch grows into the valley's mountain and far shore.",
      "24 to 60 s: forest-topped headlands, the viaduct, the thin waterfall, the crag and the left bank draw themselves; water lines, reflections and mist fade in.",
      "From about 30 s: the eagle glides in circling, clouds drift below the peak; after about 45 s a canoe, a rising fish, the train on the viaduct with its steam, and goats walking onto the crag.",
    ],
    open,
    transition,
  });
})();
