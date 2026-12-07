(() => {
  const rr = (r, a, b) => a + (b - a) * r();
  const cl = (v, a, b) => Math.max(a, Math.min(b, v));
  const sm = (a, b, v) => ease(clamp01((v - a) / (b - a)));
  const wrapN = (v, m) => ((v % m) + m) % m;
  const pick = (r, list) => list[Math.floor(r() * list.length)];
  const PI = Math.PI;
  const mount = (parts, bx, by, k, flip = 1) => move(parts, ([x, y]) => [bx + x * k * flip, by + y * k]);
  const place = (pts, bx, by, k) => pts.map(([x, y]) => [bx + x * k, by + y * k]);
  const mirror = cs => cs.map(c => ({ ...c, pts: c.pts.map(([x, y]) => [-x, y]) }));
  const both = cs => [...cs, ...mirror(cs)];
  const bumpy = (cx, cy, rx, ry, seed, n = 9, jag = 0.14) => {
    const r = mulberry(seed);
    return Array.from({ length: n }, (_, i) => { const a = (i / n) * TAU, k = 1 + (i % 2 ? jag : -jag * 0.45) * (0.6 + 0.8 * r()); return [cx + Math.cos(a) * rx * k, cy + Math.sin(a) * ry * k]; });
  };

  function camOf(g) {
    const F = g.F, hY = g.H * (g.portrait ? 0.6 : 0.48), camH = 1.7, cx = g.W / 2;
    return { W: g.W, H: g.H, F, hY, camH, cx, portrait: g.portrait, K: F / 1440, ppm: z => F / z, yG: z => hY + (camH * F) / z, at: (x, z, h = 0) => [cx + (x * F) / z, hY + ((camH - h) * F) / z] };
  }

  function layoutOf(C) {
    return C.portrait
      ? { room: { x: -6.4, z: 48 }, tall: { x: -6.2, z: 17, h: 10 }, upright: { x: -1.5, z: 24 }, trees: [{ x: 5.3, z: 22, h: 6.5 }, { x: 7, z: 70, h: 7 }], edge: null, far: 115, farm: null, mastZs: [45], bigX: 0.74 }
      : { room: { x: -11.5, z: 19 }, tall: { x: -20, z: 17, h: 12 }, upright: { x: -3.4, z: 15 }, trees: [{ x: 12.5, z: 29, h: 8.5 }, { x: 19, z: 37, h: 7 }, { x: 26.5, z: 47, h: 6 }], edge: { z: 26, x0: 12.2, x1: 16.2 }, far: 190, farm: { x: 52, z: 70 }, mastZs: [28, 55, 110], bigX: 0.8 };
  }

  
  function conifer(h, seed, tiers = 8) {
    const r = mulberry(seed), still = [S([0, 0], [0.015 * h, -0.4 * h], [0, -h])];
    let w0 = 0, y0 = 0;
    for (let i = 0; i < tiers; i++) {
      const f = i / (tiers - 1), y = -h * (0.17 + 0.78 * f), w = h * (0.27 * (1 - f * 0.8) + 0.035) * rr(r, 0.92, 1.08), d = h * 0.09 * (1 - 0.25 * f);
      if (i === 0) { w0 = w; y0 = y + d; }
      for (const sg of [-1, 1]) {
        still.push(S([0, y], [sg * w * 0.5, y + d * 0.15], [sg * w, y + d]));
        still.push(fade(S([sg * w * 0.04, y - 0.018 * h], [sg * w * 0.5, y + d * 0.1 - 0.03 * h], [sg * w * 0.97, y + d - 0.02 * h]), 0.7));
        still.push(fade(S([sg * w * 0.2, y + d * 0.35], [sg * w * 0.55, y + d * 0.8], [sg * w * 0.88, y + d * 1.28]), 0.5));
      }
    }
    return { still, hull: [[[0, -h], [w0, y0], [-w0, y0]], [[-0.1, 0], [0.1, 0], [0.1, -0.2 * h], [-0.1, -0.2 * h]]] };
  }

  function blossomTree(h, seed) {
    const r = mulberry(seed), cy = -h * 0.72, rx = h * 0.3, ry = h * 0.24, crown = bumpy(0, cy, rx, ry, seed, 9, 0.13);
    const trunk = S([0, 0], [0.02 * h, -0.25 * h], [0.01 * h, -0.5 * h]);
    const limbs = [S([0.01 * h, -0.4 * h], [-0.07 * h, -0.52 * h], [-0.15 * h, -0.62 * h]), S([0.01 * h, -0.45 * h], [0.09 * h, -0.56 * h], [0.16 * h, -0.66 * h])];
    const dots = Array.from({ length: 16 }, () => { const a = r() * TAU, q = Math.sqrt(r()) * 0.85, x = Math.cos(a) * rx * q, y = cy + Math.sin(a) * ry * q, d = h * 0.022; return L([x - d * 0.5, y + d * 0.2], [x + d * 0.5, y - d * 0.2]); });
    return { still: [{ pts: catmull(crown, true) }, fade({ pts: catmull(bumpy(0, cy + ry * 0.12, rx * 0.74, ry * 0.7, seed + 3, 9, 0.12), true) }, 0.5), trunk, ...limbs, ...dots], hull: [crown] };
  }

  function poplar(h, seed) {
    const r = mulberry(seed), cy = -h * 0.58, rx = h * 0.085, ry = h * 0.4, crown = Array.from({ length: 10 }, (_, i) => { const a = (i / 10) * TAU, k = 1 + (r() - 0.5) * 0.14; return [Math.cos(a) * rx * k, cy + Math.sin(a) * ry * k]; });
    return { still: [L([0, 0], [0, -h * 0.2]), { pts: catmull(crown, true) }, fade(S([0, cy - ry * 0.7], [rx * 0.25, cy], [0, cy + ry * 0.6]), 0.5), fade(S([-rx * 0.5, cy - ry * 0.2], [-rx * 0.2, cy + ry * 0.2], [-rx * 0.45, cy + ry * 0.55]), 0.45), fade(S([rx * 0.5, cy - ry * 0.5], [rx * 0.2, cy - ry * 0.1], [rx * 0.45, cy + ry * 0.3]), 0.45), fade(S([-rx * 0.4, cy + ry * 0.62], [0, cy + ry * 0.8], [rx * 0.4, cy + ry * 0.62]), 0.45)], hull: [crown] };
  }

  function chimneyShape(h) {
    const b = 0.55, t = 0.4, w = f => lerp(b, t, f), still = [
      L([-b, 0], [-t, -h]), L([b, 0], [t, -h]), L([-b - 0.12, 0], [b + 0.12, 0]), L([-t - 0.1, -h], [t + 0.1, -h]), L([-t - 0.1, -h], [-t - 0.1, -h - 0.35]), L([t + 0.1, -h], [t + 0.1, -h - 0.35]), L([-t - 0.1, -h - 0.35], [t + 0.1, -h - 0.35]),
      fade(L([-w(0.74), -0.74 * h], [w(0.74), -0.74 * h]), 0.7), fade(L([-w(0.8), -0.8 * h], [w(0.8), -0.8 * h]), 0.7), fade(L([-w(0.3), -0.3 * h], [w(0.3), -0.3 * h]), 0.5),
    ];
    return { still, hull: [[[-b, 0], [-t, -h], [-t - 0.1, -h], [-t - 0.1, -h - 0.35], [t + 0.1, -h - 0.35], [t + 0.1, -h], [t, -h], [b, 0]]], top: [0, -h - 0.35] };
  }

  function waitingRoom() {
    const still = slips([
      L([-2, 0], [-2, -2.6]), L([2, 0], [2, -2.6]), L([-2.45, 0.02], [2.45, 0.02]),
      L([-3.05, -2.3], [0, -4.8]), L([0, -4.8], [3.05, -2.3]), L([-2.88, -2.1], [0, -4.58]), L([0, -4.58], [2.88, -2.1]), L([-3.05, -2.3], [-2.88, -2.1]), L([3.05, -2.3], [2.88, -2.1]),
      fade(L([-3.2, -2.7], [0, -5.25]), 0.55), fade(L([3.2, -2.7], [0, -5.25]), 0.55),
      L([-1.5, 0], [-1.5, -1.9]), L([-1.5, -1.9], [-0.6, -1.9]), L([-0.6, -1.9], [-0.6, 0]),
      ...rect(0.55, -1.95, 0.85, 0.75), ell(0, -3.45, 0.2, 0.2, 14),
      L([0.8, -4.14], [0.8, -5.4]), L([1.3, -3.73], [1.3, -5.4]), L([0.7, -5.4], [1.4, -5.4]),
      S([-3.9, 0], [-3.4, -0.45], [-2.8, -0.3], [-2.4, 0]), S([2.4, 0], [2.9, -0.4], [3.5, -0.35], [4.0, 0]),
    ], 17, 0.06);
    const hull = [[[-2, 0], [-2, -2.3], [-3.05, -2.3], [0, -4.8], [3.05, -2.3], [2, -2.3], [2, 0]], [[0.8, -4.14], [0.8, -5.4], [1.3, -5.4], [1.3, -3.73]]];
    const glow = [[0.47, -1.85], [0.47, -1.5]], rays = [[[1.5, -1.95], [1.9, -2.15]], [[1.5, -1.58], [2.0, -1.58]], [[1.5, -1.2], [1.9, -1.0]]];
    const live = (t, k) => {
      const out = [], pulse = 0.65 + 0.35 * Math.sin(t * 0.8);
      for (const q of rays) out.push({ pts: q, a: 0.8 * pulse });
      for (let i = 0; i < 3; i++) out.push(fade({ pts: catmull(Array.from({ length: 5 }, (_, j) => { const u = i * 2.4 + j; return [1.05 + u * 0.38 * (1 + 0.15 * Math.sin(t * 0.4)) + 0.14 * Math.sin(t * 0.9 - u * 0.9), -5.6 - u * 0.5]; })) }, [0.8, 0.5, 0.25][i]));
      return out;
    };
    return { still, hull, live, top: [0, -4.8] };
  }

  const bicycle = () => {
    const w = 0.33, R = [0, -w], Fh = [1.1, -w], Cr = [0.45, -w], Sd = [0.3, -0.98], Hd = [0.95, -1.0];
    return [ell(R[0], R[1], w, w, 20), ell(Fh[0], Fh[1], w, w, 20), L(R, Cr), L(R, Sd), L(Sd, Cr), L(Sd, Hd), L(Cr, Hd), L(Hd, Fh), L([0.15, -1.01], [0.5, -1.02]), L(Hd, [0.88, -1.15]), L([0.82, -1.17], [1.1, -1.2])];
  };

  function timberStation() {
    const still = slips([
      L([-3.7, 0], [-3.7, -2.7]), L([3.7, 0], [3.7, -2.7]), L([-4.3, 0.02], [4.3, 0.02]),
      L([-4.5, -2.6], [-3.0, -4.0]), L([-3.0, -4.0], [3.0, -4.0]), L([3.0, -4.0], [4.5, -2.6]), L([-4.5, -2.6], [4.5, -2.6]),
      fade(L([-3.9, -3.05], [3.9, -3.05]), 0.5), fade(L([-3.4, -3.55], [3.4, -3.55]), 0.5),
      L([-0.3, 0], [-0.3, -1.9]), L([-0.3, -1.9], [0.7, -1.9]), L([0.7, -1.9], [0.7, 0]),
      ...rect(1.9, -2.0, 1.0, 0.95), ...rect(-1.6, -2.4, 0.9, 0.9),
      L([1.9, -4.0], [1.9, -5.2]), L([2.5, -4.0], [2.5, -5.2]), L([1.8, -5.2], [2.6, -5.2]),
      ...move(bicycle(), ([x, y]) => [x - 3.1, y]),
      { pts: catmull(bumpy(4.55, -0.55, 0.75, 0.55, 5, 7, 0.16), true) }, L([4.2, -0.7], [4.4, -0.78]), L([4.7, -0.45], [4.9, -0.53]), L([4.5, -0.9], [4.7, -0.97]),
    ], 29, 0.06);
    const hull = [[[-3.7, 0], [-3.7, -2.6], [-4.5, -2.6], [-3.0, -4.0], [3.0, -4.0], [4.5, -2.6], [3.7, -2.6], [3.7, 0]], [[1.7, -4.0], [1.7, -5.2], [2.7, -5.2], [2.7, -4.0]]];
    const live = (t) => [0, 1, 2].map(i => fade({ pts: catmull(Array.from({ length: 5 }, (_, j) => { const u = i * 2.4 + j; return [2.2 + u * 0.36 * (1 + 0.15 * Math.sin(t * 0.4)) + 0.14 * Math.sin(t * 0.9 - u * 0.9), -5.5 - u * 0.5]; })) }, [0.75, 0.45, 0.22][i]));
    return { still, hull, live, top: [0, -4.0] };
  }

  function brickStation(slim) {
    const arched = x => [L([x - 0.5, 0], [x - 0.5, -2.0]), arc(x, -2.0, 0.5, 0.5, PI, TAU, 8), L([x + 0.5, -2.0], [x + 0.5, 0])];
    const still = slips([
      L([-5.2, 0], [-5.2, -3.1]), L([5.2, 0], [5.2, -3.1]), L([-5.9, 0.02], [5.9, 0.02]),
      L([-5.7, -3.1], [5.7, -3.1]), L([-5.7, -3.1], [-5.7, -3.5]), L([5.7, -3.1], [5.7, -3.5]), L([-5.7, -3.5], [5.7, -3.5]),
      L([-1.3, -3.5], [-1.3, -6.0]), L([1.3, -3.5], [1.3, -6.0]), L([-1.6, -6.0], [1.6, -6.0]), L([-1.6, -6.0], [0, -7.4]), L([1.6, -6.0], [0, -7.4]),
      ell(0, -5.0, 0.52, 0.52, 18), L([0, -5.0], [0, -4.68]), L([0, -5.0], [0.24, -5.12]),
      ...arched(-3.5), ...arched(3.5), ...(slim ? [] : [...rect(-1.0, -2.2, 2.0, 1.2), L([-6.4, -2.7], [6.4, -2.7]), L([-6.4, -2.7], [-6.4, -2.5]), L([6.4, -2.7], [6.4, -2.5]), L([-6.1, -2.7], [-6.1, 0]), L([6.1, -2.7], [6.1, 0])]),
    ], 31, 0.06);
    const hull = [[[-5.2, 0], [-5.2, -3.1], [-5.7, -3.1], [-5.7, -3.5], [-1.3, -3.5], [-1.6, -6.0], [0, -7.4], [1.6, -6.0], [1.3, -3.5], [5.7, -3.5], [5.7, -3.1], [5.2, -3.1], [5.2, 0]]];
    return { still, hull, live: () => [], top: [0, -3.5] };
  }

  const LAMP = [L([0, 0], [0, -4.2]), L([-0.14, 0], [0.14, 0]), S([0, -4.2], [0.18, -4.5], [0.52, -4.52]), L([0.34, -4.52], [0.74, -4.52]), L([0.36, -4.52], [0.4, -4.9]), L([0.72, -4.52], [0.68, -4.9]), L([0.3, -4.92], [0.78, -4.92]), S([0.34, -4.96], [0.54, -5.1], [0.74, -4.96])];

  const catMast = (h, arm, rev = 1) => [L([0, 0], [0, -h]), L([-0.14, 0], [0.14, 0]), L([0, -h * 0.92], [arm * rev, -h * 0.87]), L([0, -h * 0.79], [arm * 0.55 * rev, -h * 0.9]), L([arm * rev, -h * 0.87], [arm * rev, -h * 0.84]), L([-0.1, -h], [0.1, -h])];

  function farTrains() {
    const car = (() => {
      const body = S([-12.2, -0.9], [-12.4, -2.6], [-12.1, -3.7], [-10.9, -3.95], [8, -4.0], [11.5, -3.8], [12.8, -3.0], [13.1, -1.8], [12.9, -0.9]);
      return { parts: [body, L([-12.2, -0.9], [12.9, -0.9]), L([-10.6, -2.9], [9.4, -2.9]), L([10.2, -3.0], [11.8, -2.9]), ell(12.95, -1.5, 0.2, 0.2, 8), fade(S([-12, -0.4], [0, -0.25], [12.8, -0.4]), 0.5)], hull: [[...body.pts, [12.9, -0.8], [-12.2, -0.8]]], len: 26, lamp: [13.0, -1.5] };
    })();
    const rail = (() => {
      const unit = (x0, x1, nose) => [L([x0, -0.9], [x0, -3.7]), L([x0, -3.7], [x1 - (nose ? 1.6 : 0), -3.7]), nose ? S([x1 - 1.6, -3.7], [x1 - 0.3, -3.2], [x1, -1.4]) : L([x1, -3.7], [x1, -0.9]), L([x0, -0.9], [x1, -0.9]), fade(L([x0 + 0.8, -2.75], [x1 - 0.8, -2.75]), 0.6)];
      const parts = [...unit(-22, -0.6, false), ...unit(0.6, 22, true), L([-0.6, -2.2], [0.6, -2.2]), L([-9, -3.7], [-7.2, -5.1]), L([-7.2, -5.1], [-5.4, -3.7]), L([-7.2, -5.1], [-9.4, -5.1])];
      return { parts, hull: [[[-22, -0.9], [-22, -3.7], [20.4, -3.7], [22, -1.4], [22, -0.9]]], len: 44, lamp: [22, -1.6] };
    })();
    const emu = (() => {
      const unit = (x0, x1) => [L([x0, -0.9], [x0, -3.8]), L([x0, -3.8], [x1, -3.8]), L([x1, -3.8], [x1, -0.9]), L([x0, -0.9], [x1, -0.9]), fade(L([x0 + 1, -2.9], [x1 - 1, -2.9]), 0.6)];
      const parts = [...unit(-33, -22), ...unit(-21, -10), ...unit(-9, 2), L([2, -3.8], [3.5, -3.7]), S([3.5, -3.7], [5.8, -3.2], [6.6, -1.2]), L([2, -0.9], [6.6, -0.9]), ...unit(10, 21).map(c => ({ ...c, pts: c.pts.map(([x, y]) => [x - 10, y]) })).slice(0, 0), L([-17, -3.8], [-15, -5.5]), L([-15, -5.5], [-13, -3.8]), L([-15, -5.5], [-17.2, -5.5])];
      return { parts, hull: [[[-33, -0.9], [-33, -3.8], [3.5, -3.8], [6.6, -1.2], [6.6, -0.9]]], len: 40, lamp: [6.6, -1.6] };
    })();
    return [car, rail, emu];
  }

  const KINDS = ["halt", "valley", "polder"];

  function pieceCtx(s) {
    const g = s.g, C = camOf(g), Ly = layoutOf(C);
    return { s, g, C, Ly, at: C.at, K: C.K, F: C.F, W: C.W, H: C.H, hY: C.hY, cx: C.cx, bank: (side, z) => { const away = Math.pow(clamp01((26 - z) / 12), 1.5) * (C.portrait ? 3.4 : 10); return (C.portrait ? 3.4 + 0.7 * Math.sin(z / 7 + 0.3) + side * 1.1 : 7.2 + 2.2 * Math.sin(z / 7 + 0.3) + side * 2.2) + away; }, zB: 31 };
  }

  const fixed = (type, z, trace, pens, parts, hull, tone, extra = {}) => ({ type, z, trace, pens, ...extra, frame: () => ({ parts, x: 0, y: 0, k: 1, hull, tone }) });
  const living = (type, z, trace, pens, still, hull, tone, liveFn, extra = {}) => ({ type, z, trace, pens, ...extra, frame: (age, tracing) => ({ parts: tracing ? still : [...still, ...liveFn(age)], x: 0, y: 0, k: 1, hull, tone }) });

  function treePatch(P, x0, x1, seed, trace) {
    const { H, hY, K, F, C } = P, r = mulberry(seed), Kt = Math.max(K, C.portrait ? 1.3 : 1.0), parts = [];
    let x = x0, pts = [[x, hY]];
    while (x < x1) {
      const u = (x - x0) / (x1 - x0), env = 0.35 + 0.65 * Math.sin(PI * u), w = (3 + r() * 6) * Kt, h = (2.5 + r() * 6) * Kt * env;
      pts.push([x + w * 0.5, hY - h], [x + w, hY - r() * 1.1 * Kt]);
      x += w;
      if (r() < 0.07) { parts.push({ pts }); x += (6 + r() * 14) * Kt; pts = [[x, hY - r()]]; }
    }
    parts.push({ pts });
    return parts;
  }

  function copseOf(P, x0) {
    const { C, F, hY } = P, z = P.Ly.far - 25, fy = C.yG(P.Ly.far), parts = [], hull = [];
    [0, 1, 2].forEach(i => {
      const sh = conifer([8, 6, 7][i], 91 + i, 6), bx = x0 + (i - 0.5) * 0.017 * C.W + 0.03 * C.W, by = fy + 1.5, k = F / (z + (i - 1) * 3);
      parts.push(...mount(sh.still, bx, by, k)); hull.push(...sh.hull.map(p => place(p, bx, by, k)));
    });
    return { parts, hull };
  }

  const PIECES = {};

  PIECES.farL = [
    P => fixed("farL", 9e4, 7, 1, treePatch(P, -P.W * 0.01, P.W * (P.C.portrait ? 0.34 : 0.31), 33), null, 0.7),
    P => {
      const { hY, F, W, C } = P, r = mulberry(21), top = [], parts = [], hh = 0.045 * F * Math.max(0.6, C.portrait ? 0.8 : 1);
      const xs = [-10, 0.06 * W, 0.12 * W, 0.2 * W, 0.28 * W, 0.34 * W, 0.4 * W];
      xs.forEach((x, i) => top.push([x, hY - hh * [0.25, 0.9, 0.6, 1.0, 0.7, 0.35, 0][i]]));
      parts.push({ pts: catmull(top) });
      parts.push(fade({ pts: catmull([[0.07 * W, hY - hh * 0.5], [0.13 * W, hY - hh * 0.45], [0.19 * W, hY - hh * 0.55]]) }, 0.5), fade({ pts: catmull([[0.02 * W, hY - hh * 0.3], [0.1 * W, hY - hh * 0.7], [0.22 * W, hY - hh * 0.55], [0.34 * W, hY - hh * 0.25]]) }, 0.6), fade({ pts: catmull([[0.12 * W, hY - hh * 0.2], [0.2 * W, hY - hh * 0.3], [0.3 * W, hY - hh * 0.12]]) }, 0.5));
      for (let i = 0; i < 7; i++) { const x = 0.02 * W + i * 0.052 * W, y = lerp(hY - hh * 0.62, hY - hh * 0.2, r()); parts.push(fade(arc(x, y, 0.007 * F, 0.006 * F, PI, TAU, 6), 0.7)); }
      return fixed("farL", 9e4, 8, 1, parts, [[...top, [0.4 * W, hY + 1], [-10, hY + 1]]], 0.7);
    },
    P => {
      const { hY, F, W } = P, r = mulberry(53), pts = [[0, hY]], parts = [];
      let x = 0.02 * W;
      while (x < 0.33 * W) { const w = rr(r, 0.012, 0.028) * F, h = rr(r, 0.01, 0.034) * F; pts.push([x, hY - 1], [x, hY - h], [x + w, hY - h], [x + w, hY - 1]); x += w + rr(r, 0.004, 0.012) * F; }
      const sx = 0.17 * W;
      parts.push({ pts: [[0.02 * W, hY - 1], ...pts.slice(1), [0.33 * W, hY - 1]] });
      parts.push(L([sx, hY - 0.012 * F], [sx, hY - 0.06 * F]), L([sx - 0.004 * F, hY - 0.045 * F], [sx, hY - 0.075 * F]), L([sx + 0.004 * F, hY - 0.045 * F], [sx, hY - 0.075 * F]), L([sx - 0.004 * F, hY - 0.045 * F], [sx + 0.004 * F, hY - 0.045 * F]));
      const ch = 0.26 * W;
      parts.push(L([ch, hY - 0.015 * F], [ch, hY - 0.045 * F]), L([ch + 0.004 * F, hY - 0.015 * F], [ch + 0.004 * F, hY - 0.045 * F]));
      return fixed("farL", 9e4, 8, 1, parts, null, 0.7);
    },
  ];

  PIECES.farR = [
    P => {
      const { W, hY } = P, parts = treePatch(P, W * (P.C.portrait ? 0.6 : 0.57), W * 1.01, 32), cp = copseOf(P, W * 0.55);
      return fixed("farR", 9e4, 9, 2, [...parts, ...cp.parts], cp.hull, 0.72);
    },
    P => {
      const { W, hY, F, C } = P, hs = 0.2 * F * (C.portrait ? 0.62 : 1), x0 = W * (C.portrait ? 0.34 : 0.5), span = W + 40 - x0;
      const prof = [[0, 0], [0.1, 0.16], [0.28, 0.5], [0.5, 0.82], [0.72, 0.97], [0.88, 1], [1, 0.96]], ridge = prof.map(([u, v]) => [x0 + u * span, hY - hs * v]);
      const xAt = lvl => { const q = prof.findIndex(([, v]) => v >= lvl); if (q <= 0) return x0; const [u0, v0] = prof[q - 1], [u1, v1] = prof[q]; return x0 + span * lerp(u0, u1, (lvl - v0) / (v1 - v0)); };
      const parts = [{ pts: catmull(ridge) }], r = mulberry(61);
      for (let i = 0; i < (C.portrait ? 2 : 6); i++) {
        const lvl = 0.8 - i * (C.portrait ? 0.22 : 0.12), a = xAt(lvl) + 0.02 * W, y = hY - hs * lvl, b = W + 40, sag = hs * 0.035;
        parts.push(fade(S([a, y], [lerp(a, b, 0.4), y + sag], [lerp(a, b, 0.75), y - sag * 0.4], [b, y + sag * 0.3]), 0.85 - i * 0.1), ...(C.portrait ? [] : [fade(S([a + 0.03 * W, y + 0.012 * F], [lerp(a, b, 0.45), y + sag + 0.012 * F], [lerp(a, b, 0.8), y - sag * 0.4 + 0.012 * F], [b, y + sag * 0.3 + 0.012 * F]), 0.5 - i * 0.05)]));
        for (let j = 0; j < 3; j++) { const q = lerp(a, b, 0.12 + 0.3 * j + 0.1 * r()), d = 0.011 * F * Math.max(C.portrait ? 0.7 : 1, 0.6); parts.push(fade(S([q - d, y - 1], [q, y - d * 0.9], [q + d, y - 1]), 0.7)); }
      }
      const hx = xAt(0.74), hyy = hY - hs * 0.74, u = 0.006 * F * (C.portrait ? 1.3 : 1);
      parts.push(...rect(hx, hyy - 4 * u, 5 * u, 4 * u), L([hx - u, hyy - 4 * u], [hx + 2.5 * u, hyy - 6.3 * u]), L([hx + 2.5 * u, hyy - 6.3 * u], [hx + 6 * u, hyy - 4 * u]));
      return fixed("farR", 9e4, 14, 2, parts, [[...catmull(ridge), [W + 30, hY + 1], [x0, hY + 1]]], 0.72);
    },
    P => {
      const { W, H, hY, F, C, K } = P, parts = [], big = C.portrait ? 0.74 : 0.8, zT = 220, ppm = F / zT, hub = [W * big, C.yG(zT) - 80 * ppm], R = 45 * ppm, tw = 4 * ppm;
      const tower = [L([hub[0] - tw * 0.5, hub[1]], [hub[0] - tw * 0.9, C.yG(zT)]), L([hub[0] + tw * 0.5, hub[1]], [hub[0] + tw * 0.9, C.yG(zT)]), ell(hub[0], hub[1], tw * 0.6, tw * 0.6, 10)];
      const smalls = [[0.4, 520], [0.93, 780], [0.755, 1250]].map(([fx, zz]) => ({ x: W * fx, z: zz, ppm: F / zz }));
      const stillSm = smalls.flatMap(q => [L([q.x, C.yG(q.z)], [q.x, C.yG(q.z) - 80 * q.ppm])]);
      const blade = (cx, cy, len, ang) => [S([cx, cy], [cx + Math.cos(ang) * len * 0.5 + Math.sin(ang) * len * 0.02, cy + Math.sin(ang) * len * 0.5 - Math.cos(ang) * len * 0.02], [cx + Math.cos(ang) * len, cy + Math.sin(ang) * len]), fade(S([cx, cy], [cx + Math.cos(ang) * len * 0.4 - Math.sin(ang) * len * 0.04, cy + Math.sin(ang) * len * 0.4 + Math.cos(ang) * len * 0.04], [cx + Math.cos(ang) * len * 0.88, cy + Math.sin(ang) * len * 0.88]), 0.6)];
      const rotor = (cx, cy, len, a0) => [0, 1, 2].flatMap(i => blade(cx, cy, len, a0 + (i * TAU) / 3));
      const stillAll = [...tower, ...stillSm, ...rotor(hub[0], hub[1], R, -PI / 2)];
      const live = t => [...rotor(hub[0], hub[1], R, -PI / 2 + t * 0.4), ...smalls.flatMap((q, i) => rotor(q.x, C.yG(q.z) - 80 * q.ppm, 45 * q.ppm, t * (0.5 + 0.1 * i) + i))];
      return { type: "farR", z: 9e4 - 1, trace: 14, pens: 3, frame: (age, tracing) => ({ parts: tracing ? stillAll : [...tower, ...stillSm, ...live(age)], x: 0, y: 0, k: 1, tone: 0.72 }) };
    },
  ];

  PIECES.tall = [
    P => {
      const { C, Ly, at } = P, [bx, by] = at(Ly.tall.x, Ly.tall.z), k = C.ppm(Ly.tall.z), sh = conifer(Ly.tall.h, 71 + Ly.tall.z, C.portrait ? 8 : 12);
      return fixed("tall", Ly.tall.z, 12, 3, mount(sh.still, bx, by, k), sh.hull.map(p => place(p, bx, by, k)), 0.95);
    },
    P => {
      const { C, Ly, at } = P, [bx, by] = at(Ly.tall.x, Ly.tall.z), k = C.ppm(Ly.tall.z), sh = blossomTree(Ly.tall.h * 0.95, 47);
      return fixed("tall", Ly.tall.z, 12, 3, mount(sh.still, bx, by, k), sh.hull.map(p => place(p, bx, by, k)), 0.95);
    },
    P => {
      const { C, Ly, at } = P, [bx, by] = at(Ly.tall.x + 1.3, Ly.tall.z), k = C.ppm(Ly.tall.z), sh = chimneyShape(Ly.tall.h * 0.72), still = mount(sh.still, bx, by, k);
      const live = t => [0, 1, 2].map(i => fade({ pts: catmull(Array.from({ length: 6 }, (_, j) => { const u = i * 2.4 + j; return [bx + (u * 0.38 * (1 + 0.15 * Math.sin(t * 0.4)) + 0.14 * Math.sin(t * 0.9 - u * 0.9)) * k, by + (sh.top[1] - 0.5 - u * 0.55) * k]; })) }, [0.75, 0.45, 0.22][i]));
      return living("tall", Ly.tall.z, 10, 3, still, sh.hull.map(q => place(q, bx, by, k)), 0.95, live);
    },
  ];

  const houseMaker = [waitingRoom, timberStation, brickStation];
  PIECES.house = houseMaker.map((make, i) => P => {
    const { C, Ly, at, s } = P, sh = make(C.portrait), [bx, by] = at(Ly.room.x, Ly.room.z), k = C.ppm(Ly.room.z) * (C.portrait ? 1.15 : 1), still = mount(sh.still, bx, by, k), hull = sh.hull.map(p => place(p, bx, by, k));
    const live = t => move(sh.live(t, k), ([x, y]) => [bx + x * k, by + y * k]);
    return living("house", Ly.room.z, i === 0 ? 16 : 18, 3, still, hull, 0.95, live);
  });

  PIECES.upright = [
    P => {
      const { C, Ly, at, s } = P, [bx, by] = at(Ly.upright.x, Ly.upright.z), k = C.ppm(Ly.upright.z) * (C.portrait ? 1.2 : 1), still = mount(LAMP, bx, by, k), cx = bx + 0.54 * k, cy = by - 4.72 * k;
      const rays = Array.from({ length: 8 }, (_, i) => { const a = (i * PI) / 4 + 0.2, r1 = 0.52 * k, r2 = 0.78 * k; return [[cx + Math.cos(a) * r1, cy + Math.sin(a) * r1], [cx + Math.cos(a) * r2, cy + Math.sin(a) * r2]]; });
      return living("upright", Ly.upright.z, 7, 1, still, null, 0.95, () => { const gl = 0.85 + 0.15 * Math.sin(s.t * 3.1); return rays.map((p, i) => ({ pts: p, a: gl * (i % 2 ? 0.6 : 0.9) })); });
    },
    P => {
      const { C, Ly, at, s } = P, [bx, by] = at(Ly.upright.x, Ly.upright.z), k = C.ppm(Ly.upright.z) * (C.portrait ? 1.2 : 1);
      const base = [L([0, 0], [0, -5.6]), L([-0.2, 0], [0.2, 0]), L([-0.08, -5.6], [0.08, -5.6]), L([0, -3.6], [-0.28, -3.45]), ell(-0.28, -3.4, 0.14, 0.14, 8)];
      const arm = a => [L([0, -5.2], [Math.cos(a) * 1.9, -5.2 + Math.sin(a) * 1.9]), L([Math.cos(a) * 1.9, -5.2 + Math.sin(a) * 1.9], [Math.cos(a) * 1.9 - Math.sin(a) * 0.22, -5.2 + Math.sin(a) * 1.9 + Math.cos(a) * 0.22]), ell(Math.cos(a) * 1.5, -5.2 + Math.sin(a) * 1.5, 0.17, 0.17, 8)];
      const angAt = t => { const ph = frac(t / 62); return 0.62 * (sm(0.62, 0.66, ph) - sm(0.92, 0.96, ph)); };
      const still = mount([...base, ...arm(0)], bx, by, k);
      return { type: "upright", z: Ly.upright.z, trace: 8, pens: 1, frame: (age, tracing) => ({ parts: tracing ? still : mount([...base, ...arm(angAt(s.t))], bx, by, k), x: 0, y: 0, k: 1, tone: 0.95 }) };
    },
    P => {
      const { C, Ly, at } = P, parts = [], hull = [];
      const mast = (z, rev) => {
        const [bx, by] = at(Ly.upright.x, z), k = C.ppm(z) * (C.portrait ? 1.2 : 1), hh = 6.2, arm = Math.abs(Ly.upright.x) * 0.72;
        parts.push(...mount(catMast(hh, arm, 1), bx, by, k));
        return z;
      };
      mast(Ly.upright.z, 1);
      for (const z of Ly.mastZs) mast(z, 1);
      return fixed("upright", Ly.upright.z, 9, 2, parts, hull, 0.9);
    },
  ];

  PIECES.trees = [0, 1, 2].map(kind => P => {
    const { C, Ly, at } = P, parts = [], hull = [];
    Ly.trees.forEach((it, i) => {
      const [bx, by] = at(it.x, it.z), k = C.ppm(it.z), sh = kind === 0 ? conifer(it.h, 81 + i + it.z, C.portrait ? 7 : 10) : kind === 1 ? blossomTree(it.h * 0.95, 61 + i * 7) : poplar(it.h * 1.2, 71 + i);
      parts.push(...mount(sh.still, bx, by, k)); hull.push(...sh.hull.map(p => place(p, bx, by, k)));
    });
    return fixed("trees", Ly.trees[0].z, 14, 3, parts, hull, 0.85);
  });

  const rowsLayout = C => (C.portrait ? [{ x: 8.5, z: 40, h: 6 }, { x: 11, z: 60, h: 6 }] : [{ x: 30, z: 33, h: 6.5 }, { x: 37, z: 38, h: 6 }, { x: 34, z: 47, h: 5.5 }, { x: 43, z: 52, h: 5.5 }, { x: -44, z: 44, h: 6.5 }, { x: -50, z: 60, h: 6 }]);
  PIECES.rows = [0, 1, 2].map(kind => P => {
    const { C, at } = P, parts = [], hull = [];
    rowsLayout(C).forEach((it, i) => {
      const [bx, by] = at(it.x, it.z), k = C.ppm(it.z), sh = kind === 0 ? conifer(it.h, 201 + i, C.portrait ? 6 : 8) : kind === 1 ? blossomTree(it.h, 211 + i) : poplar(it.h * 1.6, 221 + i);
      parts.push(...mount(sh.still, bx, by, k)); hull.push(...sh.hull.map(q => place(q, bx, by, k)));
    });
    return fixed("rows", 60, 14, 3, parts, hull, 0.75);
  });

  PIECES.edge = [
    P => {
      if (!P.Ly.edge) return null;
      const { C, Ly, at } = P, { z, x0, x1 } = Ly.edge, n = 5, xs = Array.from({ length: n }, (_, i) => lerp(x0, x1, i / (n - 1)));
      const parts = xs.map(x => L(at(x, z, 0), at(x, z, 1.5)));
      for (const h of [0.5, 1.1]) parts.push(L(at(xs[0], z, h), at(xs.at(-1), z, h)));
      parts.push(fade({ pts: catmull([at(xs[0] - 0.3, z, 0), at(xs[1], z, 0.35), at(xs[2], z, 0.6), at(xs[3], z, 0.4), at(xs.at(-1) + 0.4, z, 0)]) }, 0.7));
      return fixed("edge", z + 2, 7, 2, parts, null, 0.85);
    },
    P => {
      if (!P.Ly.edge) return null;
      const { C, Ly, at } = P, { z, x0, x1 } = Ly.edge, n = 8, top = Array.from({ length: n }, (_, i) => at(lerp(x0, x1, i / (n - 1)), z, 1.0 + (i % 2 ? 0.2 : -0.08) + 0.1 * Math.sin(i * 1.9)));
      const parts = [{ pts: catmull([at(x0 - 0.2, z, 0.4), ...top, at(x1 + 0.2, z, 0.4)]) }, fade(L(at(x0, z, 0), at(x1, z, 0)), 0.6)];
      for (let i = 0; i < 4; i++) { const q = at(lerp(x0, x1, 0.15 + i * 0.23), z, 0.85 + 0.2 * (i % 2)); parts.push(L([q[0] - 4, q[1] + 1], [q[0] + 4, q[1] - 2])); }
      return fixed("edge", z + 2, 7, 2, parts, [[...top, at(x1, z, 0), at(x0, z, 0)]], 0.85);
    },
    P => {
      if (!P.Ly.edge) return null;
      const { C, Ly, at, s } = P, { z, x0 } = Ly.edge, w = 3.4, parts = [
        L(at(x0, z, 0), at(x0, z, 2.4)), L(at(x0 + w, z, 0), at(x0 + w, z, 2.4)), L(at(x0 - 0.3, z, 2.4), at(x0 + w + 0.3, z, 2.55)), L(at(x0 - 0.3, z, 2.4), at(x0 - 0.3, z, 2.25)),
        fade(L(at(x0 + w / 2, z, 0), at(x0 + w / 2, z, 2.4)), 0.5), L(at(x0 + 0.4, z, 0.5), at(x0 + w - 0.4, z, 0.5)), L(at(x0 + 0.6, z, 0.5), at(x0 + 0.6, z, 0)), L(at(x0 + w - 0.6, z, 0.5), at(x0 + w - 0.6, z, 0)),
      ], lamp = at(x0 + w / 2, z, 2.2), k = C.ppm(z);
      parts.push(ell(lamp[0], lamp[1], 0.14 * k, 0.07 * k, 8));
      const rays = [-0.9, 0, 0.9].map(a => [[lamp[0] + Math.sin(a) * 0.3 * k, lamp[1] + Math.cos(a) * 0.3 * k + 0.1 * k], [lamp[0] + Math.sin(a) * 0.6 * k, lamp[1] + Math.cos(a) * 0.6 * k + 0.2 * k]]);
      return living("edge", z + 2, 8, 2, parts, null, 0.85, () => rays.map((p, i) => ({ pts: p, a: 0.6 + 0.4 * Math.sin(s.t * 1.3 + i) })));
    },
  ];

  PIECES.ground = [
    P => {
      const { C, H, W, hY, F, Ly, at } = P, r = mulberry(5), parts = [];
      for (let i = 0, tries = 0; i < (C.portrait ? 9 : 14) && tries < 600; tries++) {
        const y = hY + (H - hY) * (0.03 + (C.portrait ? 0.45 : 0.8) * r()), z = (C.camH * F) / (y - hY), x = r() * W, len = cl((12 * F) / z, (C.portrait ? 0.05 : 0.12) * F, (C.portrait ? 0.2 : 0.45) * F);
        if (Math.abs(x - C.cx) < 0.9 * (y - hY) / C.camH + len / 2 + 10) continue;
        parts.push({ pts: catmull([[x - len / 2, y], [x - len * 0.28, y - len * 0.03], [x + len * 0.05, y - len * 0.012], [x + len * 0.3, y + len * 0.008], [x + len / 2, y + len * 0.02]]), a: 0.75 });
        i++;
      }
      const door = at(Ly.room.x + 0.0, Ly.room.z - 0.2, 0), end = at(-2.6, Ly.upright.z + 5, 0), pr = [];
      for (let i = 0; i < 9; i++) {
        const u = (i + 0.5) / 9, q = [lerp(door[0] + 0.0, end[0], u), lerp(door[1], end[1], u) + 0.01 * F * Math.sin(u * 4)], sc = lerp(1, 1.5, u) * Math.max(0.5, P.K), side = i % 2 ? 1 : -1;
        pr.push({ pts: [[q[0] - 6 * sc, q[1] + side * 3 * sc], [q[0] + 6 * sc, q[1] + side * 3 * sc - 0.5]], a: 0.6 });
      }
      return fixed("ground", 60, 12, 2, [...parts, ...pr], null, 0.85);
    },
    P => {
      const { C, H, W, hY, F } = P, r = mulberry(9), parts = [];
      for (let i = 0, tries = 0; i < (C.portrait ? 8 : 4) && tries < 300; tries++) {
        const y = hY + (H - hY) * (0.03 + (C.portrait ? 0.5 : 0.88) * r()), z = (C.camH * F) / (y - hY), x = r() * W, len = cl((10 * F) / z, (C.portrait ? 0.05 : 0.1) * F, (C.portrait ? 0.2 : 0.4) * F);
        if (Math.abs(x - C.cx) < 0.9 * (y - hY) / C.camH + len / 2 + 10) continue;
        parts.push({ pts: catmull([[x - len / 2, y], [x - len * 0.2, y - len * 0.04], [x + len * 0.15, y + len * 0.01], [x + len / 2, y - len * 0.02]]), a: 0.65 });
        i++;
      }
      for (let i = 0, tries = 0; i < (C.portrait ? 9 : 9) && tries < 300; tries++) {
        const y = hY + (H - hY) * (0.03 + (C.portrait ? 0.5 : 0.88) * Math.pow(r(), 1.2)), z = (C.camH * F) / (y - hY), x = r() * W, s0 = cl((2.2 * F) / z / 12, 0.3, C.portrait ? 1.0 : 2.4);
        if (Math.abs(x - C.cx) < 0.9 * (y - hY) / C.camH + 14) continue;
        parts.push(...move(tuftM(0, 0, s0 * 12), ([a, b]) => [x + a, y + b]));
        if (r() < 0.4) parts.push(fade(S([x + 12 * s0, y + 1], [x + 18 * s0, y - 0.5], [x + 24 * s0, y + 1]), 0.5));
        i++;
      }
      for (let i = 0, tries = 0; i < (C.portrait ? 3 : 4) && tries < 200; tries++) {
        const y = hY + (H - hY) * (0.1 + (C.portrait ? 0.4 : 0.65) * r()), z = (C.camH * F) / (y - hY), x = r() * W, h = cl((0.5 * F) / z, 4, 20);
        if (Math.abs(x - C.cx) < 0.9 * (y - hY) / C.camH + 14) continue;
        parts.push(L([x, y], [x + 0.5, y - h]), ell(x + 0.5, y - h - 2.5 * Math.max(0.6, P.K), 2.5 * Math.max(0.6, P.K), 2.5 * Math.max(0.6, P.K), 8));
        i++;
      }
      return fixed("ground", 60, 12, 2, parts, null, 0.85);
    },
    P => {
      const { C, H, W, hY, F } = P, r = mulberry(14), parts = [];
      for (let i = 0; i < 5; i++) {
        const y = hY + (H - hY) * (0.12 + (C.portrait ? 0.08 : 0.16) * i + 0.04 * r()), len = W * rr(r, 0.25, 0.45), x = rr(r, -0.05, 0.55) * W;
        parts.push({ pts: catmull([[x, y], [x + len * 0.3, y - 0.004 * F], [x + len * 0.65, y + 0.003 * F], [x + len, y - 0.002 * F]]), a: 0.55 + 0.1 * (i % 2) });
      }
      for (let i = 0, tries = 0; i < (C.portrait ? 10 : 8) && tries < 300; tries++) {
        const y = hY + (H - hY) * (0.03 + (C.portrait ? 0.5 : 0.86) * Math.pow(r(), 1.1)), z = (C.camH * F) / (y - hY), x = r() * W, l = cl((2.0 * F) / z, 5, 60);
        if (Math.abs(x - C.cx) < 0.9 * (y - hY) / C.camH + 14) continue;
        parts.push({ pts: [[x, y], [x + l, y - 0.15 * l * (r() - 0.3)]], a: 0.65 });
        i++;
      }
      return fixed("ground", 60, 12, 2, parts, null, 0.85);
    },
  ];

  const bankLines = P => {
    const { at, bank, zB } = P, zs = Array.from({ length: 44 }, (_, i) => 4.2 * Math.pow(300 / 4.2, i / 43)), segs = [];
    for (const side of [-1, 1]) {
      const near = zs.filter(z => z < zB - 2.5), far = zs.filter(z => z > zB + 2.5);
      for (const list of [near, far]) if (list.length > 1) segs.push({ pts: catmull(list.map(z => at(bank(side, z), z, 0))) });
    }
    return segs;
  };

  PIECES.water = [
    null,
    P => {
      const { at, bank, K, zB } = P, parts = bankLines(P);
      for (const z of [5.8, 17, 27]) { const q = at(bank(-1, z) - 0.2, z, 0), k = P.F / z / 10; parts.push(...move(tuftM(0, 0, 0.9 * k), ([a, b]) => [q[0] + a, q[1] + b])); }
      const marks = Array.from({ length: 14 }, (_, i) => ({ u: ((i * 0.37) % 1), z0: 6 + (i * 4.3) % 42, w: 0.5 + (i % 3) * 0.3, ph: i * 1.7 }));
      const live = t => marks.map(m => {
        const z = 6 + wrapN(m.z0 - 6 - 0.8 * t, 42), xa = bank(-1, z) + 0.7, xb = bank(1, z) - 0.7, x = lerp(xa, xb, m.u), p0 = at(x, z, 0), p1 = at(x + 1.5 * m.w, z, 0);
        if (Math.abs(z - zB) < 2.6) return null;
        return { pts: [p0, [lerp(p0[0], p1[0], 0.5), p0[1] + 0.8 * Math.max(0.6, K)], p1], a: (0.3 + 0.6 * Math.abs(Math.sin(t * 0.5 + m.ph))) * clamp01((z - 6) / 6) };
      }).filter(Boolean);
      return living("water", 28, 10, 2, parts, null, 0.75, live);
    },
    null,
  ];

  PIECES.crossing = [
    null,
    P => {
      const { at, bank, zB } = P, xa = bank(-1, zB) - 0.5, xb = bank(1, zB) + 0.5, xm = (xa + xb) / 2, deckH = u => 0.5 + 0.3 * Math.sin(PI * u), parts = [];
      const line = h => ({ pts: catmull(Array.from({ length: 7 }, (_, i) => { const u = i / 6; return at(lerp(xa, xb, u), zB, deckH(u) + h); })) });
      parts.push(line(1.0), line(0));
      for (const u of [0.02, 0.98]) { const x = lerp(xa, xb, u); parts.push(L(at(x, zB, deckH(u) + 1.0), at(x, zB, deckH(u)))); }
      const [ax, ay] = at(xa, zB, 0), [mx] = at(xm, zB, 0), [bx] = at(xb, zB, 0), k = P.F / zB;
      parts.push(arc((ax + mx) / 2, ay + 0.1 * k, (mx - ax) / 2, 0.75 * k, PI, TAU, 14), arc((mx + bx) / 2, ay + 0.1 * k, (bx - mx) / 2, 0.75 * k, PI, TAU, 14));
      return fixed("crossing", zB, 10, 3, parts, [[at(xa, zB, 1.1), at(xb, zB, 1.1), at(xb, zB, -1.0), at(xa, zB, -1.0)]], 0.9);
    },
    P => {
      const { at, C, s } = P, z = P.zB, x = C.portrait ? 1.4 : 2.3, [bx, by] = at(x, z, 0), k = C.ppm(z);
      const still = mount([L([0, 0], [0, -3.2]), L([-0.12, 0], [0.12, 0]), L([-0.55, -2.95], [0.55, -2.15]), L([-0.55, -2.15], [0.55, -2.95]), ell(-0.3, -1.7, 0.17, 0.17, 10), ell(0.3, -1.7, 0.17, 0.17, 10)], bx, by, k);
      const flash = n => { const side = n ? 1 : -1, cx = bx + side * 0.3 * k, cy = by - 1.7 * k; return Array.from({ length: 5 }, (_, i) => { const a = -PI * 0.9 + i * PI * 0.45, r0 = 0.24 * k, r1 = 0.42 * k; return { pts: [[cx + Math.cos(a) * r0, cy + Math.sin(a) * r0], [cx + Math.cos(a) * r1, cy + Math.sin(a) * r1]], a: 0.8 }; }); };
      return living("crossing", z, 7, 1, still, null, 0.95, () => (frac(s.t / 1.6) < 0.5 ? flash(0) : flash(1)));
    },
  ];

  PIECES.track = [
    null,
    P => {
      const { at } = P, parts = [L(at(-2.2, 11, 0.25), at(-2.2, 22, 0.25))];
      return fixed("track", 12, 9, 2, parts, null, 0.9);
    },
    P => {
      const { at } = P, zs = [150, 110, 80, 60, 48], xs = [1.8, 2.5, 3.3, 4.1, 4.8];
      return fixed("track", 48, 8, 2, [-1, 1].map(sg => ({ pts: catmull(zs.map((z, i) => at(xs[i] + sg * 0.7175, z, 0))) })), null, 0.9);
    },
  ];

  PIECES.farm = [
    null,
    P => {
      if (!P.Ly.farm) return null;
      const { C, Ly, at } = P, [bx, by] = at(Ly.farm.x, Ly.farm.z), k = C.ppm(Ly.farm.z), sh = timberStation(), t1 = blossomTree(6.5, 91), t2 = blossomTree(5.2, 92);
      const house = slips([
        L([-3.2, 0], [-3.2, -2.5]), L([3.2, 0], [3.2, -2.5]), L([-3.8, 0.02], [3.8, 0.02]), L([-3.7, -2.4], [0, -4.6]), L([0, -4.6], [3.7, -2.4]), fade(L([-3.3, -2.8], [0, -5.0]), 0.5), fade(L([3.3, -2.8], [0, -5.0]), 0.5),
        ...rect(-2.4, -1.9, 0.95, 0.9), ...rect(1.4, -1.9, 0.95, 0.9), L([-0.45, 0], [-0.45, -1.7]), L([-0.45, -1.7], [0.45, -1.7]), L([0.45, -1.7], [0.45, 0]), L([1.9, -3.5], [1.9, -5.3]), L([2.5, -3.2], [2.5, -5.3]), L([1.8, -5.3], [2.6, -5.3]),
      ], 41, 0.06);
      const parts = [...mount(house, bx, by, k), ...mount(t1.still, bx + 7.4 * k, by + 0.5 * k, k), ...mount(t2.still, bx + 11.4 * k, by - 0.4 * k, k * 0.9)];
      const hull = [place([[-3.2, 0], [-3.2, -2.4], [-3.7, -2.4], [0, -4.6], [3.7, -2.4], [3.2, -2.4], [3.2, 0]], bx, by, k), ...t1.hull.map(q => place(q, bx + 7.4 * k, by + 0.5 * k, k)), ...t2.hull.map(q => place(q, bx + 11.4 * k, by - 0.4 * k, k * 0.9))];
      const live = t => [0, 1, 2].map(i => fade({ pts: catmull(Array.from({ length: 5 }, (_, j) => { const u = i * 2.4 + j; return [bx + (2.2 + u * 0.36 * (1 + 0.15 * Math.sin(t * 0.4)) + 0.14 * Math.sin(t * 0.9 - u * 0.9)) * k, by + (-5.5 - u * 0.5) * k]; })) }, [0.75, 0.45, 0.22][i]));
      return living("farm", Ly.farm.z, 12, 3, parts, hull, 0.85, live);
    },
    P => {
      if (!P.Ly.farm) return null;
      const { C, Ly, at } = P, [bx, by] = at(Ly.farm.x, Ly.farm.z), k = C.ppm(Ly.farm.z), still = slips([
        L([-5, 0], [-5, -3.6]), L([5, 0], [5, -3.6]), L([-5.2, -3.6], [0, -6.2]), L([0, -6.2], [5.2, -3.6]), L([-5.5, 0.02], [5.5, 0.02]),
        L([-1.6, 0], [-1.6, -2.4]), L([-1.6, -2.4], [1.6, -2.4]), L([1.6, -2.4], [1.6, 0]), fade(L([0, -2.4], [0, 0]), 0.6), L([-1.6, -2.4], [1.6, 0]), L([1.6, -2.4], [-1.6, 0]),
        L([7.2, 0], [7.2, -7.2]), L([8.9, 0], [8.9, -7.2]), S([7.2, -7.2], [8.05, -8.4], [8.9, -7.2]), L([7.0, -7.2], [9.1, -7.2]), fade(L([7.2, -3], [8.9, -3]), 0.6),
        L([11, 0], [11, -2.4]), L([17, 0], [17, -2.4]), L([10.8, -2.4], [14, -3.6]), L([14, -3.6], [17.2, -2.4]), L([10.8, 0.02], [17.2, 0.02]),
      ], 37, 0.06);
      return fixed("farm", Ly.farm.z, 12, 3, mount(still, bx, by, k), [place([[-5, 0], [-5, -3.6], [-5.2, -3.6], [0, -6.2], [5.2, -3.6], [5, -3.6], [5, 0]], bx, by, k), place([[7.2, 0], [7.2, -7.2], [8.05, -8.4], [8.9, -7.2], [8.9, 0]], bx, by, k), place([[11, 0], [11, -2.4], [10.8, -2.4], [14, -3.6], [17.2, -2.4], [17, -2.4], [17, 0]], bx, by, k)], 0.85);
    },
  ];

  const EXCHANGES = [
    "weather", "ground", "house", "farR", "tall", "upright", "trees", "rows", "edge", "farL", "water", "farm", "crossing", "track",
    "ground", "house", "farR", "tall", "upright", "trees", "rows", "edge", "farL", "crossing", "water", "farm", "track",
  ].map((slot, i) => [slot, i < 14 ? 1 : 2]);

  const OPEN_AT = { rows: [50, 14], horizon: [0.5, 12], farL: [9, 9], farR: [12, 11], ground: [30, 12], tall: [20, 13], house: [27, 18], upright: [40, 9], water: [34, 12], trees: [46, 14], edge: [58, 9], crossing: [62, 10], farm: [66, 10], track: [68, 10], rails: [74, 11] };

  const snowI = s => { const ph = frac(s.t / 118); return clamp01((1 - sm(0.52, 0.6, ph) + sm(0.7, 0.78, ph)) * (0.8 + 0.2 * Math.sin(s.t * 0.05))); };

  function snowEl(s, P, z, n, len, fall, tone, seed) {
    const r = mulberry(seed), { W, H, K } = P, fl = Array.from({ length: n }, () => ({ x: r() * W, y: r() * H, h: r(), ph: r() * TAU, sp: rr(r, 0.75, 1.25) }));
    const vy = fall * Math.max(K, 0.6), ln = Math.max(2.4, len * Math.max(K, 0.8));
    return {
      type: "snow", z, fadeIn: 8, quiet: true, born: 2,
      frame(age) {
        const t = age, I = snowI(s), parts = [], drift = vy * (0.22 * t + (0.1 / 0.17) * (1 - Math.cos(0.17 * t)));
        for (const f of fl) {
          if (f.h > I) continue;
          const x = wrapN(f.x + drift * f.sp + Math.sin(t * 0.7 + f.ph) * 6 * K, W + 20) - 10, y = wrapN(f.y + vy * f.sp * t, H + 20) - 10;
          parts.push({ pts: [[x, y], [x + 0.3 * ln, y + ln]] });
        }
        return { parts, x: 0, y: 0, k: 1, tone };
      },
    };
  }

  PIECES.weather = [
    P => { const { s } = P, pt = P.C.portrait; return [snowEl(s, P, 1500, pt ? 60 : 150, 2.5, 22, 1.0, 5), snowEl(s, P, 40, pt ? 36 : 80, 8, 50, 1.5, 6), snowEl(s, P, 2, pt ? 14 : 34, 14, 95, 1.9, 7)]; },
    null,
    null,
  ];

  function horizonEl(P) {
    const { W, hY, F } = P, r = mulberry(7), segs = [];
    for (const dir of [-1, 1]) {
      let x = W / 2;
      while (dir < 0 ? x > -10 : x < W + 10) {
        const len = (0.06 + r() * 0.2) * F, gap = (0.002 + r() * 0.006) * F, x2 = x + dir * len;
        segs.push({ pts: [[x, hY + (r() - 0.5) * 0.6], [lerp(x, x2, 0.5), hY + (r() - 0.5) * 0.8], [x2, hY + (r() - 0.5) * 0.6]], dir });
        x = x2 + dir * gap;
      }
    }
    const left = segs.filter(c => c.dir < 0), right = segs.filter(c => c.dir > 0), parts = [];
    for (let i = 0; i < Math.max(left.length, right.length); i++) { if (left[i]) parts.push(left[i]); if (right[i]) parts.push(right[i]); }
    const lanes = [parts.map((c, i) => (c.dir < 0 ? i : -1)).filter(i => i >= 0), parts.map((c, i) => (c.dir > 0 ? i : -1)).filter(i => i >= 0)];
    return { type: "horizon", z: 1e5, pens: 2, frame: () => ({ parts, lanes, x: 0, y: 0, k: 1, tone: 0.8 }) };
  }

  function railsEl(P) {
    const { W, H, hY, F, C, cx } = P, bottom = H + 6, x1 = (0.7175 * (bottom - hY)) / C.camH , r = mulberry(3);
    const rail = sg => Array.from({ length: 9 }, (_, i) => { const u = i / 8, y = lerp(hY + 0.5, bottom, u); return [cx + sg * x1 * ((y - hY) / (bottom - hY)) + (i ? (r() - 0.5) * 0.5 : 0), y]; });
    return { type: "rails", z: 4, pens: 2, frame: () => ({ parts: [{ pts: rail(-1) }, { pts: rail(1) }], x: 0, y: 0, k: 1, tone: 1 }) };
  }

  const specsOf = (make, P) => (make ? [].concat(make(P)).filter(Boolean) : []);

  function open(s, stage) {
    const P = pieceCtx(s);
    s.stn = { P, cur: {}, state: {}, done: [0, 14, 27][stage], exi: [0, 14, 27][stage], stage, order: ["weather", "ground", "house", "farR", "tall", "upright", "trees", "rows", "edge", "farL", "water", "crossing", "track", "farm"] };
    const base = [["horizon", horizonEl(P)], ["rails", railsEl(P)]];
    for (const [name, spec] of base) { const [born, trace] = OPEN_AT[name]; s.stn.cur[name] = [s.add({ ...spec, born, trace })]; }
    for (const slot of s.stn.order) {
      s.stn.state[slot] = stage;
      const [born, trace] = OPEN_AT[slot] ?? [2, 8];
      s.stn.cur[slot] = specsOf(PIECES[slot][stage], P).map(spec => s.add({ ...spec, born: OPEN_AT[slot]?.[0] ?? spec.born, trace: OPEN_AT[slot]?.[1] ?? spec.trace }));
    }
  }

  function swap(s, slot, to) {
    const st = s.stn, old = st.cur[slot] ?? [];
    for (const e of old) s.retire(e, s.t, slot === "weather" ? 9 : 5, "fade");
    const fresh = specsOf(PIECES[slot][to], st.P);
    st.cur[slot] = fresh.map(spec => s.add({ ...spec, born: s.t + (old.length ? 6.5 : 1.5) }));
    st.state[slot] = to;
    st.done++;
  }

  const kindOf = s => { const d = s.stn.done; return d < 7 ? 0 : d < 21 ? 1 : 2; };

  function runDrift(s) {
    const st = s.stn;
    if (st.exi >= EXCHANGES.length) return null;
    const [slot, to] = EXCHANGES[st.exi++];
    swap(s, slot, to);
    return null;
  }

  const drawnAt = (s, slot) => { const e = s.stn.cur[slot]?.[0]; return !!e && s.t >= e.born + e.trace; };

  function spawnFarTrain(s) {
    const st = s.stn, P = st.P, { C, F, W } = P, kind = kindOf(s);
    if (!drawnAt(s, "farR") || !drawnAt(s, "farL") || s.alive("ftrain")) return null;
    const shape = FAR[kind], z = P.Ly.far, ppm = s.fit(F / z, shape.len, C.portrait ? 75 : 150), y = C.yG(z), x0 = W * (C.portrait ? 0.5 : 0.6);
    const r = s.rand, dir = r() < 0.5 ? 1 : -1, v = (kind === 0 ? 8 : 11) * ppm, half = shape.len * 0.5 * ppm, from = dir > 0 ? x0 + 0.02 * W : W + half, to = dir > 0 ? W + half : x0 + 0.02 * W, life = Math.abs(to - from) / v - 2.5;
    return {
      type: "ftrain", z, life, endDur: 3, fadeIn: dir > 0 ? 3 : 0,
      frame(age) {
        const x = from + dir * v * age, parts = [...shape.parts];
        if (kind === 0) { const [lx, ly] = shape.lamp; for (let i = 0; i < 3; i++) parts.push({ pts: [[lx + 0.4, ly + (i - 1) * 0.35], [lx + 1.7, ly + (i - 1) * 0.6]], a: 0.6 }); }
        return { parts, x, y, k: ppm, dir, hull: shape.hull, tone: 0.7 };
      },
    };
  }

  function spawnBird(s) {
    const st = s.stn, P = st.P, { C, F, W, H, hY } = P, kind = kindOf(s), r = s.rand, ph = r() * 10;
    const z = rr(r, 70, 200), h = rr(r, 16, 34), dir = r() < 0.5 ? 1 : -1, span = kind === 2 ? 2.0 : 1.3, k = s.fit(F / z, span, C.portrait ? 11 : 13), v = (kind === 1 ? 10 : kind === 2 ? 7 : 7.5) * (F / z) * (k / (F / z) > 1 ? 1 : 1), half = 8 * k * 2;
    const y0 = Math.max(hY * 0.14, hY - (h - 1.7) * (F / z) * 0.55), life = (W + half * 2) / v;
    const offs = kind === 2 ? [[0, 0], [-1.7, 1.0], [-1.7, -1.0], [-3.4, 2.0], [-3.4, -2.0]] : kind === 1 ? [[0, 0], [-1.8, 0.9]] : Array.from({ length: 1 + Math.floor(r() * 2) }, (_, i) => [-i * (2.4 + r() * 1.5), (r() - 0.5) * 1.8 + i * 0.5]);
    return {
      type: "bird", z, life, endDur: 0,
      frame(age) {
        const x = dir > 0 ? -half + v * age : W + half - v * age, sw = kind === 1 ? 2.2 * k * Math.sin(age * 1.9 + ph) : 1.2 * k * Math.sin(age * 0.3 + ph);
        return { parts: offs.map(([ox, oy], i) => gullM(ox, oy + 0.4 * Math.sin(age * 0.5 + i), flapOf(age * (kind === 2 ? 0.7 : kind === 1 ? 1.4 : 1), ph + i), span)), x, y: y0 + sw, k, dir, tone: kind === 0 ? 1.1 : 0.9 };
      },
    };
  }

  function spawnSkyCloud(s) { return kindOf(s) === 0 ? null : spawnCloud(s); }

  function stationTheme() {
    return {
      id: "s", name: "Halt",
      events: {
        drift: { first: 92, every: [12, 13.5], max: () => 1, spawn: runDrift },
        ftrain: { first: 100, every: [55, 100], max: () => 1, spawn: spawnFarTrain },
        bird: { first: 84, every: [22, 42], max: () => 2, spawn: spawnBird },
      },
    };
  }

  const FAR = farTrains();
  const stageOf = () => Math.max(0, Math.min(2, Number(new URLSearchParams(location.search).get("stage")) || 0));
  const pine = (hgt, w = hgt * 0.34) => [L([0, 0], [0, -hgt * 0.22]), ...[0, 1, 2].map(i => { const y0 = -hgt * (0.16 + 0.27 * i), y1 = -hgt * (0.5 + 0.25 * i), q = w * (1 - 0.27 * i); return S([-q, y0], [-q * 0.45, y0 - (y0 - y1) * 0.5], [0, y1], [q * 0.45, y0 - (y0 - y1) * 0.5], [q, y0]); })];
  const pineHull = (hgt, w = hgt * 0.34) => [[[-w, -hgt * 0.16], [0, -hgt], [w, -hgt * 0.16]]];
  const wisp = (t, x, y, sc) => fade({ pts: catmull(Array.from({ length: 6 }, (_, j) => [x - j * 0.5 * sc + 0.2 * sc * Math.sin(t * 0.9 - j * 0.9), y - j * 0.55 * sc])) }, 0.55);
  const dashes = (add, r, len, m, lo, hi, a, y = 0) => { for (let x = 0; x < len; ) { const l = rr(r, lo, hi) * len; add(x, [fade(L([0, y], [l * m * 0.5, y + (r() - 0.5) * 0.3 * m], [l * m, y]), a)]); x += l * rr(r, 1.05, 1.5); } };
  const along = (r, len, lo, hi, f) => { for (let x = rr(r, 0, lo); x < len; x += rr(r, lo, hi)) f(x); };

  const LANDS = {
    lake: {
      far(r, add, len, m, F) {
        dashes(add, r, len, m, 0.25, 0.5, 0.8);
        along(r, len, 0.22 * F, 0.42 * F, x => { const w = rr(r, 480, 800), hg = rr(r, 170, 270), pk = [[0, 0], [0.3 * w, -0.7 * hg], [0.42 * w, -0.62 * hg], [0.55 * w, -hg], [0.7 * w, -0.55 * hg], [0.8 * w, -0.6 * hg], [w, 0]]; add(x, [L(...pk), fade(L([0.46 * w, -0.72 * hg], [0.5 * w, -0.62 * hg], [0.55 * w, -0.74 * hg], [0.6 * w, -0.62 * hg], [0.65 * w, -0.7 * hg]), 0.6)], { hull: [pk] }); });
      },
      mid(r, add, len, m, F) {
        along(r, len, 0.35 * F, 0.8 * F, x => {
          const q = r(), dy = rr(r, 2, 14);
          if (q < 0.55) { const w = rr(r, 16, 34), n = 2 + Math.floor(r() * 3), trees = Array.from({ length: n }, (_, i) => move(pine(rr(r, 7, 12)), ([a, b]) => [w * (0.2 + (0.6 * i) / Math.max(1, n - 1)) + a, b - 1.2])).flat(); add(x, [S([0, 0], [w * 0.25, -1.3], [w * 0.7, -1.5], [w, 0]), ...trees, fade(L([w * 0.1, 0.9], [w * 0.8, 0.9]), 0.5)], { dy }); }
          else if (q < 0.75) add(x, sailboat.still, { dy, hull: sailboat.hull });
          else add(x, [fade(S([0, 0], [4, -0.5], [8, 0], [12, 0.4], [16, 0]), 0.6)], { dy: dy + 8 });
        });
        along(r, len, 0.1 * F, 0.3 * F, x => add(x, [fade(S([0, 0], [3, -0.35], [6, 0]), 0.5)], { dy: rr(r, 6, 17) }));
      },
      near(r, add, len, m, F) {
        along(r, len, 0.5 * F, 1.3 * F, x => { const hg = rr(r, 6, 9.5); add(x, pine(hg), { hull: pineHull(hg), dy: 3.2 }); });
      },
    },
    town: {
      far(r, add, len, m, F) {
        dashes(add, r, len, m, 0.1, 0.25, 0.6);
        along(r, len, 0.3 * F, 0.6 * F, x => add(x, r() < 0.5
          ? [L([0, 0], [0, -26], [8, -26], [8, 0]), L([8, -18], [30, -18], [30, 0]), arc(19, -18, 8, 9, PI, TAU, 14), L([19, -27], [19, -33]), L([2.5, -26], [4, -40], [5.5, -26])]
          : [L([0, 0], [0, -12], [14, -12]), L([14, 0], [14, -30], [17, -44], [20, -30], [20, 0]), L([20, -14], [44, -14], [44, 0]), fade(L([14, -30], [20, -30]), 0.6)], { z: 900 }));
      },
      mid(r, add, len, m, F) {
        for (let x = rr(r, 0, 0.2) * F; x < len; ) {
          const n = 2 + Math.floor(r() * 4);
          for (let i = 0; i < n && x < len; i++) {
            const w = rr(r, 7, 11), hg = rr(r, 5, 8.5), rf = rr(r, 3, 4.6), cw = w / 2, gable = r() < 0.5, ch = rr(r, -cw * 0.5, cw * 0.4), top = -hg - rf * (gable ? 0.55 : 1);
            const parts = gable ? [L([-cw, 0], [-cw, -hg], [0, -hg - rf], [cw, -hg], [cw, 0])] : [L([-cw, 0], [-cw, -hg]), L([cw, 0], [cw, -hg]), L([-cw - 0.4, -hg], [-cw + 1.2, -hg - rf], [cw - 1.2, -hg - rf], [cw + 0.4, -hg], [-cw - 0.4, -hg])];
            parts.push(L([ch, top], [ch, top - 1.6], [ch + 0.9, top - 1.6], [ch + 0.9, top + 0.3]));
            add(x + cw / m, parts, { hull: [[[-cw, 0], [-cw, -hg], gable ? [0, -hg - rf] : [-cw + 1.2, -hg - rf], gable ? [0, -hg - rf] : [cw - 1.2, -hg - rf], [cw, -hg], [cw, 0]]], live: r() < 0.4 ? t => [wisp(t, ch + 0.45, top - 1.8, 1.4)] : null });
            x += (w + rr(r, 0.2, 1.2)) / m;
          }
          const tx = x + 4 / m;
          if (r() < 0.45) add(tx, [L([-1.6, 0], [-1.6, -11], [0, -15.5], [1.6, -11], [1.6, 0]), L([-1.9, -11], [1.9, -11]), fade(arc(0, -8, 0.6, 0.9, PI, TAU, 8), 0.7), L([0, -15.5], [0, -16.6])], { hull: [[[-1.6, 0], [-1.6, -11], [0, -15.5], [1.6, -11], [1.6, 0]]] });
          else add(tx, [L([0, 0], [0, -3]), ...lobe(-0.5, -4.2, 3.2)], { hull: [lobeHull(-0.5, -4.2, 3.2)] });
          x += rr(r, 0.1, 0.32) * F;
        }
      },
      near(r, add, len, m, F) {
        along(r, len, 0.9 * F, 1.6 * F, x => add(x, [L([0, 0], [0, -4.6]), S([0, -4.6], [0.1, -5.1], [0.7, -5.15]), ell(0.9, -4.95, 0.22, 0.3, 10)]));
        dashes(add, r, len, m, 0.05, 0.14, 0.6, -0.9);
      },
    },
    winter: {
      far(r, add, len, m, F) {
        along(r, len, 0.3 * F, 0.5 * F, x => { const w = rr(r, 700, 1200), hg = rr(r, 70, 150); add(x, [S([0, 0], [0.25 * w, -0.7 * hg], [0.5 * w, -hg], [0.78 * w, -0.5 * hg], [w, 0]), fade(S([0.3 * w, -0.45 * hg], [0.5 * w, -0.62 * hg], [0.7 * w, -0.38 * hg]), 0.5)]); });
        dashes(add, r, len, m, 0.15, 0.3, 0.6);
      },
      mid(r, add, len, m, F) {
        along(r, len, 0.22 * F, 0.52 * F, x => {
          const q = r(), dy = rr(r, 0, 5);
          if (q < 0.6) { const n = 1 + Math.floor(r() * 3); for (let i = 0; i < n; i++) { const hg = rr(r, 8, 14); add(x + (i * 5) / m, pine(hg), { hull: pineHull(hg), dy: dy + i * 0.7 }); } }
          else if (q < 0.8) add(x, [L([-4, 0], [-4, -3.2]), L([4, 0], [4, -3.2]), S([-4.8, -3], [-2.4, -4.6], [0, -6.2]), S([0, -6.2], [2.4, -4.6], [4.8, -3]), fade(S([-4.3, -3.5], [-2.2, -5], [0, -6.5], [2.2, -5], [4.3, -3.5]), 0.6), L([2, -5.2], [2, -7.2], [2.9, -7.2], [2.9, -4.6])], { dy, hull: [[[-4, 0], [-4.8, -3], [0, -6.2], [4.8, -3], [4, 0]]], live: t => [wisp(t, 2.45, -7.4, 1.5)] });
          else add(x, [ell(0, 0, 13, 1.6, 30), fade(S([-6, 0.2], [0, -0.3], [5, 0.3]), 0.5)], { dy: dy + 5 });
        });
      },
      near(r, add, len, m, F) {
        along(r, len, 0.7 * F, 1.5 * F, x => { const hg = rr(r, 8.5, 11); add(x, pine(hg, hg * 0.3), { hull: pineHull(hg, hg * 0.3) }); });
        along(r, len, 0.4 * F, 0.5 * F, x => add(x, [L([0, 0], [0, -1.3]), arc(0, -1.3, 0.22, 0.2, PI, TAU, 6), fade(S([0, -0.9], [(0.45 * F * m) / 2, -0.6], [0.45 * F * m, -0.9]), 0.5)], { dy: 0.6 }));
      },
    },
    coast: {
      far(r, add, len, m, F) {
        dashes(add, r, len, m, 0.3, 0.55, 0.85);
        along(r, len, 0.5 * F, 0.9 * F, x => add(x, r() < 0.5 ? [S([0, 0], [40, -16], [90, -22], [150, -14], [200, 0]), L([84, -22], [86, -62], [94, -62], [96, -22]), L([82, -62], [98, -62]), L([86, -62], [86, -70], [94, -70], [94, -62]), L([85, -70], [90, -76], [95, -70])] : ferry.still, { z: 1500 }));
      },
      mid(r, add, len, m, F) {
        along(r, len, 0.3 * F, 0.7 * F, x => add(x, r() < 0.6 ? sailboat.still : fishingBoat.still, { dy: rr(r, 2, 16) }));
        along(r, len, 0.08 * F, 0.22 * F, x => add(x, [fade(S([0, 0], [2.5, -0.4], [5, 0], [7.5, 0.3], [10, 0]), 0.55)], { dy: rr(r, 3, 26) }));
        along(r, len, 0.5 * F, 1.1 * F, x => { const ph = r() * 9, hg = rr(r, 8, 18); add(x, [], { live: t => [gullM(0, -hg, flapOf(t, ph), 1.6), gullM(-3, -hg - 1.2, flapOf(t, ph + 1.3), 1.6)] }); });
      },
      near(r, add, len, m, F) {
        along(r, len, 0.35 * F, 0.9 * F, x => add(x, [...tuftM(0, 0, 1.5), ...tuftM(0.6, 0, 1.1)], { dy: rr(r, 0.4, 1.4) }));
        along(r, len, 0.6 * F, 0.7 * F, x => add(x, [L([0, 0], [0.15, -1.4]), fade(S([0.15, -1.1], [(0.65 * F * m) / 2, -0.8], [0.65 * F * m, -1.1]), 0.5)], { dy: 0.5 }));
      },
    },
  };
  const LAYERS = [{ key: "far", v: 0.012, z: 1500, dyK: 1, tone: 0.75 }, { key: "mid", v: 0.034, z: 85, dyK: 0.5, tone: 0.95 }, { key: "near", v: 0.085, z: 45, dyK: 1, tone: 1 }];

  function landJourney(s, G, tArr, ROUTE) {
    const F = G.F, hC = 4, order = k => ROUTE[((k % ROUTE.length) + ROUTE.length) % ROUTE.length];
    const start = k => (k <= 0 ? tArr - 400 + k * 1e4 : tArr + 50 + (k - 1) * 58);
    const layers = LAYERS.map((Ly, li) => {
      const v = Ly.v * F, segs = new Map();
      const seg = k => {
        if (!segs.has(k)) {
          const t0 = k === 0 ? tArr - 400 : start(k), len = v * (start(k + 1) - t0), feats = [], r = mulberry(1000 + k * 37 + li * 7);
          LANDS[order(k)][Ly.key](r, (at, parts, o = {}) => feats.push({ at, parts, ...o }), len, Ly.z / F, F);
          segs.set(k, { t0, feats });
        }
        return segs.get(k);
      };
      return (t, parts, hull) => {
        let k = 0;
        while (start(k + 1) < t) k++;
        for (let j = Math.max(0, k - 4); j <= k; j++) {
          const sg = seg(j);
          for (const f of sg.feats) {
            const z = f.z ?? Ly.z, kk = F / z, x = G.W - (v * (t - sg.t0) - f.at);
            if (x > G.W + 40 || x < -1.3 * F) continue;
            const y = G.hor + (hC * F) / Ly.z + (f.dy ?? 0) * kk * Ly.dyK, put = ([a, b]) => [x + a * kk, y + b * kk];
            for (const c of f.live ? [...f.parts, ...f.live(t)] : f.parts) parts.push({ pts: c.pts.map(put), a: c.a });
            if (f.hull) for (const poly of f.hull) hull.push(poly.map(put));
          }
        }
      };
    });
    return { layers, start, order };
  }

  const LOCO = (() => {
    const still = slips([
      ell(0, -2.1, 0.82, 0.82, 44), fade(ell(0, -2.1, 0.6, 0.6, 36), 0.6), ell(0, -2.1, 0.06, 0.06, 8),
      L([-1.4, -1.25], [1.4, -1.25]), L([-1.4, -1.0], [1.4, -1.0]), L([-1.4, -1.25], [-1.4, -1.0]), L([1.4, -1.25], [1.4, -1.0]),
      L([-1.3, -1.0], [-0.25, -0.12]), L([1.3, -1.0], [0.25, -0.12]), L([-0.25, -0.12], [0.25, -0.12]),
      fade(L([-0.78, -1.0], [-0.12, -0.12]), 0.6), fade(L([-0.26, -1.0], [-0.04, -0.12]), 0.6), fade(L([0.26, -1.0], [0.04, -0.12]), 0.6), fade(L([0.78, -1.0], [0.12, -0.12]), 0.6),
      ...rect(-0.27, -3.5, 0.54, 0.56), ell(0, -3.22, 0.17, 0.17, 18),
      S([-0.14, -3.5], [-0.16, -3.8], [-0.42, -4.3], [-0.42, -4.5]), S([0.14, -3.5], [0.16, -3.8], [0.42, -4.3], [0.42, -4.5]), L([-0.42, -4.5], [0.42, -4.5]),
      L([-1.45, -1.25], [-1.45, -3.22]), L([1.45, -1.25], [1.45, -3.22]),
      S([-1.6, -3.2], [-0.9, -3.5], [-0.3, -3.6]), S([1.6, -3.2], [0.9, -3.5], [0.3, -3.6]),
      fade(L([-1.28, -2.45], [-1.28, -3.0], [-0.92, -3.05], [-0.92, -2.6]), 0.7), fade(L([1.28, -2.45], [1.28, -3.0], [0.92, -3.05], [0.92, -2.6]), 0.7),
      ell(-1.1, -1.55, 0.25, 0.25, 16), ell(1.1, -1.55, 0.25, 0.25, 16),
      L([-0.72, -0.5], [-0.72, 0]), L([0.72, -0.5], [0.72, 0]),
    ], 101, 0.05);
    const circle = arc(0, -2.1, 0.82, 0.82, 0, TAU, 24).pts;
    const hull = [
      [[-1.6, -3.2], [-0.9, -3.5], [-0.3, -3.6], [0.3, -3.6], [0.9, -3.5], [1.6, -3.2], [1.45, -3.2], [1.45, -1.0], [1.3, -1.0], [0.25, -0.12], [-0.25, -0.12], [-1.3, -1.0], [-1.45, -1.0], [-1.45, -3.2]],
      circle, [[-0.27, -2.9], [-0.27, -3.5], [-0.14, -3.5], [-0.42, -4.3], [-0.42, -4.5], [0.42, -4.5], [0.42, -4.3], [0.14, -3.5], [0.27, -3.5], [0.27, -2.9]],
      [[-0.78, -0.5], [-0.66, -0.5], [-0.66, 0], [-0.78, 0]], [[0.78, -0.5], [0.66, -0.5], [0.66, 0], [0.78, 0]],
    ];
    function live(t, stopped, run) {
      const out = [...still], rise = lerp(1.25, 0.8, run);
      for (const j of [0, 1, 2]) out.push(fade({ pts: catmull(Array.from({ length: 6 }, (_, i) => [i * i * 0.1 + i * 0.1 + 0.25 * Math.sin(t * 0.6 - i * 0.7 + j * 2.1) * (i / 5) + (j - 1) * 0.12 * i, -4.6 - i * rise * 0.62 - j * 0.3])) }, 0.6 - j * 0.15));
      if (stopped > 0) {
        for (const sd of [-1, 1]) for (const j of [0, 1]) {
          const p = frac(t / 3.4 + j * 0.5 + (sd > 0 ? 0.25 : 0)), rad = 0.2 + 0.55 * p;
          out.push(fade(arc(sd * (1.45 + 0.9 * p), -1.4 - 0.35 * p, rad, rad * 0.8, Math.PI * 0.9, Math.PI * 2.2, 14), (1 - p) * 0.6 * stopped));
        }
        const sw = 0.5 * Math.sin(t * 2.6) * stopped;
        out.push(arc(-0.62, -3.05, 0.11, 0.15, Math.PI, TAU, 10), L([-0.74, -3.05], [-0.5, -3.05]), L([-0.62, -3.05], [-0.62 + 0.1 * Math.sin(sw), -2.95]));
      }
      return out;
    }
    return { still, live, hull };
  })();

  LANDS.halt = LANDS.winter;
  LANDS.valley = {
    far(r, add, len, m, F) {
      dashes(add, r, len, m, 0.2, 0.4, 0.7);
      along(r, len, 0.3 * F, 0.5 * F, x => { const w = rr(r, 600, 1100), hg = rr(r, 80, 150); add(x, [S([0, 0], [0.2 * w, -0.6 * hg], [0.45 * w, -hg], [0.75 * w, -0.7 * hg], [w, 0]), fade(S([0.2 * w, -0.3 * hg], [0.5 * w, -0.5 * hg], [0.8 * w, -0.3 * hg]), 0.6), fade(S([0.3 * w, -0.15 * hg], [0.55 * w, -0.3 * hg], [0.7 * w, -0.15 * hg]), 0.5)]); });
    },
    mid(r, add, len, m, F) {
      along(r, len, 0.25 * F, 0.6 * F, x => {
        const q = r(), dy = rr(r, 1, 8);
        if (q < 0.5) { const t = blossomTree(rr(r, 6, 10), Math.floor(r() * 1e5)); add(x, t.still, { dy, hull: t.hull }); }
        else if (q < 0.75) add(x, [L([-4, 0], [-4, -2.8]), L([4, 0], [4, -2.8]), L([-4.4, -2.7], [0, -5.2]), L([0, -5.2], [4.4, -2.7]), L([-4.4, -2.7], [4.4, -2.7]), ...rect(-2.6, -2.0, 1.2, 1.0), L([-0.4, 0], [-0.4, -1.7]), L([-0.4, -1.7], [0.6, -1.7]), L([0.6, -1.7], [0.6, 0]), L([1.8, -4.3], [1.8, -5.6]), L([2.4, -3.9], [2.4, -5.6]), L([1.7, -5.6], [2.5, -5.6])], { dy, hull: [[[-4, 0], [-4, -2.7], [-4.4, -2.7], [0, -5.2], [4.4, -2.7], [4, -2.7], [4, 0]]], live: t => [wisp(t, 2.1, -5.8, 1.4)] });
        else add(x, [fade(S([0, 0], [4, -0.4], [8, 0], [12, 0.3], [16, 0]), 0.55), fade(S([2, 1.5], [7, 1.2], [13, 1.6]), 0.45)], { dy: dy + 6 });
      });
    },
    near(r, add, len, m, F) {
      along(r, len, 0.45 * F, 1.0 * F, x => { const t = blossomTree(rr(r, 7, 10), Math.floor(r() * 1e5)); add(x, t.still, { hull: t.hull, dy: rr(r, 1, 4) }); });
      along(r, len, 0.3 * F, 0.7 * F, x => add(x, tuftM(0, 0, 1.2), { dy: rr(r, 0.3, 1.2) }));
    },
  };
  LANDS.polder = {
    far(r, add, len, m, F) {
      dashes(add, r, len, m, 0.2, 0.4, 0.7);
      along(r, len, 0.5 * F, 0.9 * F, x => { const hh = rr(r, 70, 95), a0 = rr(r, 0, 2); add(x, [L([0, 0], [0, -hh]), ...[0, 1, 2].map(i => { const a = a0 + (i * TAU) / 3; return L([0, -hh], [Math.cos(a) * hh * 0.5, -hh + Math.sin(a) * hh * 0.5]); })]); });
    },
    mid(r, add, len, m, F) {
      along(r, len, 0.2 * F, 0.5 * F, x => {
        const q = r(), dy = rr(r, 0, 4);
        if (q < 0.55) { const t = poplar(rr(r, 10, 15), Math.floor(r() * 1e5)); add(x, t.still, { dy, hull: t.hull }); }
        else if (q < 0.8) add(x, [L([-5, 0], [-5, -3.6]), L([5, 0], [5, -3.6]), L([-5.2, -3.6], [0, -6.2]), L([0, -6.2], [5.2, -3.6]), L([-1.6, 0], [-1.6, -2.4]), L([-1.6, -2.4], [1.6, -2.4]), L([1.6, -2.4], [1.6, 0])], { dy, hull: [[[-5, 0], [-5, -3.6], [-5.2, -3.6], [0, -6.2], [5.2, -3.6], [5, -3.6], [5, 0]]] });
        else add(x, [fade(S([0, 0], [6, -0.3], [12, 0], [18, 0.2]), 0.55), fade(S([3, 1.6], [10, 1.4], [17, 1.7]), 0.45)], { dy: dy + 5 });
      });
    },
    near(r, add, len, m, F) {
      for (let x = 0.3 * F; x < len; x += 0.95 * F) add(x, catMast(7.5, 2.4, -1));
      along(r, len, 0.3 * F, 0.8 * F, x => add(x, tuftM(0, 0, 0.9), { dy: rr(r, 0.2, 1.2) }));
    },
  };

  const THING_SETS = [
    [
      slips([L([-2.8, 0], [2.8, 0]), L([-2.8, 0], [-2.6, -0.6]), L([-2.6, -0.6], [2.6, -0.6]), L([2.6, -0.6], [2.8, 0]), fade(L([0, 0], [0, -0.6]), 0.7), L([-2.5, -0.6], [-2.1, -1.1]), L([-2.1, -1.1], [2.2, -1.1]), L([2.2, -1.1], [2.6, -0.6]), fade(L([-1.6, -0.85], [-0.3, -0.85]), 0.6)], 311, 0.1),
      slips([{ pts: catmull([[-1.7, 0], [-1.8, -2.6], [-0.9, -3.9], [0.9, -3.9], [1.8, -2.6], [1.7, 0]], true) }, S([-1.8, -2.6], [0, -2.2], [1.8, -2.6]), ...rect(-1.0, -1.7, 2.0, 1.2), arc(0, -3.9, 0.7, 0.6, PI, TAU, 8), fade(L([-1.7, -0.4], [1.7, -0.4]), 0.5)], 312, 0.1),
      { parts: slips([L([-0.8, -2.4], [-0.6, 0]), L([0.8, -2.4], [0.6, 0]), L([-0.6, 0], [0.6, 0]), L([-1, -2.4], [1, -2.4]), L([-0.85, -2.4], [-0.8, -2.8]), L([0.85, -2.4], [0.8, -2.8]), L([-0.8, -2.8], [0.8, -2.8]), fade(L([-0.75, -1.5], [0.75, -1.5]), 0.6), fade(L([-0.68, -0.7], [0.68, -0.7]), 0.6)], 313, 0.08), steam: [0, -3.1] },
    ],
    [
      slips([...rect(-3.2, -3.6, 6.4, 3.6), S([-1, -3.6], [-0.8, -4.5], [0.8, -4.5], [1, -3.6]), L([-2, -3.6], [-2, 0]), L([2, -3.6], [2, 0]), ell(-0.4, -2.9, 0.15, 0.15, 6), ell(0.4, -2.9, 0.15, 0.15, 6), fade(L([-3.2, -1.8], [3.2, -1.8]), 0.5)], 321, 0.1),
      slips([ell(0, -3.2, 2.2, 0.6, 20), L([-2.2, -3.2], [-2.2, -0.4]), L([2.2, -3.2], [2.2, -0.4]), S([-2.2, -0.4], [0, 0.2], [2.2, -0.4]), fade(S([-2.2, -2.1], [0, -1.6], [2.2, -2.1]), 0.5), S([-0.5, -3.7], [0, -4.3], [0.5, -3.7])], 322, 0.1),
      slips([S([-3, 0], [-2.8, -1.4], [-1.2, -2.4], [1.2, -2.4], [2.6, -1.2], [3, 0]), L([-3, 0], [3, 0]), fade(S([-1.8, -0.2], [-1.2, -1.2], [-0.8, -2.2]), 0.6), fade(S([0.8, -0.2], [1.2, -1.2], [1.6, -2.1]), 0.6)], 323, 0.1),
      slips([...rect(-1.3, -0.9, 2.6, 0.9), L([-1.3, -0.9], [-1.0, -2.8]), L([1.3, -0.9], [1.0, -2.8]), S([-1.0, -2.8], [0, -3.5], [1.0, -2.8]), S([-0.5, -3.3], [0, -4.4], [0.5, -3.3]), L([-1.0, -2.0], [1.0, -2.0]), ell(0, -1.5, 0.35, 0.35, 8)], 324, 0.1),
    ],
    [
      slips([{ pts: catmull([[-3, -0.2], [-3.1, -1.5], [-1.5, -2.1], [1.5, -2.1], [3.1, -1.5], [3, -0.2]], true) }, fade(S([-1.4, -1.3], [0, -1.0], [1.4, -1.3]), 0.6)], 331, 0.1),
      slips([...rect(-3, -1, 6, 1), ...rect(-2.6, -2, 5.4, 1), ...rect(-2.9, -2.9, 5.2, 0.9), fade(L([-2.2, -1.5], [1.6, -1.5]), 0.5)], 332, 0.1),
      { parts: slips([L([-0.7, -3], [-0.55, 0]), L([0.7, -3], [0.55, 0]), L([-0.55, 0], [0.55, 0]), L([-0.8, -3], [0.8, -3]), S([0.75, -2.6], [1.6, -2.4], [1.5, -1.1], [0.65, -0.9]), L([0, -3.5], [0.5, -0.8])], 333, 0.08), steam: [0, -3.4] },
      slips([S([-3, -0.3], [-1.5, -1.0], [0, -0.5]), S([0, -0.5], [1.5, -1.0], [3, -0.3]), L([-3, -0.3], [-3, 0.2]), L([-3, 0.2], [0, 0.45]), L([0, 0.45], [3, 0.2]), L([3, 0.2], [3, -0.3]), fade(L([0, -0.5], [0, 0.45]), 0.7)], 334, 0.1),
    ],
  ].map(set => set.map(t => (t.parts ? t : { parts: t })));

  function wagonG(g) {
    const p = g.portrait, F = g.F, W = g.W, H = g.H, cx = W / 2;
    const top = (p ? 0.535 : 0.27) * H, sill = (p ? 0.735 : 0.62) * H, ww = (p ? 0.38 : 0.56) * F, pil = 0.07 * F, pitch = ww + pil, hh = sill - top, rad = 0.018 * F;
    const back = sill + (p ? 0.03 : 0.045) * H, seat = (p ? 0.865 : 0.8) * H, front = seat + (p ? 0.022 : 0.03) * H, floor = (p ? 0.945 : 0.93) * H, cor = top - (p ? 0.035 : 0.055) * H;
    const n = Math.ceil((W / 2 + ww / 2) / pitch), wins = Array.from({ length: 2 * n + 1 }, (_, i) => cx + (i - n) * pitch - ww / 2);
    const slots = wins.flatMap(x0 => [x0 + ww * 0.17, x0 + ww * 0.5, x0 + ww * 0.83]).filter(x => x > 0.06 * W && x < 0.94 * W);
    return { p, F, W, H, cx, top, sill, ww, hh, rad, pil, pitch, back, seat, front, floor, cor, n, wins, slots, hor: top + 0.56 * hh };
  }

  const arcPts = (cx, cy, rx, ry, a0, a1, n) => Array.from({ length: n + 1 }, (_, i) => { const a = a0 + ((a1 - a0) * i) / n; return [cx + Math.cos(a) * rx, cy + Math.sin(a) * ry]; });
  function resample(poly, n) {
    const cum = [0];
    for (let i = 1; i < poly.length; i++) cum.push(cum[i - 1] + Math.hypot(poly[i][0] - poly[i - 1][0], poly[i][1] - poly[i - 1][1]));
    const total = cum.at(-1), out = [];
    let j = 1;
    for (let i = 0; i < n; i++) {
      const d = (total * i) / n;
      while (j < poly.length - 1 && cum[j] < d) j++;
      const f = (d - cum[j - 1]) / (cum[j] - cum[j - 1] || 1);
      out.push([lerp(poly[j - 1][0], poly[j][0], f), lerp(poly[j - 1][1], poly[j][1], f)]);
    }
    return out;
  }
  function outlineOf(G, i, k) {
    const x0 = G.wins[i], x1 = x0 + G.ww, xm = x0 + G.ww / 2, { top, sill, hh, rad } = G;
    let pts;
    if (k === 0) pts = [[xm, top], ...arcPts(x1 - rad, top + rad, rad, rad, -PI / 2, 0, 5), ...arcPts(x1 - rad, sill - rad, rad, rad, 0, PI / 2, 5), ...arcPts(x0 + rad, sill - rad, rad, rad, PI / 2, PI, 5), ...arcPts(x0 + rad, top + rad, rad, rad, PI, PI * 1.5, 5), [xm, top]];
    else if (k === 1) { const rise = Math.min(G.ww * 0.5, hh * 0.42); pts = [[xm, top], ...arcPts(xm, top + rise, G.ww / 2, rise, -PI / 2, 0, 16), ...arcPts(x1 - rad, sill - rad, rad, rad, 0, PI / 2, 5), ...arcPts(x0 + rad, sill - rad, rad, rad, PI / 2, PI, 5), ...arcPts(xm, top + rise, G.ww / 2, rise, PI, PI * 1.5, 16)]; }
    else { const c = 0.14 * G.ww, d = 0.24 * hh; pts = [[xm, top], [x1 - c, top], [x1, top + d], ...arcPts(x1 - rad, sill - rad, rad, rad, 0, PI / 2, 5), ...arcPts(x0 + rad, sill - rad, rad, rad, PI / 2, PI, 5), [x0, top + d], [x0 + c, top], [xm, top]]; }
    return resample(pts, 72);
  }

  function winParts(G, i, k) {
    const x0 = G.wins[i], x1 = x0 + G.ww, { F, top, sill, hh } = G, poly = outlineOf(G, i, k);
    const rise = Math.min(G.ww * 0.5, hh * 0.42);
    const parts = [{ pts: [...poly, poly[0]], closed: true }, L([x0 - 0.012 * F, sill + 0.014 * F], [x1 + 0.012 * F, sill + 0.014 * F])];
    if (k === 0) parts.push(fade(L([x0, top + 0.17 * hh], [x1, top + 0.17 * hh]), 0.6));
    else if (k === 1) parts.push(fade(L([x0, top + rise + 0.05 * hh], [x1, top + rise + 0.05 * hh]), 0.6));
    else parts.push(fade(L([x0 + 0.2 * G.ww, top + 0.3 * hh], [x1 - 0.2 * G.ww, top + 0.3 * hh]), 0.5), L([x0 - 0.02 * F, sill + 0.026 * F], [x1 + 0.02 * F, sill + 0.026 * F]));
    return slips(parts, i * 31 + k * 7 + 3, 0.004 * F).map(c => ({ ...c, len: plen(c.pts) }));
  }

  function lampSpots(G) { return G.wins.map(x0 => [x0 - G.pil / 2, G.top + 0.2 * G.hh]); }

  function lampParts(G, idx, k) {
    const F = G.F, parts = [];
    for (const i of idx) {
      const [xp, yl] = lampSpots(G)[i];
      if (k === 0) parts.push(L([xp, yl + 0.05 * F], [xp, yl + 0.018 * F]), ell(xp, yl, 0.011 * F, 0.014 * F, 12), arc(xp, yl - 0.004 * F, 0.024 * F, 0.016 * F, PI * 1.1, PI * 1.9, 8));
      else if (k === 1) parts.push(L([xp, G.cor], [xp, yl - 0.04 * F]), { pts: [[xp - 0.013 * F, yl - 0.026 * F], [xp + 0.013 * F, yl - 0.026 * F], [xp + 0.017 * F, yl + 0.024 * F], [xp - 0.017 * F, yl + 0.024 * F], [xp - 0.013 * F, yl - 0.026 * F]] }, L([xp - 0.015 * F, yl - 0.026 * F], [xp, yl - 0.04 * F]), L([xp + 0.015 * F, yl - 0.026 * F], [xp, yl - 0.04 * F]), ell(xp, yl, 0.006 * F, 0.009 * F, 8));
      else parts.push(L([xp, yl + 0.03 * F], [xp, yl + 0.075 * F]), arc(xp, yl + 0.012 * F, 0.022 * F, 0.022 * F, PI, TAU, 8), L([xp - 0.022 * F, yl + 0.012 * F], [xp + 0.022 * F, yl + 0.012 * F]), ...[-0.5, 0, 0.5].map(a => fade(L([xp + Math.sin(a) * 0.03 * F, yl - Math.cos(a) * 0.026 * F], [xp + Math.sin(a) * 0.044 * F, yl - Math.cos(a) * 0.04 * F]), 0.6)));
    }
    return parts.map(c => ({ ...c, len: plen(c.pts) }));
  }

  function lampLive(G, idx, k, t) {
    const F = G.F, out = [];
    for (const i of idx) {
      const [xp, yl] = lampSpots(G)[i], f = 0.5 + 0.5 * Math.sin(t * (1.1 + 0.13 * i) + i), r0 = (k === 1 ? 0.024 : 0.02) * F, r1 = (k === 1 ? 0.04 : 0.03) * F;
      for (let j = 0; j < 3; j++) { const a = -PI / 2 + (j - 1) * 0.9 + (k === 2 ? 0 : 0), cy = k === 2 ? yl + 0.02 * F : yl; out.push({ pts: [[xp + Math.cos(a) * r0, cy + Math.sin(a) * r0], [xp + Math.cos(a) * r1, cy + Math.sin(a) * r1]], a: 0.25 + 0.3 * f }); }
    }
    return out;
  }

  function benchParts(G, k) {
    const { F, W, H, cx, pitch, back, seat, front, floor, wins, pil, ww } = G, parts = [];
    const n = Math.ceil(W / (pitch / 2)) + 4;
    const row = (y, a, bow = 0) => { for (let j = -n; j <= n; j++) { const xa = cx + (j * pitch) / 2, xb = xa + pitch / 2; if (xb < -20 || xa > W + 20) continue; parts.push(fade(S([xa, y], [(xa + xb) / 2, y - bow], [xb, y]), a)); } };
    if (k === 0) {
      row(back, 1, 0.004 * F); row(seat, 0.9); row(front, 0.6);
      for (const x0 of wins) {
        const xp = x0 - pil / 2;
        parts.push(S([xp - 0.022 * F, seat], [xp - 0.025 * F, lerp(back, seat, 0.4)], [xp, lerp(back, seat, 0.3)], [xp + 0.025 * F, lerp(back, seat, 0.4)], [xp + 0.022 * F, seat]), L([xp - 0.016 * F, front], [xp - 0.013 * F, floor]), L([xp + 0.016 * F, front], [xp + 0.013 * F, floor]));
        for (const f of [1 / 3, 2 / 3]) parts.push(fade(L([x0 + ww * f, back + 0.012 * H], [x0 + ww * f, seat - 0.008 * H]), 0.4));
      }
    } else if (k === 1) {
      row(back, 1); row(back + 0.016 * H, 0.65); row(seat, 1); row(front, 0.6);
      for (const x0 of wins) { const xp = x0 - pil / 2; parts.push(L([xp - 0.007 * F, back], [xp - 0.007 * F, seat]), L([xp + 0.007 * F, back], [xp + 0.007 * F, seat]), L([xp - 0.013 * F, back], [xp + 0.013 * F, back]), L([xp, front], [xp, floor])); }
    } else {
      row(front, 0.45);
      for (const x0 of wins) {
        const xm = x0 + ww / 2, bt = back - 0.03 * H, hw = 0.07 * F, cw = 0.09 * F, arm = 0.1 * F;
        parts.push({ pts: [[xm - hw, seat], [xm - hw, bt + 0.035 * H], [xm - hw * 0.8, bt], [xm + hw * 0.8, bt], [xm + hw, bt + 0.035 * H], [xm + hw, seat]] });
        parts.push(fade(L([xm - hw * 0.75, bt + 0.03 * H], [xm + hw * 0.75, bt + 0.03 * H]), 0.5));
        parts.push({ pts: [[xm - cw, seat], [xm - cw, seat + 0.022 * H], [xm + cw, seat + 0.022 * H], [xm + cw, seat], [xm - cw, seat]] });
        parts.push(L([xm - arm, seat - 0.05 * H], [xm - arm, seat + 0.022 * H]), L([xm + arm, seat - 0.05 * H], [xm + arm, seat + 0.022 * H]), L([xm - arm - 0.012 * F, seat - 0.05 * H], [xm - arm + 0.012 * F, seat - 0.05 * H]), L([xm + arm - 0.012 * F, seat - 0.05 * H], [xm + arm + 0.012 * F, seat - 0.05 * H]));
        parts.push(L([xm, seat + 0.022 * H], [xm, floor]), L([xm - 0.04 * F, floor], [xm + 0.04 * F, floor]));
      }
    }
    return parts.map(c => ({ ...c, len: plen(c.pts) }));
  }

  function curtainParts(G, k, idx) {
    const { F, top, hh, ww, wins } = G, parts = [];
    for (const x0 of idx.map(i => wins[i])) {
      const x1 = x0 + ww, xm = x0 + ww / 2;
      if (k === 1) parts.push(S([x0, top + 0.01 * hh], [xm, top + 0.05 * hh], [x1, top + 0.01 * hh]), S([x0 + 0.01 * ww, top + 0.03 * hh], [x0 + 0.03 * ww, top + 0.28 * hh], [x0 + 0.09 * ww, top + 0.46 * hh]), S([x1 - 0.01 * ww, top + 0.03 * hh], [x1 - 0.03 * ww, top + 0.28 * hh], [x1 - 0.09 * ww, top + 0.46 * hh]), fade(L([x0 + 0.05 * ww, top + 0.4 * hh], [x0 + 0.13 * ww, top + 0.44 * hh]), 0.7), fade(L([x1 - 0.05 * ww, top + 0.4 * hh], [x1 - 0.13 * ww, top + 0.44 * hh]), 0.7));
      else parts.push(L([x0 + 0.04 * ww, top + 0.025 * hh], [x1 - 0.04 * ww, top + 0.025 * hh]), L([x0 + 0.04 * ww, top + 0.065 * hh], [x1 - 0.04 * ww, top + 0.065 * hh]), L([xm, top + 0.065 * hh], [xm, top + 0.12 * hh]), ell(xm, top + 0.135 * hh, 0.006 * F, 0.008 * F, 8));
    }
    return slips(parts, 77 + k + idx[0], 0.003 * F).map(c => ({ ...c, len: plen(c.pts) }));
  }

  function rackParts(G, k, t = null) {
    const { F, W, H, top, cor, wins, ww, pil } = G, parts = [], y1 = cor + 0.02 * H;
    if (k === 1) {
      parts.push(L([-20, y1], [W + 20, y1]), fade(L([-20, y1 + 0.014 * H], [W + 20, y1 + 0.014 * H]), 0.7));
      for (const x0 of wins) { const xp = x0 - pil / 2; parts.push(L([xp, cor], [xp, y1 + 0.014 * H]), L([xp + ww * 0.5 + pil / 2, cor], [xp + ww * 0.5 + pil / 2, y1 + 0.014 * H])); }
    } else {
      parts.push(L([-20, y1], [W + 20, y1]));
      for (const x0 of wins) for (const f of [0.3, 0.7]) {
        const x = x0 + ww * f, sw = t == null ? 0 : Math.sin(t * 1.3 + x * 0.01) * 0.004 * F, len = 0.034 * F;
        parts.push(L([x, y1], [x + sw, y1 + len]), ell(x + sw * 1.3, y1 + len + 0.016 * F, 0.008 * F, 0.018 * F, 10));
      }
    }
    return parts.map(c => ({ ...c, len: plen(c.pts) }));
  }

  function shellParts(G) {
    const { F, W, H, cx, pitch, cor, floor } = G, parts = [], n = Math.ceil(W / (pitch / 2)) + 4;
    const row = (y, a) => { for (let j = -n; j <= n; j++) { const xa = cx + (j * pitch) / 2, xb = xa + pitch / 2; if (xb < -20 || xa > W + 20) continue; parts.push(fade(S([xa, y], [(xa + xb) / 2, y], [xb, y]), a)); } };
    row(cor, 1); row(cor - 0.012 * H, 0.5); row(floor, 0.9);
    return parts.map(c => ({ ...c, len: plen(c.pts) }));
  }

  function buildWagon(s, tArr, first) {
    const g = s.g, G = wagonG(g), F = G.F, route = [first, ...["valley", "polder", "halt", "lake", "town", "coast"].filter(k => k !== first)];
    const J = landJourney(s, G, tArr, route), layers = J.layers, dur = 24, N = G.wins.length;
    const polys = G.wins.map((_, i) => [0, 1, 2].map(k => outlineOf(G, i, k)));
    const st = { G, J, ready: tArr + dur, win: G.wins.map(() => ({ k: 0, prev: 0, t0: -1e9 })), k: { win: 0, lamp: 0, curtain: 0, bench: 0, rack: 0 }, cur: {}, opi: 0 };
    s.cw = st;
    const rMax = Math.hypot(G.W / 2 / 1.7, Math.max(G.hor, G.H - G.hor)) + 0.03 * F;
    const grow = t => { const u = clamp01((t - tArr) / dur); return { u, rho: rMax * Math.pow(u, 1.1), ax: 1.7 + 3.6 * Math.pow(1 - u, 4) }; };
    const sway = t => [0.0012 * F * Math.sin(t * 0.9), 0.0007 * F * Math.sin(t * 1.7) + 0.0006 * F * Math.max(0, Math.sin(t * 4.4)) ** 8];
    const dist = (x, y, ax) => Math.hypot((x - G.cx) / ax, y - G.hor);
    const polyNow = (i, t) => {
      const w = st.win[i], u = clamp01((t - w.t0) / 3);
      if (u >= 1) return polys[i][w.k];
      const a = polys[i][w.prev], b = polys[i][w.k], e = ease(u);
      return a.map((p, j) => [lerp(p[0], b[j][0], e), lerp(p[1], b[j][1], e)]);
    };
    const windows = ctx => { for (let i = 0; i < N; i++) { const poly = polyNow(i, s.t); poly.forEach(([x, y], j) => (j ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.closePath(); } };
    const clipPath = ctx => {
      const q = grow(s.t);
      if (q.u < 1) { ctx.ellipse(G.cx, G.hor, Math.max(0.5, q.rho * q.ax), Math.max(0.5, q.rho), 0, 0, TAU); ctx.clip(); ctx.beginPath(); }
      windows(ctx);
    };
    LAYERS.forEach((Ly, i) => s.add({ type: "land", keep: true, z: Ly.z, born: tArr, clipPath, frame() { const parts = [], hull = []; layers[i](s.t, parts, hull); return { parts, hull, x: 0, y: 0, k: 1, tone: Ly.tone }; } }));

    const revealed = (q, parts, sx, sy, pensMax) => {
      const out = [];
      let pens = 0;
      for (const c of parts) {
        const p = c.pts, n = p.length, da = dist(p[0][0], p[0][1], q.ax), db = dist(p[n - 1][0], p[n - 1][1], q.ax), lo = Math.min(da, db), hi = Math.max(da, db), f = clamp01((q.rho - lo) / (hi - lo + 0.03 * F));
        if (f <= 0) continue;
        if (f >= 1) { out.push(c); continue; }
        const pts = da <= db ? p : p.slice().reverse(), upto = c.len * f;
        out.push({ pts, a: c.a, upto });
        if (pens < pensMax && c.len > 0.03 * F) {
          let left = upto, tip = pts[0];
          for (let k = 1; k < n && left > 0; k++) { const d = Math.hypot(pts[k][0] - pts[k - 1][0], pts[k][1] - pts[k - 1][1]), w = Math.min(1, left / (d || 1)); tip = [lerp(pts[k - 1][0], pts[k][0], w), lerp(pts[k - 1][1], pts[k][1], w)]; left -= d; }
          penAt(s.ctx, [tip[0] + sx, tip[1] + sy], ALPHA * (c.a ?? 1), 5 * g.lw);
          pens++;
        }
      }
      return out;
    };

    const piece = (type, parts, liveFn, opening, born, trace) => ({
      type, keep: true, z: 2, born, trace: opening ? 0 : trace, pens: 2,
      frame(age, tracing) {
        const t = s.t, [sx, sy] = sway(t);
        if (tracing) return { parts, x: sx, y: sy, k: 1, tone: 1 };
        if (opening) { const q = grow(t); if (q.u < 1) return { parts: revealed(q, parts, sx, sy, 3), x: sx, y: sy, k: 1, tone: 1 }; }
        return { parts: liveFn ? [...parts, ...liveFn(t)] : parts, x: sx, y: sy, k: 1, tone: 1 };
      },
    });

    const makers = {
      win: (i, k, opening, born) => piece("win", winParts(G, i, k), null, opening, born, 9),
      lamp: (i, k, opening, born) => piece("lamp", lampParts(G, [i], k), t => lampLive(G, [i], k, t), opening, born, 7),
      bench: (k, opening, born) => piece("bench", benchParts(G, k), null, opening, born, 12),
      curtain: (i, k, opening, born) => (k === 0 ? null : piece("curtain", curtainParts(G, k, [i]), null, opening, born, 6)),
      rack: (k, opening, born) => (k === 0 ? null : piece("rack", rackParts(G, k), k === 2 ? t => rackParts(G, 2, t).slice(1) : null, opening, born, 8)),
    };
    const put = (slot, el) => { st.cur[slot] = el ? s.add(el) : null; };
    put("shell", piece("shell", shellParts(G), null, true, tArr, 0));
    G.wins.forEach((_, i) => put(`win${i}`, makers.win(i, 0, true, tArr)));
    G.wins.forEach((_, i) => put(`lamp${i}`, makers.lamp(i, 0, true, tArr)));
    put("bench", makers.bench(0, true, tArr));

    const bw = 0.012 * F, sl = 0.03 * F, gap = 2.3 * F, y1 = G.back + 0.014 * G.H, y2 = G.seat - 0.008 * G.H;
    s.add({
      type: "light", keep: true, z: 1.9, born: tArr + dur, fadeIn: 6,
      frame() {
        const t = s.t, [sx, sy] = sway(t), base = gap - ((t * 0.085 * F) % gap), bars = Array.from({ length: Math.ceil(G.W / gap) + 2 }, (_, j) => base + (j - 1) * gap), parts = [];
        const edge = (xa, xb, y, off) => { let x = xa; for (const b of bars) { const lo = b - off - bw, hi = b - off + bw; if (hi < x || lo > xb) continue; if (lo > x) parts.push({ pts: [[x, y], [lo, y]], a: 0.34 }); x = Math.max(x, hi); } if (x < xb) parts.push({ pts: [[x, y], [xb, y]], a: 0.34 }); };
        for (const x0 of G.wins) {
          const xa = x0 + 0.28 * G.ww, xb = xa + 0.5 * G.ww;
          edge(xa, xb, y1, 0); edge(xa - sl, xb - sl, y2, sl);
          for (const x of [xa, xb]) if (bars.every(b => Math.abs(b - x) > bw)) parts.push({ pts: [[x, y1], [x - sl, y2]], a: 0.34 });
        }
        return { parts, x: sx, y: sy, k: 1, tone: 1 };
      },
    });
    const fr = mulberry(41), flakes = Array.from({ length: G.p ? 26 : 80 }, () => ({ x: fr() * (G.W + 60), y: fr() * G.hh, vx: rr(fr, 0.02, 0.05) * F, vy: rr(fr, 0.01, 0.025) * F, l: rr(fr, 2, 4) }));
    const snowing = t => { let k = 1, I = 0; while (J.start(k + 1) < t) k++; for (const j of [k - 1, k]) if (j > 0 && J.order(j) === "halt") I = Math.max(I, Math.min(clamp01((t - J.start(j) - 14) / 12), clamp01((J.start(j + 1) + 26 - t) / 12))); return I; };
    s.add({
      type: "snow", keep: true, z: 40, born: tArr + dur, clipPath: ctx => windows(ctx),
      frame() {
        const t = s.t, I = snowing(t), parts = [];
        for (let i = 0; i < flakes.length * I; i++) { const f = flakes[i], x = G.W + 30 - ((f.x + t * f.vx) % (G.W + 60)), y = G.top + ((f.y + t * f.vy) % G.hh); parts.push({ pts: [[x, y], [x - f.l, y + f.l * 0.5]] }); }
        return { parts, x: 0, y: 0, k: 1, tone: 0.9 };
      },
    });
    st.sway = sway; st.makers = makers; st.put = put;
  }

  function wagonSwap(s, kind, to) {
    const st = s.cw, { G, makers } = st, now = s.t;
    const vis = G.wins.map((_, i) => i).filter(i => G.wins[i] + G.ww > 0 && G.wins[i] < G.W);
    if (kind === "bench" || kind === "rack") {
      const old = st.cur[kind];
      if (old) s.retire(old, now, 5, "fade");
      if (kind === "bench") for (const e of s.els) if (e.type === "thing") s.retire(e, now, 5, "fade");
      st.put(kind, makers[kind](to, false, now + (old ? 6.5 : 1.5)));
      return;
    }
    const centre = kind === "lamp" ? i => G.wins[i] - G.pil / 2 : i => G.wins[i] + G.ww / 2;
    const order = vis.slice().sort((a, b) => Math.abs(centre(a) - G.cx) - Math.abs(centre(b) - G.cx));
    G.wins.forEach((_, i) => {
      const rank = order.indexOf(i), d = rank < 0 ? 0 : 1.5 * rank, slot = `${kind}${i}`, old = st.cur[slot];
      if (old) s.retire(old, now + d, rank < 0 ? 0.01 : 5, "fade");
      const born = rank < 0 ? now : now + d + (old ? 6.5 : 1.5);
      if (kind === "win") { const w = st.win[i]; st.win[i] = { k: to, prev: w.k, t0: rank < 0 ? -1e9 : now + d + 2.5 }; st.put(slot, makers.win(i, to, false, born)); }
      else st.put(slot, makers[kind](i, to, false, born));
    });
  }

  function wagonDrift(s) {
    const st = s.cw, kinds = ["win", "lamp", "curtain", "bench", "rack"], kind = kinds[st.opi++ % kinds.length], to = (st.k[kind] + 1) % 3;
    st.k[kind] = to;
    wagonSwap(s, kind, to);
    return null;
  }

  function spawnThing(s) {
    const st = s.cw, G = st.G, r = s.rand;
    if (s.t < st.ready) return null;
    const used = s.els.filter(e => e.type === "thing").map(e => e.at), free = G.slots.filter(x => used.every(u => Math.abs(u - x) > 0.2 * G.F));
    if (!free.length) return null;
    const x = pick(r, free), kind = st.k.bench, set = THING_SETS[kind], t = pick(r, set), k = 0.0105 * G.F * rr(r, 0.9, 1.1), dir = r() < 0.5 ? 1 : -1;
    return {
      type: "thing", keep: true, at: x, z: 1.5, trace: rr(r, 5, 8), pens: 1, life: rr(r, 45, 90), endDur: 6, endMode: "untrace",
      frame(age, tracing) {
        const [sx, sy] = st.sway(s.t), parts = !t.steam || tracing ? t.parts : [...t.parts, ...[0, 1].map(j => fade({ pts: catmull(Array.from({ length: 5 }, (_, q) => [t.steam[0] + 0.25 * Math.sin(s.t * 0.9 - q * 0.9 + j * 2) + (j - 0.5) * 0.3, t.steam[1] - q * 0.7])) }, 0.55 - j * 0.15))];
        return { parts, x: x + sx, y: G.seat + sy, k, dir };
      },
    };
  }

  const wagonTheme = first => ({
    id: "s", name: "Inside the train",
    events: {
      thing: { first: first.thing, every: [12, 24], max: g => (g.portrait ? 1 : 3), spawn: spawnThing },
      wex: { first: first.wex, every: [14, 19], max: () => 1, spawn: wagonDrift },
    },
  });

  const WFIRST = { thing: 27, wex: 40 }, WAFTER = { thing: 3, wex: 18 };

  function transition(s, T0) {
    const st = s.stn, C = st.P.C, g = s.g, tA = T0 + 2, tStop = T0 + 20, tGo = T0 + 35, tGone = T0 + 46, E0 = T0 + 48.5, dur = 24;
    const first = KINDS[kindOf(s)], lifeTypes = ["bird", "ftrain", "snow", "petals", "cloud"];
    s.els.forEach((e, i) => {
      const out = e.out ?? clamp01(0.92 - Math.log(Math.max(e.z ?? 10, 1)) / Math.log(1e5) + 0.1 * ((i * 0.618) % 1));
      if (lifeTypes.includes(e.type)) s.retire(e, tGo - 3 + out * 6, 5);
      else s.retire(e, tGo + 0.5 + out * 4.5, 5);
    });
    const zOf = now => {
      if (now < tStop) return Math.exp(lerp(Math.log(1800), Math.log(14), 1 - Math.pow(1 - clamp01((now - tA) / (tStop - tA)), 2.2)));
      return Math.exp(lerp(Math.log(14), Math.log(1.5), Math.pow(clamp01((now - tGo) / (tGone - tGo)), 1.6)));
    };
    const vp = [C.cx, C.hY], u = g.F * 0.01;
    const plume = s.add({ type: "plume", z: 4000, born: T0 + 0.5, fadeIn: 3, frame: age => ({ parts: [0, 1].map(j => ({ pts: catmull(Array.from({ length: 6 }, (_, i) => [i * i * 0.22 + 0.5 * Math.sin(age * 0.7 - i + j * 2) * (i / 5), -0.6 - i * (1.1 - j * 0.25)])), a: 0.8 - j * 0.3 })), x: vp[0], y: vp[1], k: u, tone: 0.6 }) });
    s.retire(plume, T0 + 7, 5);
    const loco = s.add({
      type: "loco", born: tA, fadeIn: 4, zAt: age => zOf(tA + age),
      frame(age) {
        const now = tA + age, z = zOf(now), k = s.fit(C.ppm(z), 3, 12), stopped = clamp01((now - tStop) / 2) * clamp01((tGo + 1.5 - now) / 2), run = now < tStop ? 1 : clamp01((now - tGo) / 4);
        return { parts: LOCO.live(now, stopped, run), hull: LOCO.hull, x: C.cx, y: C.yG(z), k, alpha: clamp01((z - 1.7) / 3.3) };
      },
    });
    s.retire(loco, tGone, 0.3);
    buildWagon(s, E0, first);
    return { at: E0 + dur + 1, during: { id: "s", name: "Halt → Inside the train", events: {} }, after: wagonTheme(WAFTER) };
  }

  OPTIONS.push({
    id: "s", letter: "S", from: "River valley halt", scene: "Inside the train", mechanism: "A halt that becomes other places",
    summary: "The snowbound halt keeps its track, its house, its tall edge tree, its lamp post and its tree group in place while its shapes are exchanged one at a time: snow gives way to a spring river valley with terraces and blossom, then to a flat polder with wires and turbines. The train of K comes up the same track; after it the page is empty and the wagon opens as in M, then changes carriage the same way.",
    watch: [
      "0 to 90 s: the halt draws itself from the centre; snow falls and stops, smoke rises, a lamp glows, a far train crosses.",
      "100 to 280 s: one piece is exchanged about every 14 s; snow ends, ground thaws, a station and blossom trees replace the hut and conifers, terraces rise on the right, a river and a stone bridge appear.",
      "280 to 440 s: brick station and clock tower, poplars, a water tower, a second track, wires, turbines taking the sky.",
      "Then the train comes up the centre track, rests, comes on, the page is empty for about 2.5 s and the wagon opens from a strip of passing land.",
      "Inside: windows change shape one at a time, then lamps, bench, curtains, a luggage rack; things on the bench belong to the carriage it is.",
    ],
    first: { id: "s-halt", settle: 90, open: s => { open(s, stageOf()); return stationTheme(); } },
    lead: 350,
    open: s => { buildWagon(s, 0.5, KINDS[stageOf()]); return wagonTheme(WFIRST); },
    transition,
  });
})();
