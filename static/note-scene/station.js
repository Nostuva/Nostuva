(function () {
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
  const areaOf = poly => poly.reduce((sum, [x, y], i) => { const [u, v] = poly[(i + 1) % poly.length]; return sum + x * v - u * y; }, 0);
  const solid = hull => hull && hull.map(poly => (areaOf(poly) < 0 ? poly.slice().reverse() : poly));
  const flatZ = z => 8000 + z;
  const box = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
  const disc = (cx, cy, r, n = 12) => Array.from({ length: n }, (_, i) => [cx + Math.cos((i / n) * TAU) * r, cy + Math.sin((i / n) * TAU) * r]);
  const bumpy = (cx, cy, rx, ry, seed, n = 9, jag = 0.14) => {
    const r = mulberry(seed);
    return Array.from({ length: n }, (_, i) => { const a = (i / n) * TAU, k = 1 + (i % 2 ? jag : -jag * 0.45) * (0.6 + 0.8 * r()); return [cx + Math.cos(a) * rx * k, cy + Math.sin(a) * ry * k]; });
  };

  const PORTRAIT_HORIZON = 0.46;
  function camOf(g) {
    const F = g.F, hY = g.H * (g.portrait ? PORTRAIT_HORIZON : 0.48), camH = 1.7, cx = g.W / 2;
    return { W: g.W, H: g.H, F, hY, camH, cx, portrait: g.portrait, K: F / 1440, ppm: z => F / z, yG: z => hY + (camH * F) / z, at: (x, z, h = 0) => [cx + (x * F) / z, hY + ((camH - h) * F) / z] };
  }

  const smooth = t => { const u = clamp01(t); return u * u * (3 - 2 * u); };
  const WATER_H = -0.35, GAUGE = 0.7175;
  const PLAN = {
    desk: { ballast: 1.6, tie: 1.3, roadHalf: 5, lane: 2.5, sleepers: [3.5, 60], river: { hw: 3.6, z1: 18, z2: 70, tan: 0.53 }, stream: { x: 9.2, hw: 1.1, z0: 30, bend: 0.02 }, loop: { x: 4.2, z0: 7, z1: 30, end: 38 } },
    phone: { ballast: 1.4, tie: 1.1, roadHalf: 3.0, lane: 1.5, sleepers: [2, 26], river: { hw: 2.0, z1: 14, z2: 60, tan: 0.25 }, stream: null, loop: null },
  };
  const UNION = ["rails", "track2", "road", "river", "water"];

  function riverOf(R) {
    const w = R.z2 - R.z1, t = z => clamp01((z - R.z1) / w);
    const c = z => R.tan * (z < R.z2 ? w * (t(z) ** 3 - t(z) ** 4 / 2) : w / 2 + z - R.z2), hx = z => R.hw * Math.hypot(1, R.tan * smooth(t(z)));
    return { c, hx, lo: z => c(z) - hx(z), hi: z => c(z) + hx(z) };
  }
  function streamOf(T) {
    const d = z => Math.max(0, z - T.z0), c = z => T.x + T.bend * d(z) ** 2, hx = z => T.hw * Math.hypot(1, 2 * T.bend * d(z));
    return { c, hx, lo: z => c(z) - hx(z), hi: z => c(z) + hx(z) };
  }
  const loopOf = T => z => T.x * smooth((z - T.z0) / (T.z1 - T.z0));

  function planOf(C) {
    const D = PLAN[C.portrait ? "phone" : "desk"], river = riverOf(D.river), stream = D.stream && streamOf(D.stream), loop = D.loop && loopOf(D.loop);
    const strips = {
      rails: () => [-D.ballast, D.ballast],
      track2: z => (loop && z >= D.loop.z0 ? [loop(z) - D.tie - 0.3, loop(z) + D.tie + 0.3] : null),
      road: () => [-D.roadHalf, D.roadHalf],
      river: z => [river.lo(z), river.hi(z)],
      water: z => (stream ? [stream.lo(z), stream.hi(z)] : null),
    };
    return { ...D, river, stream, loopX: loop, strips };
  }
  const blockedAt = (plan, z, pad = 0.3) => UNION.map(k => plan.strips[k](z)).filter(Boolean).map(([a, b]) => [a - pad, b + pad]);
  function keepClearOf(plan) {
    return (x, z, cw, depth = 0) => {
      for (let i = 0; i < 8; i++) {
        const hit = [0, 0.5, 1].flatMap(u => blockedAt(plan, z + u * depth)).find(([a, b]) => x + cw > a && x - cw < b);
        if (!hit) return x;
        x = x >= (hit[0] + hit[1]) / 2 ? hit[1] + cw + 0.05 : hit[0] - cw - 0.05;
      }
      return x;
    };
  }
  const footAt = (x0, x1, z0, z1, on) => ({ x0, x1, z0, z1, ...(on ? { on } : {}) });
  const trunkAt = (x, z, w = 0.3) => footAt(x - w, x + w, z - w, z + w);

  function layoutOf(C, ground = "rail") {
    const up = C.portrait ? { rail: -1.5, road: -4.3, river: -1.5 }[ground] : -6.3;
    const base = C.portrait
      ? { room: { x: -8.4, z: 48 }, tall: { x: -6.2, z: 17, h: 10 }, upright: { x: up, z: 24 }, trees: [{ x: 5.3, z: 22, h: 6.5 }, { x: 7, z: 70, h: 7 }], edge: null, far: 115, farm: null, mastZs: [45], bigX: 0.74 }
      : { room: { x: -11.5, z: 19 }, tall: { x: -20, z: 17, h: 12 }, upright: { x: up, z: 15 }, trees: [{ x: 12.5, z: 29, h: 8.5 }, { x: 19, z: 37, h: 7 }, { x: 26.5, z: 47, h: 6 }], edge: { z: 26, x0: 12.2, x1: 16.2 }, far: 190, farm: { x: 52, z: 70 }, mastZs: [28, 55, 110], bigX: 0.8 };
    return base;
  }
  const capScale = (P, bx, by, k, h) => (P.C.portrait || Math.abs(bx - P.cx) > 430 ? 1 : Math.min(1, Math.max(0.25, (by - 380) / (h * k))));

  
  function conifer(h, seed, tiers = 8) {
    const r = mulberry(seed), still = [S([0, 0], [0.015 * h, -0.4 * h], [0, -h])], tips = [];
    for (let i = 0; i < tiers; i++) {
      const f = i / (tiers - 1), y = -h * (0.17 + 0.78 * f), w = h * (0.27 * (1 - f * 0.8) + 0.035) * rr(r, 0.92, 1.08), d = h * 0.09 * (1 - 0.25 * f);
      tips.push([w * 1.02, y + d * 1.04]);
      for (const sg of [-1, 1]) {
        still.push(S([0, y], [sg * w * 0.5, y + d * 0.15], [sg * w, y + d]));
        still.push(fade(S([sg * w * 0.04, y - 0.018 * h], [sg * w * 0.5, y + d * 0.1 - 0.03 * h], [sg * w * 0.97, y + d - 0.02 * h]), 0.7));
        still.push(fade(S([sg * w * 0.2, y + d * 0.35], [sg * w * 0.55, y + d * 0.8], [sg * w * 0.88, y + d * 1.28]), 0.5));
      }
    }
    const [w0, y0] = tips[0], foot = y0 + h * 0.03, right = tips.slice().reverse();
    const crown = [[0, -h * 1.01], ...right, [w0 * 0.88, foot], [-w0 * 0.88, foot], ...tips.map(([x, y]) => [-x, y])];
    return { still, hull: [crown, box(-0.1 - h * 0.006, 0, 0.1 + h * 0.006, Math.min(-0.2 * h, y0))] };
  }

  function blossomTree(h, seed) {
    const r = mulberry(seed), cy = -h * 0.72, rx = h * 0.3, ry = h * 0.24, crown = bumpy(0, cy, rx, ry, seed, 9, 0.13);
    const trunk = S([0, 0], [0.02 * h, -0.25 * h], [0.01 * h, -0.5 * h]);
    const limbs = [S([0.01 * h, -0.4 * h], [-0.07 * h, -0.52 * h], [-0.15 * h, -0.62 * h]), S([0.01 * h, -0.45 * h], [0.09 * h, -0.56 * h], [0.16 * h, -0.66 * h])];
    const dots = Array.from({ length: 16 }, () => { const a = r() * TAU, q = Math.sqrt(r()) * 0.85, x = Math.cos(a) * rx * q, y = cy + Math.sin(a) * ry * q, d = h * 0.022; return L([x - d * 0.5, y + d * 0.2], [x + d * 0.5, y - d * 0.2]); });
    return { still: [{ pts: catmull(crown, true) }, fade({ pts: catmull(bumpy(0, cy + ry * 0.12, rx * 0.74, ry * 0.7, seed + 3, 9, 0.12), true) }, 0.5), trunk, ...limbs, ...dots], hull: [catmull(crown, true)] };
  }

  function poplar(h, seed) {
    const r = mulberry(seed), cy = -h * 0.58, rx = h * 0.085, ry = h * 0.4, crown = Array.from({ length: 10 }, (_, i) => { const a = (i / 10) * TAU, k = 1 + (r() - 0.5) * 0.14; return [Math.cos(a) * rx * k, cy + Math.sin(a) * ry * k]; });
    return { still: [L([0, 0], [0, -h * 0.2]), { pts: catmull(crown, true) }, fade(S([0, cy - ry * 0.7], [rx * 0.25, cy], [0, cy + ry * 0.6]), 0.5), fade(S([-rx * 0.5, cy - ry * 0.2], [-rx * 0.2, cy + ry * 0.2], [-rx * 0.45, cy + ry * 0.55]), 0.45), fade(S([rx * 0.5, cy - ry * 0.5], [rx * 0.2, cy - ry * 0.1], [rx * 0.45, cy + ry * 0.3]), 0.45), fade(S([-rx * 0.4, cy + ry * 0.62], [0, cy + ry * 0.8], [rx * 0.4, cy + ry * 0.62]), 0.45)], hull: [catmull(crown, true)] };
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
    const hull = [[[-2, 0], [-2, -2.3], [-3.05, -2.3], [-3.25, -2.68], [0, -5.3], [3.25, -2.68], [3.05, -2.3], [2, -2.3], [2, 0]], [[0.7, -4.0], [0.7, -5.45], [1.4, -5.45], [1.4, -3.6]], [[-3.9, 0], [-3.4, -0.45], [-2.8, -0.3], [-2.4, 0]], [[2.4, 0], [2.9, -0.4], [3.5, -0.35], [4.0, 0]]];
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
    const hull = [[[-3.7, 0], [-3.7, -2.6], [-4.5, -2.6], [-3.0, -4.0], [3.0, -4.0], [4.5, -2.6], [3.7, -2.6], [3.7, 0]], [[1.7, -3.9], [1.7, -5.25], [2.7, -5.25], [2.7, -3.9]], catmull(bumpy(4.55, -0.55, 0.75, 0.55, 5, 7, 0.16), true)];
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

  const closedPts = pts => [...pts, pts[0]];
  function windowRow(x0, x1, y0, y1, w, gap) {
    const n = Math.max(1, Math.floor((x1 - x0 + gap) / (w + gap))), lead = x0 + (x1 - x0 - (n * w + (n - 1) * gap)) / 2;
    return Array.from({ length: n }, (_, i) => { const a = lead + i * (w + gap); return [[a, y0], [a + w, y0], [a + w, y1], [a, y1]]; });
  }
  function bogies(xs) {
    const parts = [], hull = [];
    for (const x of xs) {
      parts.push(ell(x - 0.9, -0.42, 0.42, 0.42, 12), ell(x + 0.9, -0.42, 0.42, 0.42, 12), L([x - 1.5, -0.62], [x + 1.5, -0.62]));
      hull.push([[x - 1.35, -0.9], [x + 1.35, -0.9], [x + 1.35, -0.3], [x + 0.9, 0], [x - 0.9, 0], [x - 1.35, -0.3]]);
    }
    return { parts, hull };
  }
  function trainOf(bodies, wins, extra, len, lamp, bogieXs) {
    const bg = bogies(bogieXs), parts = [...bodies.map(b => ({ pts: closedPts(b) })), ...wins.map(w => fade({ pts: closedPts(w) }, 0.7)), ...extra, ...bg.parts];
    return { parts, hull: [...bodies, ...bg.hull], holes: wins, len, lamp };
  }
  function farTrains() {
    const car = (() => {
      const body = [...catmull([[-12.2, -0.9], [-12.4, -2.6], [-12.1, -3.7], [-10.9, -3.95], [8, -4.0], [11.5, -3.8], [12.8, -3.0], [13.1, -1.8], [12.9, -0.9]])];
      const wins = [...windowRow(-10.4, 8.6, -2.05, -2.85, 1.4, 1.0), [[10.3, -2.15], [12.2, -2.15], [12.5, -2.85], [10.3, -3.15]]];
      return trainOf([body], wins, [], 26, [13.0, -1.5], [-8.6, 8.6]);
    })();
    const unitBody = (x0, x1, top, nose) => (nose ? [[x0, -0.9], [x0, top], ...catmull([[x1 - 1.6, top], [x1 - 0.3, top + 0.5], [x1, -1.4]]), [x1, -0.9]] : [[x0, -0.9], [x0, top], [x1, top], [x1, -0.9]]);
    const rail = (() => {
      const bodies = [unitBody(-22, -0.6, -3.7, false), unitBody(0.6, 22, -3.7, true)];
      const wins = [...windowRow(-21, -1.6, -2.0, -2.8, 1.3, 1.1), ...windowRow(1.6, 19.4, -2.0, -2.8, 1.3, 1.1)];
      const extra = [L([-0.6, -2.2], [0.6, -2.2]), L([-9, -3.7], [-7.2, -5.1]), L([-7.2, -5.1], [-5.4, -3.7]), L([-7.2, -5.1], [-9.4, -5.1])];
      return trainOf(bodies, wins, extra, 44, [22, -1.6], [-19, -3.6, 3.6, 19]);
    })();
    const emu = (() => {
      const bodies = [unitBody(-33, -22, -3.8, false), unitBody(-21, -10, -3.8, false), [[-9, -0.9], [-9, -3.8], [3.5, -3.8], ...catmull([[3.5, -3.8], [5.8, -3.2], [6.6, -1.2]]).slice(1), [6.6, -0.9]]];
      const wins = [...windowRow(-32, -23, -2.0, -2.9, 1.3, 1.0), ...windowRow(-20, -11, -2.0, -2.9, 1.3, 1.0), ...windowRow(-8, 1.8, -2.0, -2.9, 1.3, 1.0), [[3.2, -2.1], [5.4, -2.1], [5.0, -3.1], [3.2, -3.5]]];
      const extra = [L([-22, -2.2], [-21, -2.2]), L([-10, -2.2], [-9, -2.2]), L([-17, -3.8], [-15, -5.5]), L([-15, -5.5], [-13, -3.8]), L([-15, -5.5], [-17.2, -5.5])];
      return trainOf(bodies, wins, extra, 40, [6.6, -1.6], [-30.5, -24.5, -18.5, -12.5, -6.5, 0.5]);
    })();
    return [car, rail, emu];
  }

  function pieceCtx(s, ground) {
    const g = s.g, C = camOf(g), Ly = layoutOf(C, ground), plan = planOf(C), keepClear = keepClearOf(plan);
    const P = { s, g, C, Ly, plan, ground, at: C.at, K: C.K, F: C.F, W: C.W, H: C.H, hY: C.hY, cx: C.cx, keepClear, zB: 31, laneW: plan.lane, roadHalf: plan.roadHalf, worldX: (px, z) => ((px - C.cx) * z) / C.F, edgeX: z => ((C.W / 2 + 24) * z) / C.F };
    Ly.trees = Ly.trees.map(t => ({ ...t, x: keepClear(t.x, t.z, 0.32 * t.h) }));
    Ly.tall = { ...Ly.tall, x: keepClear(Ly.tall.x, Ly.tall.z, 0.3 * Ly.tall.h) };
    Ly.upright = { ...Ly.upright, x: keepClear(Ly.upright.x, Ly.upright.z, 0.4) };
    if (Ly.farm) Ly.farm = { ...Ly.farm, x: keepClear(Ly.farm.x + 6, Ly.farm.z, 11.5, 8) - 6 };
    if (Ly.edge) { const c = (Ly.edge.x0 + Ly.edge.x1) / 2, h = (Ly.edge.x1 - Ly.edge.x0) / 2, n = keepClear(c, Ly.edge.z, h + 0.3); Ly.edge = { ...Ly.edge, x0: n - h, x1: n + h }; }
    return P;
  }
  const ownStrip = (P, z) => P.plan.strips[P.ground === "rail" ? "rails" : P.ground](z);
  const footOfScreen = (P, polys, z, depth, on) => { const xs = polys.flat().map(p => p[0]); return footAt(P.worldX(Math.min(...xs), z), P.worldX(Math.max(...xs), z), z, z + depth, on); };

  function fixed(type, z, trace, pens, parts, hull, tone, extra = {}) {
    const cover = solid(hull);
    return { type, z, trace, pens, ...extra, frame: () => ({ parts, x: 0, y: 0, k: 1, hull: cover, tone }) };
  }
  function living(type, z, trace, pens, still, hull, tone, liveFn, extra = {}) {
    const cover = solid(hull);
    return { type, z, trace, pens, ...extra, frame: (age, tracing) => ({ parts: tracing ? still : [...still, ...liveFn(age)], x: 0, y: 0, k: 1, hull: cover, tone }) };
  }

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
    const { C, F, hY } = P, z = P.Ly.far - 25, fy = C.yG(P.Ly.far), parts = [], hull = [], foot = [];
    [0, 1, 2].forEach(i => {
      const sh = conifer([8, 6, 7][i], 91 + i, 6), bx = x0 + (i - 0.5) * 0.017 * C.W + 0.03 * C.W, by = fy + 1.5, zi = z + (i - 1) * 3, k = F / zi;
      parts.push(...mount(sh.still, bx, by, k)); hull.push(...sh.hull.map(p => place(p, bx, by, k))); foot.push(trunkAt(P.worldX(bx, zi), zi, 0.4));
    });
    return { parts, hull, foot };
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

  const flipPts = (pts, W) => pts.map(([x, y]) => [W - x, y]);
  const flipParts = (parts, W) => parts.map(c => ({ ...c, pts: flipPts(c.pts, W) }));
  const PHONE_MILLS = [[0.16, 0.2], [0.4, 0.3]];
  function phoneTurbines(P) {
    const { W, F, C } = P, blade = (cx, cy, len, ang) => S([cx, cy], [cx + Math.cos(ang) * len * 0.5 + Math.sin(ang) * len * 0.02, cy + Math.sin(ang) * len * 0.5 - Math.cos(ang) * len * 0.02], [cx + Math.cos(ang) * len, cy + Math.sin(ang) * len]);
    const mills = PHONE_MILLS.map(([fx, fy]) => { const z = ((80 - C.camH) * F) / (C.hY - fy * P.H), ppm = F / z, base = C.yG(z); return { x: W * fx, z, base, hub: base - 80 * ppm, R: 45 * ppm }; });
    const towers = mills.map(m => L([m.x, m.base], [m.x, m.hub]));
    const rotors = (t, i0) => mills.flatMap((m, i) => [0, 1, 2].map(j => blade(m.x, m.hub, m.R, i0 + t * (0.45 + 0.1 * i) + i + (j * TAU) / 3)));
    const foot = mills.map(m => trunkAt(P.worldX(m.x, m.z), m.z, 2));
    return { type: "farR", z: 9e4 - 1, trace: 14, pens: 2, foot, frame: (age, tracing) => ({ parts: [...towers, ...rotors(tracing ? 0 : age, -PI / 2)], x: 0, y: 0, k: 1, tone: 0.72 }) };
  }

  PIECES.farR = [
    P => {
      const { W, C } = P, parts = treePatch(P, W * (C.portrait ? 0.6 : 0.57), W * 1.01, 32), cp = copseOf(P, W * 0.55);
      if (!C.portrait) return fixed("farR", 9e4, 9, 2, [...parts, ...cp.parts], cp.hull, 0.72, { foot: cp.foot });
      return fixed("farR", 9e4, 9, 2, flipParts([...parts, ...cp.parts], W), cp.hull.map(p => flipPts(p, W)), 0.72, { foot: cp.foot.map(f => ({ ...f, x0: -f.x1, x1: -f.x0 })) });
    },
    P => {
      const { W, H, hY, F, C } = P, hs = C.portrait ? 0.16 * H : 0.2 * F, x0 = W * (C.portrait ? 0.34 : 0.5), span = W + 40 - x0;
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
      const hull = [[...catmull(ridge), [W + 30, hY + 1], [x0, hY + 1]]];
      return C.portrait ? fixed("farR", 9e4, 14, 2, flipParts(parts, W), hull.map(p => flipPts(p, W)), 0.72) : fixed("farR", 9e4, 14, 2, parts, hull, 0.72);
    },
    P => {
      if (P.C.portrait) return phoneTurbines(P);
      const { W, H, hY, F, C, K } = P, parts = [], big = C.portrait ? 0.74 : 0.8, zT = 220, ppm = F / zT, hub = [W * big, C.yG(zT) - 80 * ppm], R = 45 * ppm, tw = 4 * ppm;
      const tower = [L([hub[0] - tw * 0.5, hub[1]], [hub[0] - tw * 0.9, C.yG(zT)]), L([hub[0] + tw * 0.5, hub[1]], [hub[0] + tw * 0.9, C.yG(zT)]), ell(hub[0], hub[1], tw * 0.6, tw * 0.6, 10)];
      const smalls = [[0.4, 520], [0.93, 780], [0.755, 1250]].map(([fx, zz]) => ({ x: W * fx, z: zz, ppm: F / zz }));
      const stillSm = smalls.flatMap(q => [L([q.x, C.yG(q.z)], [q.x, C.yG(q.z) - 80 * q.ppm])]);
      const blade = (cx, cy, len, ang) => [S([cx, cy], [cx + Math.cos(ang) * len * 0.5 + Math.sin(ang) * len * 0.02, cy + Math.sin(ang) * len * 0.5 - Math.cos(ang) * len * 0.02], [cx + Math.cos(ang) * len, cy + Math.sin(ang) * len]), fade(S([cx, cy], [cx + Math.cos(ang) * len * 0.4 - Math.sin(ang) * len * 0.04, cy + Math.sin(ang) * len * 0.4 + Math.cos(ang) * len * 0.04], [cx + Math.cos(ang) * len * 0.88, cy + Math.sin(ang) * len * 0.88]), 0.6)];
      const rotor = (cx, cy, len, a0) => [0, 1, 2].flatMap(i => blade(cx, cy, len, a0 + (i * TAU) / 3));
      const stillAll = [...tower, ...stillSm, ...rotor(hub[0], hub[1], R, -PI / 2)];
      const live = t => [...rotor(hub[0], hub[1], R, -PI / 2 + t * 0.4), ...smalls.flatMap((q, i) => rotor(q.x, C.yG(q.z) - 80 * q.ppm, 45 * q.ppm, t * (0.5 + 0.1 * i) + i))];
      const foot = [trunkAt(P.worldX(hub[0], zT), zT, 2), ...smalls.map(q => trunkAt(P.worldX(q.x, q.z), q.z, 2))];
      return { type: "farR", z: 9e4 - 1, trace: 14, pens: 3, foot, frame: (age, tracing) => ({ parts: tracing ? stillAll : [...tower, ...stillSm, ...live(age)], x: 0, y: 0, k: 1, tone: 0.72 }) };
    },
  ];

  PIECES.tall = [
    P => {
      const { C, Ly, at } = P, [bx, by] = at(Ly.tall.x, Ly.tall.z), k = C.ppm(Ly.tall.z), sh = conifer(Ly.tall.h, 71 + Ly.tall.z, C.portrait ? 8 : 12);
      return fixed("tall", Ly.tall.z, 12, 3, mount(sh.still, bx, by, k), sh.hull.map(p => place(p, bx, by, k)), 0.95, { foot: [trunkAt(Ly.tall.x, Ly.tall.z, 0.4)] });
    },
    P => {
      const { C, Ly, at } = P, [bx, by] = at(Ly.tall.x, Ly.tall.z), k = C.ppm(Ly.tall.z), sh = blossomTree(Ly.tall.h * 0.95, 47);
      return fixed("tall", Ly.tall.z, 12, 3, mount(sh.still, bx, by, k), sh.hull.map(p => place(p, bx, by, k)), 0.95, { foot: [trunkAt(Ly.tall.x, Ly.tall.z, 0.4)] });
    },
    P => {
      const { C, Ly, at } = P, [bx, by] = at(Ly.tall.x + 1.3, Ly.tall.z), k = C.ppm(Ly.tall.z), sh = chimneyShape(Ly.tall.h * 0.72), still = mount(sh.still, bx, by, k);
      const live = t => [0, 1, 2].map(i => fade({ pts: catmull(Array.from({ length: 6 }, (_, j) => { const u = i * 2.4 + j; return [bx + (u * 0.38 * (1 + 0.15 * Math.sin(t * 0.4)) + 0.14 * Math.sin(t * 0.9 - u * 0.9)) * k, by + (sh.top[1] - 0.5 - u * 0.55) * k]; })) }, [0.75, 0.45, 0.22][i]));
      return living("tall", Ly.tall.z, 10, 3, still, sh.hull.map(q => place(q, bx, by, k)), 0.95, live, { foot: [trunkAt(Ly.tall.x + 1.3, Ly.tall.z, 0.7)] });
    },
  ];

  const houseMaker = [waitingRoom, timberStation, brickStation];

  PIECES.upright = [
    P => {
      const { C, Ly, at, s } = P, [bx, by] = at(Ly.upright.x, Ly.upright.z), k = C.ppm(Ly.upright.z) * (C.portrait ? 1.2 : 1) * capScale(P, bx, by, C.ppm(Ly.upright.z), 5.1), still = mount(LAMP, bx, by, k), cx = bx + 0.54 * k, cy = by - 4.72 * k;
      const rays = Array.from({ length: 8 }, (_, i) => { const a = (i * PI) / 4 + 0.2, r1 = 0.52 * k, r2 = 0.78 * k; return [[cx + Math.cos(a) * r1, cy + Math.sin(a) * r1], [cx + Math.cos(a) * r2, cy + Math.sin(a) * r2]]; });
      return living("upright", Ly.upright.z, 7, 1, still, null, 0.95, () => { const gl = 0.85 + 0.15 * Math.sin(s.t * 3.1); return rays.map((p, i) => ({ pts: p, a: gl * (i % 2 ? 0.6 : 0.9) })); }, { foot: [trunkAt(Ly.upright.x, Ly.upright.z)] });
    },
    P => {
      const { C, Ly, at, s } = P, [bx, by] = at(Ly.upright.x, Ly.upright.z), k = C.ppm(Ly.upright.z) * (C.portrait ? 1.2 : 1) * capScale(P, bx, by, C.ppm(Ly.upright.z), 5.8);
      const base = [L([0, 0], [0, -5.6]), L([-0.2, 0], [0.2, 0]), L([-0.08, -5.6], [0.08, -5.6]), L([0, -3.6], [-0.28, -3.45]), ell(-0.28, -3.4, 0.14, 0.14, 8)];
      const arm = a => [L([0, -5.2], [Math.cos(a) * 1.9, -5.2 + Math.sin(a) * 1.9]), L([Math.cos(a) * 1.9, -5.2 + Math.sin(a) * 1.9], [Math.cos(a) * 1.9 - Math.sin(a) * 0.22, -5.2 + Math.sin(a) * 1.9 + Math.cos(a) * 0.22]), ell(Math.cos(a) * 1.5, -5.2 + Math.sin(a) * 1.5, 0.17, 0.17, 8)];
      const angAt = t => { const ph = frac(t / 62); return 0.62 * (sm(0.62, 0.66, ph) - sm(0.92, 0.96, ph)); };
      const still = mount([...base, ...arm(0)], bx, by, k);
      return { type: "upright", z: Ly.upright.z, trace: 8, pens: 1, foot: [trunkAt(Ly.upright.x, Ly.upright.z)], frame: (age, tracing) => ({ parts: tracing ? still : mount([...base, ...arm(angAt(s.t))], bx, by, k), x: 0, y: 0, k: 1, tone: 0.95 }) };
    },
    P => {
      const { C, Ly, at } = P, parts = [], hull = [];
      const mast = (z, rev) => {
        const [bx, by] = at(Ly.upright.x, z), k = C.ppm(z) * (C.portrait ? 1.2 : 1) * capScale(P, bx, by, C.ppm(z), 6.3), hh = 6.2, arm = Math.min(Math.abs(Ly.upright.x) * 0.72, 1.6);
        parts.push(...mount(catMast(hh, arm, 1), bx, by, k));
        return z;
      };
      const zs = [Ly.upright.z, ...Ly.mastZs];
      zs.forEach(z => mast(z, 1));
      return fixed("upright", Ly.upright.z, 9, 2, parts, hull, 0.9, { foot: zs.map(z => trunkAt(Ly.upright.x, z)) });
    },
  ];

  const treeOf = (kind, h, i, z, tiers) => (kind === 0 ? conifer(h, 81 + i + z, tiers) : kind === 1 ? blossomTree(h * 0.95, 61 + i * 7) : poplar(h * 1.2, 71 + i));
  const PHONE = { margin: 8, lotZ: 30, trees: [22, 40], tops: [[0.1, 0.26], [0.22, 0.32], [0.1, 0.24]], trunkIn: 0.06, cast: ["house", "trees", "farR", "ground"] };
  const hullTop = sh => -Math.min(...sh.hull.flat().map(p => p[1]));
  const hullHalf = sh => Math.max(...sh.hull.flat().map(p => Math.abs(p[0])));

  function phoneTrees(P, kind) {
    const { C, F, H, W } = P, top = PHONE.tops[kind];
    const fit = (z, i) => {
      const clear = Math.max(...blockedAt(P.plan, z).map(b => b[1])), want = C.camH + ((C.hY - top[i] * H) * z) / F, probe = treeOf(kind, want, i, z, 7);
      const sh = treeOf(kind, (want * want) / hullTop(probe), i, z, 7);
      return { sh, z, x: clear + hullHalf(sh) };
    };
    return PHONE.trees.map((z0, i) => {
      let t = fit(z0, i);
      while (t.z < 160 && P.at(t.x, t.z)[0] > W * (1 - PHONE.trunkIn)) t = fit(t.z + 1, i);
      const { sh, z, x } = t, [bx, by] = P.at(x, z), k = F / z;
      return fixed("trees", z, 14, 3, mount(sh.still, bx, by, k), sh.hull.map(p => place(p, bx, by, k)), 0.85, { foot: [trunkAt(x, z)] });
    });
  }

  PIECES.trees = [0, 1, 2].map(kind => P => {
    if (P.C.portrait) return phoneTrees(P, kind);
    const { C, Ly, at } = P;
    return Ly.trees.map((it, i) => {
      const [bx, by] = at(it.x, it.z), k = C.ppm(it.z), sh = treeOf(kind, it.h, i, it.z, 10);
      return fixed("trees", it.z, 14, 3, mount(sh.still, bx, by, k), sh.hull.map(p => place(p, bx, by, k)), 0.85, { foot: [trunkAt(it.x, it.z)] });
    });
  });

  const rowsLayout = C => (C.portrait ? [{ x: 8.5, z: 40, h: 6 }, { x: 11, z: 60, h: 6 }] : [{ x: 30, z: 33, h: 6.5 }, { x: 37, z: 38, h: 6 }, { x: 34, z: 47, h: 5.5 }, { x: 43, z: 52, h: 5.5 }, { x: -44, z: 44, h: 6.5 }, { x: -50, z: 60, h: 6 }]);
  PIECES.rows = [0, 1, 2].map(kind => P => {
    const { C, at } = P;
    return rowsLayout(C).map(it => ({ ...it, x: P.keepClear(it.x, it.z, 0.32 * it.h) })).map((it, i) => {
      const [bx, by] = at(it.x, it.z), k = C.ppm(it.z), sh = kind === 0 ? conifer(it.h, 201 + i, C.portrait ? 6 : 8) : kind === 1 ? blossomTree(it.h, 211 + i) : poplar(it.h * 1.6, 221 + i);
      return fixed("rows", it.z, 14, 3, mount(sh.still, bx, by, k), sh.hull.map(q => place(q, bx, by, k)), 0.75, { foot: [trunkAt(it.x, it.z)] });
    });
  });

  PIECES.edge = [
    P => {
      if (!P.Ly.edge) return null;
      const { C, Ly, at } = P, { z, x0, x1 } = Ly.edge, n = 5, xs = Array.from({ length: n }, (_, i) => lerp(x0, x1, i / (n - 1)));
      const parts = xs.map(x => L(at(x, z, 0), at(x, z, 1.5)));
      for (const h of [0.5, 1.1]) parts.push(L(at(xs[0], z, h), at(xs.at(-1), z, h)));
      parts.push(fade({ pts: catmull([at(xs[0] - 0.3, z, 0), at(xs[1], z, 0.35), at(xs[2], z, 0.6), at(xs[3], z, 0.4), at(xs.at(-1) + 0.4, z, 0)]) }, 0.7));
      return fixed("edge", z + 2, 7, 2, parts, null, 0.85, { foot: [footAt(x0 - 0.3, x1 + 0.4, z - 0.2, z + 0.2)] });
    },
    P => {
      if (!P.Ly.edge) return null;
      const { C, Ly, at } = P, { z, x0, x1 } = Ly.edge, n = 8, top = Array.from({ length: n }, (_, i) => at(lerp(x0, x1, i / (n - 1)), z, 1.0 + (i % 2 ? 0.2 : -0.08) + 0.1 * Math.sin(i * 1.9)));
      const parts = [{ pts: catmull([at(x0 - 0.2, z, 0.4), ...top, at(x1 + 0.2, z, 0.4)]) }, fade(L(at(x0, z, 0), at(x1, z, 0)), 0.6)];
      for (let i = 0; i < 4; i++) { const q = at(lerp(x0, x1, 0.15 + i * 0.23), z, 0.85 + 0.2 * (i % 2)); parts.push(L([q[0] - 4, q[1] + 1], [q[0] + 4, q[1] - 2])); }
      return fixed("edge", z + 2, 7, 2, parts, [[...top, at(x1, z, 0), at(x0, z, 0)]], 0.85, { foot: [footAt(x0 - 0.2, x1 + 0.2, z - 0.4, z + 0.4)] });
    },
    P => {
      if (!P.Ly.edge) return null;
      const { C, Ly, at, s } = P, { z, x0 } = Ly.edge, w = 3.4, parts = [
        L(at(x0, z, 0), at(x0, z, 2.4)), L(at(x0 + w, z, 0), at(x0 + w, z, 2.4)), L(at(x0 - 0.3, z, 2.4), at(x0 + w + 0.3, z, 2.55)), L(at(x0 - 0.3, z, 2.4), at(x0 - 0.3, z, 2.25)),
        fade(L(at(x0 + w / 2, z, 0), at(x0 + w / 2, z, 2.4)), 0.5), L(at(x0 + 0.4, z, 0.5), at(x0 + w - 0.4, z, 0.5)), L(at(x0 + 0.6, z, 0.5), at(x0 + 0.6, z, 0)), L(at(x0 + w - 0.6, z, 0.5), at(x0 + w - 0.6, z, 0)),
      ], lamp = at(x0 + w / 2, z, 2.2), k = C.ppm(z);
      parts.push(ell(lamp[0], lamp[1], 0.14 * k, 0.07 * k, 8));
      const rays = [-0.9, 0, 0.9].map(a => [[lamp[0] + Math.sin(a) * 0.3 * k, lamp[1] + Math.cos(a) * 0.3 * k + 0.1 * k], [lamp[0] + Math.sin(a) * 0.6 * k, lamp[1] + Math.cos(a) * 0.6 * k + 0.2 * k]]);
      return living("edge", z + 2, 8, 2, parts, null, 0.85, () => rays.map((p, i) => ({ pts: p, a: 0.6 + 0.4 * Math.sin(s.t * 1.3 + i) })), { foot: [footAt(x0 - 0.3, x0 + w + 0.3, z, z + 1.5)] });
    },
  ];

  function fieldLine(P, z, sg, seed, a) {
    const { at } = P, [lo, hi] = ownStrip(P, z), x0 = sg < 0 ? lo : hi, x1 = sg * P.edgeX(z), r = mulberry(seed);
    if ((x1 - x0) * sg < 0.3 * P.edgeX(z)) return null;
    const pts = Array.from({ length: 9 }, (_, i) => { const u = i / 8; return at(lerp(x0, x1, u), z * (1 + (i ? 0.018 * (r() - 0.5) : 0)), 0); });
    return { pts: catmull(pts), a };
  }
  const GROUND_LINES = [
    { left: [5.2, 8.5, 14], right: [4.4], a: 0.5, tufts: [] },
    { left: [6.5, 12], right: [4.8], a: 0.55, tufts: [[-1, 1.4, 7], [-1, 4.5, 10.5], [-1, 2.2, 16], [1, 0.9, 5.6]] },
    { left: [4.6, 6.2, 8.6, 12.5, 20], right: [4.2, 5.4], a: 0.5, tufts: [] },
  ];
  PIECES.ground = GROUND_LINES.map((G, stage) => P => {
    const parts = [...G.left.map((z, i) => fieldLine(P, z, -1, 40 + stage * 9 + i, G.a)), ...G.right.map((z, i) => fieldLine(P, z, 1, 70 + stage * 9 + i, G.a))].filter(Boolean);
    for (const [sg, d, z] of G.tufts) { const [lo, hi] = ownStrip(P, z), q = P.at(sg < 0 ? lo - d : hi + d, z, 0), s0 = P.F / z / 10; parts.push(...move(tuftM(0, 0, 1.1 * s0), ([u, v]) => [q[0] + u, q[1] + v])); }
    return fixed("ground", flatZ(60), 12, 2, parts, null, 0.85);
  });

  const geomZs = (z0, z1, n) => Array.from({ length: n }, (_, i) => z0 * Math.pow(z1 / z0, i / (n - 1)));
  function waterMarks(P, n, seed, zA, zB, lo, hi, h, speed) {
    const r = mulberry(seed), F = P.F, marks = Array.from({ length: n }, () => ({ u: r(), z0: zA + (zB - zA) * Math.pow(r(), 1.6), w: 0.6 + r() * 1.4, ph: r() * 9, wob: 0.003 + r() * 0.003 }));
    return t => marks.map(m => {
      const z = zA + wrapN(m.z0 - zA - speed * t, zB - zA), w = Math.min(m.w, hi(z) - lo(z) - 0.8), a0 = lo(z) + 0.4, x = lerp(a0, Math.max(a0, hi(z) - 0.4 - w), m.u);
      const a = (0.35 + 0.5 * Math.abs(Math.sin(t * 0.3 + m.ph))) * clamp01((z - zA) / 1.5) * clamp01((zB - z) / 8);
      return { ...horizontalMark(P, x, z, w, m.wob * F * (1 + 0.3 * Math.sin(t * 0.7 + m.ph)), h), a };
    });
  }
  function footbridge(P, T, z, over, h0, type) {
    const { at } = P, lo = T.lo(z), hi = T.hi(z), xa = lo - 1.0, xb = hi + 1.0, deck = u => 0.55 + 0.3 * Math.sin(PI * u), xu = u => lerp(xa, xb, u);
    const line = h => ({ pts: catmull(Array.from({ length: 9 }, (_, i) => at(xu(i / 8), z, deck(i / 8) + h))) });
    const archU = i => (lerp(lo, hi, i / 12) - xa) / (xb - xa), arch = Array.from({ length: 13 }, (_, i) => at(lerp(lo, hi, i / 12), z, h0 + (deck(archU(i)) - 0.12 - h0) * Math.sin((PI * i) / 12)));
    const parts = [line(1.0), line(0), { pts: arch }, L(at(xa, z, deck(0) + 1.0), at(xa, z, 0)), L(at(xb, z, deck(1) + 1.0), at(xb, z, 0)), L(at(xa - 0.5, z, 0), at(lo, z, 0)), L(at(hi, z, 0), at(xb + 0.5, z, 0))];
    for (let i = 1; i < 8; i++) parts.push(fade(L(at(xu(i / 8), z, deck(i / 8)), at(xu(i / 8), z, deck(i / 8) + 1.0)), 0.5));
    const top = Array.from({ length: 9 }, (_, i) => at(xu(i / 8), z, deck(i / 8) + 1.05)).reverse();
    const hull = [[at(xa, z, 0), at(lo, z, 0), ...arch, at(hi, z, 0), at(xb, z, 0), ...top]];
    return fixed(type, z, 10, 3, parts, hull, 0.9, { foot: [footAt(xa - 0.5, lo, z - 0.6, z + 0.6), footAt(hi, xb + 0.5, z - 0.6, z + 0.6)], bridge: { z, x0: xa, x1: xb, over } });
  }
  function streamPieces(P) {
    const { at, plan } = P, T = plan.stream, zs = geomZs(4, 130, 44), parts = [];
    for (const sg of [-1, 1]) parts.push({ pts: catmull(zs.map(z => at((sg < 0 ? T.lo(z) : T.hi(z)) + 0.12 * Math.sin(z / 5 + sg), z, 0))) });
    for (const [z, d] of [[9, 0.5], [15, 0.8], [23, 0.4]]) { const q = at(T.hi(z) + d, z, 0), s0 = P.F / z / 10; parts.push(...move(tuftM(0, 0, 0.9 * s0), ([u, v]) => [q[0] + u, q[1] + v])); }
    const live = waterMarks(P, 10, 31, 6, 70, T.lo, T.hi, 0, 0.8);
    return [living("water", flatZ(28), 10, 2, parts, null, 0.75, live, { strip: z => [T.lo(z), T.hi(z)], stripType: "water" }), footbridge(P, T, P.zB, "water", 0, "water")];
  }
  PIECES.water = [null, P => (P.ground === "river" || !P.plan.stream ? null : streamPieces(P)), null];

  function sleeperZs(P) {
    const [z0, z1] = P.plan.sleepers, gap = P.C.portrait ? 6 : 7, out = [];
    for (let z = z0; z < z1; z += Math.max(1.2, (gap * z * z) / (P.C.camH * P.F))) out.push(z);
    return out;
  }
  const sleeperA = (P, z) => { const [z0, z1] = P.plan.sleepers; return (P.C.portrait ? 0.5 : 0.55) * Math.pow(clamp01(1 - (z - z0) / (z1 - z0)), 0.6); };
  function loopEl(P, zEnd) {
    const { at, plan } = P, T = plan.loop, Lx = plan.loopX, tie = plan.tie, zMax = zEnd ?? 1400, zs = geomZs(T.z0, zMax, zEnd ? 24 : 64), parts = [];
    let zFrog = T.z0;
    while (Lx(zFrog) < 2 * GAUGE) zFrog += 0.05;
    parts.push({ pts: catmull(zs.map(z => at(Lx(z) + GAUGE, z, 0))) }, { pts: catmull([zFrog, ...zs.filter(z => z > zFrog + 0.3)].map(z => at(Lx(z) - GAUGE, z, 0))) });
    for (const z of sleeperZs(P)) {
      const x = Lx(z);
      if (z < T.z0 || z > zMax || x < 0.15) continue;
      parts.push(fade(x > 2 * tie + 0.15 ? L(at(x - tie, z, 0), at(x + tie, z, 0)) : L(at(tie, z, 0), at(x + tie, z, 0)), sleeperA(P, z)));
    }
    return fixed("track2", flatZ(15), 9, 2, parts, null, 0.9, { strip: z => (z >= T.z0 && z <= zMax ? [Lx(z) - tie - 0.3, Lx(z) + tie + 0.3] : null), stripType: "track2" });
  }
  function homeSignal(P) {
    const { at, C, s } = P, x = -2.6, z = 20, [bx, by] = at(x, z, 0), k = C.ppm(z), sig = mount([L([0, 0], [0, -2.8]), L([-0.1, 0], [0.1, 0]), ell(0, -3.0, 0.2, 0.2, 10), ell(0, -3.5, 0.2, 0.2, 10)], bx, by, k);
    const heads = [disc(bx, by - 3.0 * k, 0.22 * k), disc(bx, by - 3.5 * k, 0.22 * k)];
    return living("track2", z, 9, 2, sig, heads, 0.9, () => { const a = 0.5 + 0.5 * Math.sin(s.t * 0.9); return [{ pts: [[bx - 0.55 * k, by - 3.0 * k], [bx - 0.9 * k, by - 3.0 * k]], a: 0.9 * a }, { pts: [[bx + 0.55 * k, by - 3.5 * k], [bx + 0.9 * k, by - 3.5 * k]], a: 0.9 * (1 - a) }]; }, { foot: [trunkAt(x, z)] });
  }
  function bufferStop(P) {
    const { at, C, plan } = P, z = plan.loop.end, x = plan.loopX(z), [bx, by] = at(x, z, 0), k = C.ppm(z);
    const shape = [L([-GAUGE, 0], [-GAUGE, -0.8]), L([GAUGE, 0], [GAUGE, -0.8]), ...rect(-1.0, -1.1, 2.0, 0.32), ell(-0.62, -0.94, 0.13, 0.13, 10), ell(0.62, -0.94, 0.13, 0.13, 10), fade(L([-GAUGE, -0.78], [-0.2, -0.2]), 0.6), fade(L([GAUGE, -0.78], [0.2, -0.2]), 0.6)];
    const hull = [[[-1.0, -0.78], [-1.0, -1.1], [1.0, -1.1], [1.0, -0.78], [GAUGE + 0.06, -0.78], [GAUGE + 0.06, 0], [GAUGE - 0.06, 0], [GAUGE - 0.06, -0.78], [-GAUGE + 0.06, -0.78], [-GAUGE + 0.06, 0], [-GAUGE - 0.06, 0], [-GAUGE - 0.06, -0.78]]];
    return fixed("track2", z, 9, 2, mount(shape, bx, by, k), hull.map(p => place(p, bx, by, k)), 0.9, { foot: [footAt(x - 1.0, x + 1.0, z, z + 0.6, ["track2"])] });
  }
  const railDesk = P => P.ground === "rail" && P.plan.loop;
  PIECES.track2 = [
    P => (railDesk(P) ? loopEl(P) : null),
    P => (railDesk(P) ? [loopEl(P), homeSignal(P)] : null),
    P => (railDesk(P) ? [loopEl(P, P.plan.loop.end), bufferStop(P)] : null),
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
      const hull = [place([[-3.2, 0], [-3.2, -2.4], [-3.7, -2.4], [0, -4.6], [3.7, -2.4], [3.2, -2.4], [3.2, 0]], bx, by, k), place(box(1.8, -3.3, 2.6, -5.35), bx, by, k), ...t1.hull.map(q => place(q, bx + 7.4 * k, by + 0.5 * k, k)), ...t2.hull.map(q => place(q, bx + 11.4 * k, by - 0.4 * k, k * 0.9))];
      const live = t => [0, 1, 2].map(i => fade({ pts: catmull(Array.from({ length: 5 }, (_, j) => { const u = i * 2.4 + j; return [bx + (2.2 + u * 0.36 * (1 + 0.15 * Math.sin(t * 0.4)) + 0.14 * Math.sin(t * 0.9 - u * 0.9)) * k, by + (-5.5 - u * 0.5) * k]; })) }, [0.75, 0.45, 0.22][i]));
      const { x, z } = Ly.farm;
      return living("farm", z, 12, 3, parts, hull, 0.85, live, { foot: [footAt(x - 3.2, x + 3.2, z, z + 6), trunkAt(x + 7.4, z), trunkAt(x + 11.4, z)] });
    },
    P => {
      if (!P.Ly.farm) return null;
      const { C, Ly, at } = P, [bx, by] = at(Ly.farm.x, Ly.farm.z), k = C.ppm(Ly.farm.z), still = slips([
        L([-5, 0], [-5, -3.6]), L([5, 0], [5, -3.6]), L([-5.2, -3.6], [0, -6.2]), L([0, -6.2], [5.2, -3.6]), L([-5.5, 0.02], [5.5, 0.02]),
        L([-1.6, 0], [-1.6, -2.4]), L([-1.6, -2.4], [1.6, -2.4]), L([1.6, -2.4], [1.6, 0]), fade(L([0, -2.4], [0, 0]), 0.6), L([-1.6, -2.4], [1.6, 0]), L([1.6, -2.4], [-1.6, 0]),
        L([7.2, 0], [7.2, -7.2]), L([8.9, 0], [8.9, -7.2]), S([7.2, -7.2], [8.05, -8.4], [8.9, -7.2]), L([7.0, -7.2], [9.1, -7.2]), fade(L([7.2, -3], [8.9, -3]), 0.6),
        L([11, 0], [11, -2.4]), L([17, 0], [17, -2.4]), L([10.8, -2.4], [14, -3.6]), L([14, -3.6], [17.2, -2.4]), L([10.8, 0.02], [17.2, 0.02]),
      ], 37, 0.06);
      const { x, z } = Ly.farm, foot = [footAt(x - 5, x + 5, z, z + 8), footAt(x + 7.2, x + 8.9, z, z + 1.7), footAt(x + 11, x + 17, z, z + 6)];
      return fixed("farm", Ly.farm.z, 12, 3, mount(still, bx, by, k), [place([[-5, 0], [-5, -3.6], [-5.2, -3.6], [0, -6.2], [5.2, -3.6], [5, -3.6], [5, 0]], bx, by, k), place([[7.2, 0], [7.2, -7.2], [8.05, -8.4], [8.9, -7.2], [8.9, 0]], bx, by, k), place([[11, 0], [11, -2.4], [10.8, -2.4], [14, -3.6], [17.2, -2.4], [17, -2.4], [17, 0]], bx, by, k)], 0.85, { foot });
    },
  ];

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

  const FAR = farTrains();
  const specsOf = (make, P) => (make ? [].concat(make(P)).filter(Boolean) : []);
  const STAGES = ["halt", "valley", "polder"], GROUNDS = ["rail", "road", "river"];
  const ORDER = ["weather", "house", "farR", "ground", "tall", "trees", "upright", "farL", "rows", "water", "edge", "track2", "farm", "span"];
  const DEPENDENT = ["house", "tall", "trees", "upright", "ground", "track2", "water", "rows", "edge", "farm", "span"];
  const NEAR_FIRST = ["track2", "water", "ground", "upright", "house", "tall", "trees"];
  const NEAR_REST = ["rows", "edge", "farm", "span", "water"];
  const OPEN = Object.assign({}, OPEN_AT, { track2: [68, 10], span: [64, 10] });
  delete OPEN.track;

  const straightLine = (P, lat, seed = 3, n = 9) => {
    const { C, hY, H, cx } = P, r = mulberry(seed + Math.round(lat * 10)), bottom = H + 6;
    return { pts: Array.from({ length: n }, (_, i) => { const y = lerp(hY + 0.5, bottom, i / (n - 1)); return [cx + (lat * (y - hY)) / C.camH + (i ? (r() - 0.5) * 0.5 : 0), y]; }) };
  };

  const worldRing = (P, x, z, r, h, n = 14) => ({ pts: catmull(Array.from({ length: n }, (_, i) => { const a = (i / n) * TAU; return P.at(x + Math.cos(a) * r, z + Math.sin(a) * r, h); }), true), closed: true });
  const horizontalMark = (P, x, z, w, wob, h = 0) => {
    const a = P.at(x, z, h), b = P.at(x + Math.min(w, 0.28 * z), z, h);
    return { pts: catmull([a, [lerp(a[0], b[0], 0.33), a[1] - wob], [lerp(a[0], b[0], 0.66), a[1] + wob * 0.8], b]) };
  };

  function signalBox() {
    const still = slips([...gable(1.7, 2.5, 3.7, 0.45), ...rect(-1.25, -2.0, 0.9, 0.85), ...rect(0.35, -2.0, 0.9, 0.85), L([-1.25, -1.15], [1.25, -1.15]),
      L([1.7, -0.9], [2.9, 0]), L([1.7, -0.45], [2.35, 0]), L([2.9, 0], [3.3, 0]), L([0.2, -3.7], [0.2, -4.7]), L([0.7, -3.4], [0.7, -4.7]), L([0.1, -4.7], [0.8, -4.7])], 73, 0.06);
    return { still, hull: [...gableHull(1.7, 2.5, 3.7, 0.45), box(0.1, -3.0, 0.8, -4.75)], live: smokeLive(0.45, -4.9, 1) };
  }

  function railGround(P) {
    const { at, C, plan } = P, parts = [straightLine(P, -GAUGE), straightLine(P, GAUGE), ...sleeperZs(P).map(z => fade(L(at(-plan.tie, z, 0), at(plan.tie, z, 0)), sleeperA(P, z)))];
    const rails = { type: "rails", z: flatZ(4), pens: 2, trace: 12, strip: plan.strips.rails, stripType: "rails", frame: () => ({ parts, x: 0, y: 0, k: 1, tone: 1 }) };
    if (C.portrait) return [rails];
    const x = -4.1, z = 12, sc = 0.62, [bx, by] = at(x, z, 0), k = C.ppm(z) * sc, sb = signalBox(), shed = mount(sb.still, bx, by, k), cover = solid(sb.hull.map(p => place(p, bx, by, k)));
    const live = t => move(sb.live(t, k), ([u, v]) => [bx + u * k, by + v * k]);
    return [rails, { type: "fore", z, pens: 2, trace: 12, foot: [footAt(x - 1.8 * sc, x + 3.3 * sc, z, z + 2.2)], frame: (age, tracing) => ({ parts: tracing ? shed : [...shed, ...live(age)], x: 0, y: 0, k: 1, hull: cover, tone: 0.95 }) }];
  }

  function centreDashes(P, z0, z1) {
    const out = [];
    for (let z = z0; z < z1; z += 5) out.push(fade(L(P.at(0, z, 0), P.at(0, z + 2, 0)), 0.85 * Math.pow(clamp01(1 - (z - z0) / (z1 - z0)), 0.5)));
    return out;
  }

  function roadGround(P) {
    const { C, plan } = P, rh = plan.roadHalf, parts = [straightLine(P, -rh, 3), straightLine(P, rh, 3), ...centreDashes(P, C.portrait ? 2 : 2.6, C.portrait ? 42 : 60)];
    return [{ type: "road", z: flatZ(4), pens: 2, trace: 12, strip: plan.strips.road, stripType: "road", frame: () => ({ parts, x: 0, y: 0, k: 1, tone: 1 }) }];
  }

  function riverBanks(P, R) {
    const { at, C } = P, phone = C.portrait, near = geomZs(phone ? 1.9 : 2.4, 160, 44), far = geomZs(160, phone ? 500 : 900, 10), parts = [], slope = 0.45;
    const edge = (sg, z) => (sg < 0 ? R.lo(z) : R.hi(z)) + 0.2 * Math.sin(z / 6 + sg * 1.3) + 0.08 * Math.sin(z / 1.7 + sg);
    for (const sg of [-1, 1]) {
      parts.push({ pts: catmull(near.map(z => at(edge(sg, z), z, 0))) }, fade({ pts: catmull(far.map(z => at(edge(sg, z), z, 0))) }, 0.45));
      parts.push(fade({ pts: catmull(near.map(z => at(edge(sg, z) - sg * slope, z, WATER_H))) }, 0.55));
      if (!phone) [7, 11, 17, 26].forEach((z, i) => { if ((i + (sg > 0 ? 1 : 0)) % 2) return; const q = at(edge(sg, z) + sg * 0.35, z, 0), s0 = P.F / z / 10; parts.push(...move(tuftM(0, 0, 1.5 * s0), ([u, v]) => [q[0] + u, q[1] + v])); });
    }
    return parts;
  }
  function riverGround(P) {
    const { s, C, plan } = P, R = plan.river, phone = C.portrait, parts = riverBanks(P, R), inner = { lo: z => R.lo(z) + 0.45, hi: z => R.hi(z) - 0.45 };
    const marks = waterMarks(P, phone ? 6 : 18, 77, 3.6, phone ? 40 : 60, inner.lo, inner.hi, WATER_H, 0.5);
    const rings = (phone ? [[0.4, 11, 1]] : [[-1.6, 10, 0], [1.4, 13, 1], [-0.8, 17, 2]]).map(([dx, z, i]) => t => { const p = frac(t / 7 + i * 0.37), r = 0.2 + (phone ? 0.7 : 0.9) * p; return fade(worldRing(P, R.c(z) + dx, z, r, WATER_H), 0.6 * (1 - p)); });
    return [
      { type: "river", z: flatZ(4), pens: 2, trace: 13, strip: plan.strips.river, stripType: "river", frame: (age, tracing) => ({ parts: tracing ? parts : [...parts, ...marks(age), ...rings.map(f => f(s.t))], x: 0, y: 0, k: 1, tone: 1 }) },
    ];
  }

  function groundSpecs(P, ground) {
    return ground === "rail" ? railGround(P) : ground === "road" ? roadGround(P) : riverGround(P);
  }

  const gable = (hw, wall, ridge, ov = 0.5) => [L([-hw, 0], [-hw, -wall]), L([hw, 0], [hw, -wall]), L([-hw - ov, -wall + 0.2], [0, -ridge]), L([0, -ridge], [hw + ov, -wall + 0.2]), L([-hw - ov, -wall + 0.2], [hw + ov, -wall + 0.2]), L([-hw - 0.4, 0.02], [hw + 0.4, 0.02]), fade(L([-hw - ov * 0.8, -wall + 0.5], [0, -ridge + 0.35]), 0.5), fade(L([hw + ov * 0.8, -wall + 0.5], [0, -ridge + 0.35]), 0.5)];
  const gableHull = (hw, wall, ridge, ov = 0.5) => [[[-hw, 0], [-hw, -wall + 0.2], [-hw - ov, -wall + 0.2], [0, -ridge], [hw + ov, -wall + 0.2], [hw, -wall + 0.2], [hw, 0]]];
  const smokeLive = (x, y, ph = 0) => (t) => [0, 1, 2].map(i => fade({ pts: catmull(Array.from({ length: 5 }, (_, j) => { const u = i * 2.4 + j; return [x + u * 0.36 * (1 + 0.15 * Math.sin(t * 0.4)) + 0.14 * Math.sin(t * 0.9 - u * 0.9 + ph), y - u * 0.5]; })) }, [0.75, 0.45, 0.22][i]));

  function busStop() {
    const still = slips([L([-2.3, 0], [-2.3, -2.4]), L([2.3, 0], [2.3, -2.4]), L([-2.9, -2.4], [2.9, -2.4]), L([-2.9, -2.4], [-2.9, -2.2]), L([2.9, -2.4], [2.9, -2.2]), fade(L([-2.3, -0.9], [2.3, -0.9]), 0.5),
      ...rect(-2.0, -2.1, 4.0, 1.5).map(c => fade(c, 0.6)), L([-1.6, -0.55], [1.6, -0.55]), L([-1.4, -0.55], [-1.4, 0]), L([1.4, -0.55], [1.4, 0]),
      L([4.0, 0], [4.0, -3.3]), ell(4.0, -3.6, 0.42, 0.42, 14), L([3.75, -3.6], [4.25, -3.6]), L([3.9, -3.85], [3.9, -3.35])], 61, 0.06);
    return { still, hull: [[[-2.3, 0], [-2.3, -2.4], [-2.9, -2.4], [2.9, -2.4], [2.3, -2.4], [2.3, 0]], disc(4.0, -3.6, 0.46)], live: () => [], top: [0, -2.4] };
  }
  function petrolCanopy() {
    const still = slips([L([-4.6, -3.6], [4.6, -3.6]), L([-4.8, -3.9], [4.8, -3.9]), L([-4.6, -3.6], [-4.8, -3.9]), L([4.6, -3.6], [4.8, -3.9]), L([-3.2, -3.6], [-3.2, 0]), L([3.2, -3.6], [3.2, 0]),
      ...rect(-1.6, -1.6, 0.7, 1.6), ...rect(0.9, -1.6, 0.7, 1.6), L([-1.45, -1.2], [-1.05, -1.2]), L([1.05, -1.2], [1.45, -1.2]), L([5.8, 0], [5.8, -5.4]), ...rect(5.1, -6.4, 1.4, 1.0), fade(L([5.3, -5.9], [6.3, -5.9]), 0.5)], 63, 0.06);
    return { still, hull: [[[-4.6, -3.6], [-4.8, -3.9], [4.8, -3.9], [4.6, -3.6]], box(-1.6, 0, -0.9, -1.6), box(0.9, 0, 1.6, -1.6), box(5.1, -5.4, 6.5, -6.4)], live: () => [], top: [0, -3.9] };
  }
  function shopFront() {
    const awn = Array.from({ length: 7 }, (_, i) => S([-2.8 + i * 0.8, -2.6], [-2.4 + i * 0.8, -2.2], [-2.0 + i * 0.8, -2.6]));
    const still = slips([L([-3.2, 0], [-3.2, -3.7]), L([3.2, 0], [3.2, -3.7]), L([-3.6, -3.7], [3.6, -3.7]), L([-3.6, -3.7], [-3.6, -4.0]), L([3.6, -3.7], [3.6, -4.0]), L([-3.6, -4.0], [3.6, -4.0]), L([-3.7, 0.02], [3.7, 0.02]),
      L([-2.8, -2.6], [2.8, -2.6]), ...awn, ...rect(-2.5, -2.0, 2.2, 1.6).map(c => fade(c, 0.7)), L([0.4, 0], [0.4, -2.0]), L([0.4, -2.0], [1.5, -2.0]), L([1.5, -2.0], [1.5, 0]), L([2.6, -3.0], [2.6, -3.5]), L([2.1, -3.5], [3.1, -3.5]),
      L([-1.2, -4.0], [-1.2, -5.1]), L([-0.8, -4.0], [-0.8, -5.1]), L([-1.3, -5.1], [-0.7, -5.1])], 65, 0.06);
    return { still, hull: [[[-3.2, 0], [-3.2, -3.7], [-3.6, -3.7], [-3.6, -4.0], [3.6, -4.0], [3.6, -3.7], [3.2, -3.7], [3.2, 0]], box(-1.3, -3.9, -0.7, -5.15)], live: smokeLive(-1.0, -5.3), top: [0, -4.0] };
  }
  function boatHouse() {
    const still = slips([...gable(3.0, 2.4, 4.4), ...rect(-1.4, -2.0, 2.8, 2.0).map(c => fade(c, 0.8)), arc(0, -2.0, 1.4, 0.7, Math.PI, TAU, 12), fade(L([0, -2.7], [0, 0]), 0.5)], 67, 0.06);
    return { still, hull: gableHull(3.0, 2.4, 4.4), live: () => [], top: [0, -4.4], feet: [[-3.0, 3.0]], bankAt: 3.6 };
  }
  function cottage() {
    const still = slips([...gable(3.2, 2.5, 4.8), ...rect(-2.4, -1.9, 1.0, 0.9), ...rect(1.4, -1.9, 1.0, 0.9), L([-0.45, 0], [-0.45, -1.7]), L([-0.45, -1.7], [0.45, -1.7]), L([0.45, -1.7], [0.45, 0]),
      L([1.6, -3.9], [1.6, -5.6]), L([2.2, -3.6], [2.2, -5.6]), L([1.5, -5.6], [2.3, -5.6]), ...rect(-0.6, -3.9, 1.2, 0.8).map(c => fade(c, 0.7)), L([-3.4, 0], [-6.2, 0]), L([-3.7, 0], [-3.7, -0.9]), L([-5.9, 0], [-5.9, -0.9]), L([-3.8, -0.9], [-6.0, -0.9])], 69, 0.06);
    return { still, hull: [...gableHull(3.2, 2.5, 4.8), box(1.5, -3.4, 2.3, -5.65)], live: smokeLive(1.9, -5.8), top: [0, -4.8], feet: [[-6.2, 3.7]] };
  }
  function waterMill() {
    const hub = [3.9, -1.45], R = 1.8, wheel = ph => [ell(hub[0], hub[1], R, R, 28), ...[0, 1, 2, 3, 4, 5].map(i => { const a = ph + (i * Math.PI) / 3; return L([hub[0], hub[1]], [hub[0] + Math.cos(a) * R, hub[1] + Math.sin(a) * R]); })];
    const still = slips([...gable(2.8, 3.2, 5.4), ...rect(-0.6, -2.0, 1.2, 2.0), L([-1.4, -3.2], [-1.4, -2.1]), ...rect(-1.9, -2.6, 0.9, 0.7).map(c => fade(c, 0.7)), L([2.8, -2.1], [3.9, -1.6]), fade(L([4.9, 0.4], [5.8, 0.55]), 0.5), fade(L([2.6, 0.42], [3.1, 0.5]), 0.5)], 71, 0.06);
    return { still: [...still, ...wheel(0).slice(0, 1)], hull: [...gableHull(2.8, 3.2, 5.4), disc(hub[0], hub[1], R + 0.05, 20)], live: t => wheel(t * 0.25).slice(1), top: [0, -5.4], feet: [[-2.9, 2.9], [hub[0] - R, hub[0] + R, ["river"]]], bankAt: 2.9 };
  }
  const roadHouses = [busStop, petrolCanopy, shopFront], riverHouses = [boatHouse, cottage, waterMill], phoneRiverHouses = [boatHouse, cottage, cottage];
  const hullSpan = sh => { const xs = sh.hull.flat().map(p => p[0]); return [Math.min(...xs), Math.max(...xs)]; };
  function phoneLot(P, sh) {
    const [lo, hi] = hullSpan(sh), limit = z => Math.min(...blockedAt(P.plan, z).map(b => b[0])) - 0.3;
    let z = PHONE.lotZ;
    while (z < 240 && P.worldX(PHONE.margin, z) + (hi - lo) > limit(z)) z += 1;
    const k = P.F / z;
    return [PHONE.margin - lo * k, P.C.yG(z), k, z];
  }
  function deskLot(P, sh) {
    const { C, Ly, plan } = P, z = Ly.room.z, x = P.ground === "river" && sh.bankAt != null ? plan.river.lo(z) - sh.bankAt : P.keepClear(Ly.room.x, z, 4.2);
    const [bx, by] = P.at(x, z);
    return [bx, by, C.ppm(z), z];
  }
  function houseFeet(P, sh, bx, k, z) {
    const spans = sh.feet ?? [hullSpan(sh)];
    return spans.map(([a, b, on]) => footAt(P.worldX(bx + a * k, z), P.worldX(bx + b * k, z), z, z + 5, on));
  }
  PIECES.house = [0, 1, 2].map(i => P => {
    const { C } = P, make = P.ground === "road" ? roadHouses[i] : P.ground === "river" ? (C.portrait ? phoneRiverHouses : riverHouses)[i] : houseMaker[i];
    const sh = make(C.portrait), [bx, by, k, z] = C.portrait ? phoneLot(P, sh) : deskLot(P, sh), still = mount(sh.still, bx, by, k), hull = sh.hull.map(p => place(p, bx, by, k));
    return living("house", z, i === 0 ? 16 : 18, 3, still, hull, 0.95, t => move(sh.live(t, k), ([x, y]) => [bx + x * k, by + y * k]), { foot: houseFeet(P, sh, bx, k, z) });
  });

  function spanEl(P, kind) {
    const { at, C, plan } = P, R = plan.river, z = C.portrait ? 62 : 72, lo = R.lo(z), hi = R.hi(z), xa = lo - 1.2, xb = hi + 1.2, parts = [];
    const deck = u => 1.4 + 0.3 * Math.sin(PI * u), xu = u => lerp(xa, xb, u), uOf = x => (x - xa) / (xb - xa);
    const top = h => ({ pts: catmull(Array.from({ length: 9 }, (_, i) => at(xu(i / 8), z, deck(i / 8) + h))) });
    const crest = Array.from({ length: 9 }, (_, i) => at(xu(i / 8), z, deck(i / 8) + 0.95)).reverse();
    parts.push(top(0), top(0.9), L(at(xa, z, deck(0) + 0.9), at(xa, z, 0)), L(at(xb, z, deck(1) + 0.9), at(xb, z, 0)), L(at(xa - 0.6, z, 0), at(lo, z, 0)), L(at(hi, z, 0), at(xb + 0.6, z, 0)));
    let under = [at(lo, z, WATER_H), at(hi, z, WATER_H)];
    if (kind === 0) {
      const n = 3, arches = [];
      for (let i = 0; i < n; i++) {
        const a0 = lerp(lo, hi, i / n) + (i ? 0.25 : 0), a1 = lerp(lo, hi, (i + 1) / n) - (i < n - 1 ? 0.25 : 0);
        const pts = Array.from({ length: 11 }, (_, j) => { const x = lerp(a0, a1, j / 10); return at(x, z, WATER_H + (deck(uOf(x)) - 0.15 - WATER_H) * Math.sin((PI * j) / 10)); });
        parts.push({ pts }); arches.push(...pts);
        if (i < n - 1) parts.push(L(at(a1, z, WATER_H), at(a1 + 0.5, z, WATER_H)));
      }
      under = arches;
    } else if (kind === 1) {
      for (let i = 0; i < 8; i++) { const u0 = i / 8, u1 = (i + 1) / 8, um = (u0 + u1) / 2; parts.push(L(at(xu(u0), z, deck(u0)), at(xu(um), z, deck(um) + 2.2)), L(at(xu(um), z, deck(um) + 2.2), at(xu(u1), z, deck(u1)))); }
      parts.push(top(2.2));
      for (const x of [lo + 0.1, (lo + hi) / 2, hi - 0.1]) parts.push(L(at(x, z, WATER_H), at(x, z, deck(uOf(x)))));
    } else {
      for (const u of [0.1, 0.5, 0.9]) { const x = xu(u); parts.push(L(at(x, z, deck(u) + 0.9), at(x, z, deck(u) + 3.4)), ell(...at(x, z, deck(u) + 3.6), (0.2 * P.F) / z, (0.1 * P.F) / z, 8)); }
      for (const x of [lo + 0.1, hi - 0.1]) parts.push(L(at(x, z, WATER_H), at(x, z, deck(uOf(x)))));
      for (let i = 0; i < 7; i++) parts.push(fade({ pts: catmull([at(xu(i / 6), z, deck(i / 6) + 0.9), at(xu((i + 0.5) / 6), z, deck((i + 0.5) / 6) + 0.2), at(xu((i + 1) / 6), z, deck((i + 1) / 6) + 0.9)]) }, 0.55));
    }
    const deckUnder = kind === 0 ? under : Array.from({ length: 9 }, (_, i) => at(lerp(lo, hi, i / 8), z, deck(uOf(lerp(lo, hi, i / 8))) - 0.05));
    const hull = [[at(xa, z, 0), at(lo, z, 0), ...deckUnder, at(hi, z, 0), at(xb, z, 0), ...crest]];
    const k = P.F / z, refl = [0.2, 0.5, 0.8].flatMap(u => { const [x, y] = at(lerp(lo, hi, u), z - 3, WATER_H); return [0, 1].map(i => fade(L([x - 0.5 * k, y + i * 0.5 * k], [x + 0.5 * k * (1 - i * 0.3), y + i * 0.5 * k]), 0.45 - i * 0.15)); });
    return fixed("span", z, 10, 3, [...parts, ...refl], hull, 0.85, { foot: [footAt(xa - 0.6, lo - 0.3, z - 0.3, z + 0.3), footAt(hi + 0.3, xb + 0.6, z - 0.3, z + 0.3)], bridge: { z, x0: xa, x1: xb, over: "river" } });
  }
  PIECES.span = [0, 1, 2].map(kind => P => (P.ground === "river" ? spanEl(P, kind) : null));

  const mirrorX = pts => pts.map(([x, y]) => [-x, y]).reverse();
  const sym = half => [...half, ...mirrorX(half)];
  function vehicleView(outline, windows, details, extraHull = []) {
    return { parts: [{ pts: closedPts(outline) }, ...windows.map(w => ({ pts: closedPts(w) })), ...extraHull.map(h => ({ pts: closedPts(h) })), ...details], hull: [outline, ...extraHull], holes: windows };
  }
  const tyreGap = (xo, xi, yb) => [[xi, 0], [xi, -yb], [-xi, -yb], [-xi, 0], [-xo, 0]];
  function carViews() {
    const outline = [[-0.84, 0], [-0.84, -0.3], [-0.9, -0.34], [-0.91, -0.72], [-0.86, -0.82], [-0.98, -0.86], [-1.0, -0.94], [-0.84, -0.97], [-0.74, -0.97], [-0.6, -1.34], [-0.48, -1.42], [0.48, -1.42], [0.6, -1.34], [0.74, -0.97], [0.84, -0.97], [1.0, -0.94], [0.98, -0.86], [0.86, -0.82], [0.91, -0.72], [0.9, -0.34], [0.84, -0.3], [0.84, 0], [0.62, 0], [0.62, -0.24], [-0.62, -0.24], [-0.62, 0]];
    const front = vehicleView(outline, [[[-0.66, -1.0], [0.66, -1.0], [0.53, -1.33], [-0.53, -1.33]]], [L([-0.88, -0.8], [0.88, -0.8]), ...rect(-0.34, -0.62, 0.68, 0.17), L([-0.9, -0.42], [0.9, -0.42]), ell(-0.66, -0.64, 0.14, 0.07, 10), ell(0.66, -0.64, 0.14, 0.07, 10), fade(L([-0.42, -1.04], [0.06, -1.1]), 0.5)]);
    const back = vehicleView(outline, [[[-0.6, -1.0], [0.6, -1.0], [0.49, -1.31], [-0.49, -1.31]]], [L([-0.88, -0.8], [0.88, -0.8]), ...rect(-0.86, -0.74, 0.24, 0.12), ...rect(0.62, -0.74, 0.24, 0.12), ...rect(-0.2, -0.6, 0.4, 0.13), L([-0.9, -0.42], [0.9, -0.42])]);
    return { w: 2.0, h: 1.42, front, back, lights: [[-0.66, -0.64], [0.66, -0.64]] };
  }
  function vanViews() {
    const side = [[-0.92, 0], [-0.92, -0.32], [-1.0, -0.36], [-1.0, -1.95], [-0.9, -2.2], [-0.75, -2.26]];
    const outline = [...side, ...mirrorX(side), ...tyreGap(0.92, 0.7, 0.26)];
    const mirrors = [[[-1.0, -1.34], [-1.2, -1.34], [-1.2, -1.66], [-1.0, -1.66]], [[1.0, -1.34], [1.0, -1.66], [1.2, -1.66], [1.2, -1.34]]];
    const front = vehicleView(outline, [[[-0.9, -1.3], [0.9, -1.3], [0.84, -1.98], [-0.84, -1.98]]], [L([-1.0, -1.22], [1.0, -1.22]), ...rect(-0.45, -0.98, 0.9, 0.28), ell(-0.72, -0.86, 0.16, 0.09, 10), ell(0.72, -0.86, 0.16, 0.09, 10), L([-1.0, -0.5], [1.0, -0.5]), fade(L([-0.6, -1.34], [0.1, -1.46]), 0.5)], mirrors);
    const back = vehicleView(outline, [[[-0.86, -1.32], [-0.1, -1.32], [-0.1, -1.95], [-0.86, -1.95]], [[0.1, -1.32], [0.86, -1.32], [0.86, -1.95], [0.1, -1.95]]], [L([0, -0.5], [0, -2.1]), ...rect(-0.98, -1.1, 0.12, 0.5), ...rect(0.86, -1.1, 0.12, 0.5), ...rect(-0.2, -0.78, 0.4, 0.13), L([-1.0, -0.5], [1.0, -0.5])], mirrors);
    return { w: 2.0, h: 2.26, front, back, lights: [[-0.72, -0.86], [0.72, -0.86]] };
  }
  function busViews() {
    const side = [[-1.12, 0], [-1.12, -0.34], [-1.25, -0.38], [-1.25, -2.95], [-1.18, -3.15], [-1.0, -3.25]];
    const outline = [...side, ...mirrorX(side), ...tyreGap(1.12, 0.86, 0.28)];
    const mirrors = [[[-1.25, -2.62], [-1.62, -2.7], [-1.62, -2.05], [-1.46, -2.05], [-1.46, -2.52], [-1.25, -2.48]], mirrorX([[-1.25, -2.62], [-1.62, -2.7], [-1.62, -2.05], [-1.46, -2.05], [-1.46, -2.52], [-1.25, -2.48]])];
    const panes = [[[-1.12, -1.25], [-0.05, -1.25], [-0.05, -2.58], [-1.08, -2.58]], [[0.05, -1.25], [1.12, -1.25], [1.08, -2.58], [0.05, -2.58]]];
    const front = vehicleView(outline, panes, [...rect(-0.95, -3.1, 1.9, 0.38), fade(L([-0.6, -2.91], [0.5, -2.91]), 0.6), ell(-0.95, -0.72, 0.13, 0.13, 10), ell(0.95, -0.72, 0.13, 0.13, 10), ...[-0.62, -0.78, -0.94].map(y => fade(L([-0.6, y], [0.6, y]), 0.6)), L([-1.25, -0.46], [1.25, -0.46])], mirrors);
    const back = vehicleView(outline, [[[-1.0, -2.15], [1.0, -2.15], [1.0, -2.88], [-1.0, -2.88]]], [...[-0.9, -1.05, -1.2, -1.35].map(y => fade(L([-0.8, y], [0.8, y]), 0.6)), ...rect(-1.18, -1.5, 0.16, 0.7), ...rect(1.02, -1.5, 0.16, 0.7), ...rect(-0.25, -0.72, 0.5, 0.16), L([-1.25, -0.46], [1.25, -0.46])], mirrors);
    return { w: 2.5, h: 3.25, front, back, lights: [[-0.95, -0.72], [0.95, -0.72]] };
  }
  const CARS = [carViews(), vanViews(), busViews()];

  const TRAVELLER_TYPES = ["ftrain", "car", "barge", "bird"];
  const phoneBusy = s => s.g.portrait && TRAVELLER_TYPES.some(type => s.alive(type));

  function spawnCar(s) {
    const st = s.stn;
    if (phoneBusy(s)) return null;
    if (st.ground !== "road" || st.plannedGround !== "road" || s.t < st.groundReady) return null;
    const { P } = st, C = P.C, r = s.rand, lane = r() < 0.5 ? -1 : 1, toward = lane < 0, kind = r() < 0.2 ? 2 : r() < 0.35 ? 1 : 0, car = CARS[kind], view = toward ? car.front : car.back;
    const near = (C.portrait ? 4.5 : 5.5) * Math.max(1, car.h / 1.42), far = rr(r, 110, 150), v = rr(r, 5.5, 8), z0 = toward ? far : near, z1 = toward ? near : far, life = Math.abs(z1 - z0) / v;
    const zOf = age => z0 + Math.sign(z1 - z0) * v * age;
    return {
      type: "car", life, fadeIn: toward ? 2.2 : 1.4, endDur: toward ? 1.2 : 6, zAt: zOf,
      frame(age) {
        const z = zOf(age), k = s.fit(C.ppm(z), car.w, C.portrait ? 12 : 18), [x, y] = P.at(lane * P.laneW, z, 0), glow = 0.7 + 0.3 * Math.sin(s.t * 2 + z);
        const parts = toward ? [...view.parts, ...car.lights.map(([lx, ly]) => ({ pts: [[lx - 0.2, ly], [lx + 0.2 * Math.sign(lx), ly]], a: 0.7 * glow }))] : view.parts;
        return { parts, x, y, k, hull: view.hull, holes: view.holes, tone: 0.95 };
      },
    };
  }

  function bargeViews() {
    const outline = [[-0.78, 0], [-1.0, -0.22], [-1.06, -0.55], [-0.9, -0.55], [-0.9, -1.5], [-0.78, -1.64], [0, -1.72], [0.42, -1.7], [0.42, -2.2], [0.6, -2.2], [0.6, -1.68], [0.78, -1.64], [0.9, -1.5], [0.9, -0.55], [1.06, -0.55], [1.0, -0.22], [0.78, 0]];
    const deck = [L([-1.06, -0.55], [1.06, -0.55]), fade(L([-0.86, -0.12], [0.86, -0.12]), 0.5)];
    const bow = vehicleView(outline, [[[-0.62, -0.95], [-0.2, -0.95], [-0.2, -1.35], [-0.62, -1.35]], [[0.2, -0.95], [0.62, -0.95], [0.62, -1.35], [0.2, -1.35]]], [...deck, fade(L([0, -0.55], [0, 0]), 0.6), ell(0, -0.32, 0.13, 0.1, 10)]);
    const stern = vehicleView(outline, [[[-0.44, -0.62], [-0.04, -0.62], [-0.04, -1.32], [-0.44, -1.32]], [[0.04, -0.62], [0.44, -0.62], [0.44, -1.32], [0.04, -1.32]]], [...deck, L([0.7, -0.6], [0.7, -0.95]), L([0.7, -0.95], [0.2, -1.05])]);
    return { w: 2.12, bow, stern };
  }
  const BARGE = bargeViews();

  function spawnBarge(s) {
    const st = s.stn;
    if (phoneBusy(s)) return null;
    if (st.ground !== "river" || st.plannedGround !== "river" || s.t < st.groundReady) return null;
    const { P } = st, C = P.C, R = P.plan.river, r = s.rand, toward = r() < 0.5, side = r() < 0.5 ? -1 : 1, v = 1.1, view = toward ? BARGE.bow : BARGE.stern;
    const zNear = C.portrait ? 9 : 12, zFar = C.portrait ? 70 : 95, z0 = toward ? zFar : zNear, z1 = toward ? zNear : zFar, life = Math.abs(z1 - z0) / v;
    const zOf = age => z0 + Math.sign(z1 - z0) * v * age, latOf = z => R.c(z) + side * 0.3 * R.hx(z);
    return {
      type: "barge", life, fadeIn: 4, endDur: 6, zAt: zOf,
      frame(age) {
        const z = zOf(age), k = s.fit(C.ppm(z), BARGE.w, C.portrait ? 10 : 16), [x, y] = P.at(latOf(z), z, WATER_H), t = s.t, sg = toward ? 1 : -1;
        const wake = [0, 1].flatMap(i => [-1, 1].map(d => fade(L([d * (1.1 + i * 0.25), 0.04 + i * 0.12], [d * (2.0 + i * 0.7), (0.16 + i * 0.22) * (toward ? 1 : 0.7)]), 0.5 - i * 0.2)));
        const smoke = [0, 1].map(i => fade({ pts: catmull(Array.from({ length: 5 }, (_, j) => [0.51 + j * 0.28 * sg + 0.1 * Math.sin(t * 0.8 - j), -2.3 - j * 0.42 - i * 0.2])) }, 0.6 - i * 0.2));
        return { parts: [...view.parts, ...wake, ...smoke], x, y, k, hull: view.hull, holes: view.holes, tone: 0.9 };
      },
    };
  }

  const pieceFor = (st, ground) => (st.Ps[ground] ??= pieceCtx(st.s, ground));
  function specsFor(st, slot, to, ground) {
    const P = pieceFor(st, ground);
    return P.C.portrait && !PHONE.cast.includes(slot) ? [] : specsOf(PIECES[slot]?.[to], P);
  }
  const openAt = slot => OPEN[slot] ?? [2, 8];

  function buildStation(s, stage, ground, r, opening) {
    const st = s.stn = { s, Ps: {}, cur: {}, v: {}, prevV: {}, ground, stage, clock: 0, timer: opening ? 92 : 6, queue: [], done: new Set(), lap: 0, groundBusy: 0, groundReady: 0, sched: [], rnd: r };
    const P = pieceFor(st, ground);
    st.P = P;
    const base = [["horizon", horizonEl(P)]];
    for (const [name, spec] of base) { const [born, trace] = openAt(name); st.cur[name] = [s.add({ ...spec, born, trace })]; }
    const [rb] = openAt("rails");
    st.cur.groundEl = groundSpecs(P, ground).map(spec => s.add({ ...spec, born: rb }));
    for (const slot of ORDER) {
      st.v[slot] = stage;
      const [born, trace] = openAt(slot);
      st.cur[slot] = specsFor(st, slot, stage, ground).map(spec => s.add({ ...spec, born, trace }));
    }
    const early = r() < 0.4;
    if (ground !== "rail") st.sched.push({ at: 38 + r() * 30, to: "rail" });
    else st.sched.push({ at: early ? 40 + r() * 25 : 215 + r() * 40, to: r() < 0.5 ? "road" : "river" });
    const lag = opening ? 90 : 0;
    st.sched.forEach(x => { x.at += lag; });
    return st;
  }

  function swapSlot(s, slot, to, ground) {
    const st = s.stn, old = st.cur[slot] ?? [], fresh = specsFor(st, slot, to, ground);
    st.prevV[slot] = st.v[slot]; st.v[slot] = to;
    if (!old.length && !fresh.length) return false;
    for (const e of old) s.retire(e, s.t, slot === "weather" ? 9 : 5, "fade");
    st.cur[slot] = fresh.map(spec => s.add({ ...spec, born: s.t + (old.length ? 6.5 : 1.5), trace: spec.trace }));
    return true;
  }

  function swapGround(s, to) {
    const st = s.stn, old = st.cur.groundEl ?? [], P = pieceFor(st, to), specs = groundSpecs(P, to);
    for (const e of old) s.retire(e, s.t, 5, "fade");
    const born = s.t + 6.5;
    st.cur.groundEl = specs.map(spec => s.add({ ...spec, born }));
    st.ground = to; st.P = P; st.s = s;
    st.groundBusy = born + Math.max(...specs.map(x => x.trace)) + 1; st.groundReady = st.groundBusy + 4;
  }

  const nextStage = v => (v + 1) % 3;
  const shownStage = (s, st) => { const e = st.cur.farR?.[0]; return e && s.t < e.born ? st.prevV.farR : st.v.farR; };

  function groundOps(st, to) {
    const portrait = st.P.C.portrait, lead = st.ground === "river" ? ["span", "house"] : [];
    let first = to === "rail" ? [] : to === "road" && !portrait ? ["track2", "ground", "upright"] : NEAR_FIRST;
    if (to === "river") first = first.filter(x => x !== "house");
    first = [...lead, ...first.filter(x => !lead.includes(x))];
    const rest = (to === "rail" ? ["ground", ...DEPENDENT] : ["house", "tall", "trees", ...NEAR_REST]).filter((x, i, all) => !first.includes(x) && all.indexOf(x) === i);
    return [...first.map(slot => ({ slot, ground: to })), { ground: to }, ...rest.map(slot => ({ slot, ground: to }))];
  }

  function lapOp(st) {
    if (st.done.size >= ORDER.length) { st.done.clear(); st.lap++; }
    return { slot: ORDER.find(x => !st.done.has(x)), ground: st.ground };
  }

  const TRAVELLERS = { road: ["car"], river: ["barge"] };
  function clearTravellers(s, leaving, to) {
    const types = [...(TRAVELLERS[leaving] ?? []), ...(to === "river" ? ["ftrain"] : [])];
    for (const e of s.els) if (types.includes(e.type) && s.t < s.endAt(e)) s.retire(e, s.t, 4, "fade");
  }

  function nextOp(st) {
    if (st.queue.length) return st.queue.shift();
    const due = st.sched[0];
    if (due && st.clock >= due.at && due.to !== st.plannedGround) { clearTravellers(st.s, st.ground, due.to); st.queue = groundOps(st, due.to); st.sched.shift(); st.plannedGround = due.to; }
    if (st.queue.length) return st.queue.shift();
    return lapOp(st);
  }

  function runOp(s, op) {
    const st = s.stn;
    if (op.ground !== undefined && op.slot === undefined) {
      swapGround(s, op.ground);
      const r = st.rnd;
      st.sched.push(op.ground === "rail" ? { at: st.clock + 160 + r() * 80, to: r() < 0.5 ? "road" : "river" } : { at: st.clock + 95 + r() * 40, to: "rail" });
      return true;
    }
    const slot = op.slot;
    st.done.add(slot);
    const dependent = DEPENDENT.includes(slot);
    const to = nextStage(st.v[slot]);
    return swapSlot(s, slot, to, dependent ? op.ground : st.ground);
  }

  function driftStep(s) {
    const st = s.stn;
    for (let i = 0; i < ORDER.length + 14; i++) if (runOp(s, nextOp(st))) return;
  }

  function spawnFarTrain2(s) {
    const st = s.stn, P = st.P, { C, F, W } = P, kind = st.v.farR;
    if (s.t < 12 || phoneBusy(s) || s.alive("ftrain") || st.ground === "river" || st.plannedGround === "river" || s.t < st.groundBusy) return null;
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

  function spawnBird2(s) {
    if (phoneBusy(s)) return null;
    const st = s.stn, P = st.P, { C, F, W, hY } = P, kind = st.v.farR, r = s.rand, ph = r() * 10;
    const z = rr(r, 70, 200), h = rr(r, 16, 34), dir = r() < 0.5 ? 1 : -1, span = kind === 2 ? 2.0 : 1.3, k = s.fit(F / z, span, C.portrait ? 11 : 13), v = (kind === 1 ? 10 : kind === 2 ? 7 : 7.5) * (F / z), half = 8 * k * 2;
    const y0 = C.portrait ? Math.max(0.08 * P.H, hY - (h - 1.7) * (F / z)) : Math.max(hY * 0.14, hY - (h - 1.7) * (F / z) * 0.55), life = (W + half * 2) / v;
    const offs = kind === 2 ? [[0, 0], [-1.7, 1.0], [-1.7, -1.0], [-3.4, 2.0], [-3.4, -2.0]] : kind === 1 ? [[0, 0], [-1.8, 0.9]] : Array.from({ length: 1 + Math.floor(r() * 2) }, (_, i) => [-i * (2.4 + r() * 1.5), (r() - 0.5) * 1.8 + i * 0.5]);
    return {
      type: "bird", z, life, endDur: 0,
      frame(age) {
        const x = dir > 0 ? -half + v * age : W + half - v * age, sw = kind === 1 ? 2.2 * k * Math.sin(age * 1.9 + ph) : 1.2 * k * Math.sin(age * 0.3 + ph);
        return { parts: offs.slice(0, C.portrait ? 2 : offs.length).map(([ox, oy], i) => gullM(ox, oy + 0.4 * Math.sin(age * 0.5 + i), flapOf(age * (kind === 2 ? 0.7 : kind === 1 ? 1.4 : 1), ph + i), span)), x, y: y0 + sw, k, dir, tone: kind === 0 ? 1.1 : 0.9 };
      },
    };
  }

  const stationTheme = () => ({
    id: "station", name: "Station",
    events: {
      ftrain: { first: 60, every: [70, 120], max: () => 1, spawn: spawnFarTrain2 },
      bird: { first: 18, every: [22, 42], max: () => 2, spawn: spawnBird2 },
      cloud: { first: 20, every: [34, 70], max: g => (g.portrait ? 1 : 3), spawn: s => spawnCloud(s) },
      car: { first: 14, every: [16, 32], max: g => (g.portrait ? 1 : 2), spawn: spawnCar },
      barge: { first: 20, every: [60, 90], max: () => 1, spawn: spawnBarge },
    },
  });

    const LOCO = (() => {
      const still = slips([
        ell(0, -2.1, 0.82, 0.82, 44), fade(ell(0, -2.1, 0.6, 0.6, 36), 0.6), ell(0, -2.1, 0.06, 0.06, 8),
        ...rect(-0.27, -3.5, 0.54, 0.56), ell(0, -3.22, 0.17, 0.17, 18),
        S([-0.14, -3.5], [-0.16, -3.8], [-0.42, -4.3], [-0.42, -4.5]), S([0.14, -3.5], [0.16, -3.8], [0.42, -4.3], [0.42, -4.5]), L([-0.42, -4.5], [0.42, -4.5]),
        L([-1.45, -1.32], [-1.45, -3.22]), L([1.45, -1.32], [1.45, -3.22]),
        S([-1.6, -3.2], [-0.9, -3.5], [-0.3, -3.6]), S([1.6, -3.2], [0.9, -3.5], [0.3, -3.6]),
        fade(L([-1.28, -2.45], [-1.28, -3.0], [-0.92, -3.05], [-0.92, -2.6]), 0.7), fade(L([1.28, -2.45], [1.28, -3.0], [0.92, -3.05], [0.92, -2.6]), 0.7),
        L([-1.55, -1.32], [1.55, -1.32]), L([-1.55, -1.06], [1.55, -1.06]), L([-1.55, -1.32], [-1.55, -1.06]), L([1.55, -1.32], [1.55, -1.06]),
        ell(-1.12, -1.19, 0.11, 0.11, 14), ell(1.12, -1.19, 0.11, 0.11, 14),
        S([-0.98, -1.06], [-0.94, -0.6], [-0.84, -0.14]), S([0.98, -1.06], [0.94, -0.6], [0.84, -0.14]), S([-0.84, -0.14], [0, -0.1], [0.84, -0.14]),
        ...[-0.5, -0.17, 0.17, 0.5].map(x => fade(L([x, -1.06], [x * 0.88, -0.12]), 0.45)),
        L([-0.12, -1.06], [-0.12, -0.92], [0.12, -0.92], [0.12, -1.06]),
      ], 101, 0.05);
      const circle = arc(0, -2.1, 0.82, 0.82, 0, TAU, 24).pts;
      const hull = [
        [[-1.6, -3.2], [-0.9, -3.5], [-0.3, -3.6], [0.3, -3.6], [0.9, -3.5], [1.6, -3.2], [1.45, -3.2], [1.45, -1.32], [1.55, -1.32], [1.55, -1.06], [0.98, -1.06], [0.94, -0.6], [0.84, -0.14], [0, -0.1], [-0.84, -0.14], [-0.94, -0.6], [-0.98, -1.06], [-1.55, -1.06], [-1.55, -1.32], [-1.45, -1.32], [-1.45, -3.2]],
        circle, [[-0.27, -2.9], [-0.27, -3.5], [-0.14, -3.5], [-0.42, -4.3], [-0.42, -4.5], [0.42, -4.5], [0.42, -4.3], [0.14, -3.5], [0.27, -3.5], [0.27, -2.9]],
      ];
      const WISP = [[0, 0], [0.3, -0.04], [0.6, -0.05], [0.84, -0.13], [0.99, -0.27], [0.98, -0.41], [0.86, -0.46]];
      const strand = (x, y, size, side, a, ph) => fade({ pts: catmull(WISP.map(([u, v], i) => [x + side * u * size, y + v * size * (1 + 0.1 * Math.sin(ph + i * 0.8))])) }, a);
      const wisp = (x, y, size, side, a, ph) => [strand(x, y, size, side, a, ph), strand(x + side * 0.08 * size, y + 0.07 * size, size * 0.82, side, a * 0.5, ph + 1.3)];
      function live(t, steam, bell) {
        const out = [...still];
        for (const j of [0, 1, 2]) out.push(fade({ pts: catmull(Array.from({ length: 6 }, (_, i) => [i * i * 0.1 + i * 0.1 + 0.25 * Math.sin(t * 0.6 - i * 0.7 + j * 2.1) * (i / 5) + (j - 1) * 0.12 * i, -4.6 - i * 0.5 - j * 0.3])) }, 0.6 - j * 0.15));
        if (steam > 0.01) for (const sd of [-1, 1]) for (const j of [0, 1, 2]) {
          const p = frac(t / 3.2 + j / 3 + (sd > 0 ? 0.17 : 0)), u = ease(p), a = 0.55 * steam * clamp01(p * 6) * Math.pow(1 - p, 1.3);
          out.push(...wisp(sd * (0.95 + 0.5 * u), -0.16 - 0.3 * u - 0.12 * j, 0.5 + 1.3 * u, sd, a, j * 2.1 + sd));
        }
        if (bell > 0.01) {
          const sw = 0.45 * Math.sin(t * 2.6) * bell;
          out.push(arc(-0.62, -3.05, 0.11, 0.15, Math.PI, TAU, 10), L([-0.74, -3.05], [-0.5, -3.05]), L([-0.62, -3.05], [-0.62 + 0.1 * Math.sin(sw), -2.95]));
        }
        return out;
      }
      return { still, live, hull: solid(hull) };
    })();

  const hash2 = (i, j, sd) => frac(Math.sin(i * 127.1 + j * 311.7 + sd * 74.7) * 43758.5453);
  function vnoise(x, y, sd) {
    const ix = Math.floor(x), iy = Math.floor(y), fx = x - ix, fy = y - iy, u = fx * fx * (3 - 2 * fx), v = fy * fy * (3 - 2 * fy);
    return lerp(lerp(hash2(ix, iy, sd), hash2(ix + 1, iy, sd), u), lerp(hash2(ix, iy + 1, sd), hash2(ix + 1, iy + 1, sd), u), v) * 2 - 1;
  }

  function dissolveField(g, ox, oy, sd) {
    const F = g.F, cell = Math.max(4, Math.round(F / 150)), nx = Math.ceil(g.W / cell) + 2, ny = Math.ceil(g.H / cell) + 2, ramp = 0.16 * F;
    const phi = new Float32Array(nx * ny), grain = new Float32Array(nx * ny);
    let phiMax = 0;
    for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
      const x = i * cell, y = j * cell, d = Math.hypot(x - ox, y - oy), k = j * nx + i;
      phi[k] = d * (1 + 0.3 * vnoise(x / (0.17 * F), y / (0.17 * F), sd)) + 0.03 * F * vnoise(x / (0.05 * F), y / (0.05 * F), sd + 1) * clamp01(d / (0.05 * F));
      grain[k] = 0.65 * vnoise(x / (0.011 * F), y / (0.011 * F), sd + 2) + 0.35 * vnoise(x / (0.035 * F), y / (0.035 * F), sd + 3);
      phiMax = Math.max(phiMax, phi[k]);
    }
    const small = document.createElement("canvas");
    small.width = nx; small.height = ny;
    const sctx = small.getContext("2d"), img = sctx.createImageData(nx, ny);
    for (let k = 0; k < nx * ny; k++) { img.data[k * 4] = 255; img.data[k * 4 + 1] = 255; img.data[k * 4 + 2] = 255; }
    let extent = phiMax;
    const radius = u => lerp(-1.3 * ramp, extent + 1.3 * ramp, 0.8 * u + 0.2 * ease(u));
    function measure(canvas) {
      sctx.clearRect(0, 0, nx, ny); sctx.imageSmoothingEnabled = true; sctx.imageSmoothingQuality = "high";
      const k = canvas.width / g.W;
      sctx.drawImage(canvas, (cell / 2) * k, (cell / 2) * k, canvas.width, canvas.height, 0, 0, (canvas.width / k - cell / 2) / cell, (canvas.height / k - cell / 2) / cell);
      const ink = sctx.getImageData(0, 0, nx, ny).data, weights = [];
      let total = 0;
      for (let k = 0; k < nx * ny; k++) if (ink[k * 4 + 3] > 1) { weights.push([phi[k], ink[k * 4 + 3]]); total += ink[k * 4 + 3]; }
      weights.sort((a, b) => a[0] - b[0]);
      let sum = 0;
      for (const [p, w] of weights) { sum += w; if (sum >= total * 0.995) return p; }
      return phiMax;
    }
    function mask(u, keepInside) {
      const r = radius(clamp01(u));
      for (let k = 0; k < nx * ny; k++) {
        const ahead = ((keepInside ? r - phi[k] : phi[k] - r) / ramp + 1.2 * grain[k]) * 2;
        img.data[k * 4 + 3] = 255 * clamp01(ahead);
      }
      sctx.putImageData(img, 0, 0);
      return small;
    }
    let measured = false;
    function apply(scene, u, keepInside) {
      scene.render();
      if (!measured) { extent = Math.min(phiMax, measure(scene.canvas)); measured = true; }
      const c = scene.canvas.getContext("2d"), dpr = scene.dpr;
      c.save(); c.setTransform(dpr, 0, 0, dpr, 0, 0);
      c.globalCompositeOperation = "destination-in"; c.imageSmoothingEnabled = true; c.imageSmoothingQuality = "high";
      c.drawImage(mask(u, keepInside), -cell / 2, -cell / 2, nx * cell, ny * cell);
      c.restore();
      return scene.canvas;
    }
    function dispose() { small.width = 1; small.height = 1; }
    return { apply, dispose };
  }

  const R8 = () => window.NoteScenes;

  R8().registerScene({
    id: "station",
    variants: GROUNDS,
    stages: STAGES,
    fixedPoints: ["the ground under the camera: rails, then a road, then a river, then rails again", "the horizon line", "the building lot at the left"],
    life: "Smoke and lamp glow, turning turbines, a far train on the horizon line, birds, clouds, snow when it is a halt; cars in the outer lanes of the road, a barge on the river.",
    settle: 90,
    open(s, entry) {
      const r = s.noteScene, ground = GROUNDS.includes(entry.variant) ? entry.variant : "rail", stage = Math.max(0, STAGES.indexOf(entry.stage));
      r.variant = ground; r.stage = STAGES[stage];
      const st = buildStation(s, stage, ground, mulberry(Math.floor(r.seed * 31 + 7)), r.opening);
      st.plannedGround = ground;
      return stationTheme();
    },
    update(s, dt, { drifting }) {
      const st = s.stn;
      st.clock += dt;
      if (!drifting) return;
      st.timer -= dt;
      if (st.timer > 0) return;
      driftStep(s);
      st.timer = 7.6 + st.rnd() * 2.4;
      s.noteScene.variant = st.ground; s.noteScene.stage = STAGES[shownStage(s, st)];
    },
    state(s) {
      const st = s.stn, settled = s.t >= st.groundBusy, tags = ["outdoor"];
      if (settled) tags.push(st.ground);
      if (settled && st.ground === "river") tags.push("water");
      const calm = settled && !s.alive("ftrain") && !s.alive("loco");
      return { variant: st.ground, stage: STAGES[shownStage(s, st)], tags, calm, handover: { scrollSpeed: 0, phase: s.t, landscape: STAGES[shownStage(s, st)], ground: st.ground } };
    },
    exits(s) { const st = s.stn, settled = st && s.t >= st.groundBusy; if (!settled) return ["T3"]; return settled && st.ground === "rail" ? ["T1", "T3", "T4"] : settled && st.ground === "river" ? ["T1", "T3", "T2"] : ["T1", "T3"]; },
  });

  R8().registerTransition({
    id: "T4",
    accepts: (f, t) => f.id === "station" && f.variant === "rail" && f.tags.includes("rail") && t.id === "wagon",
    create({ from, to, helpers: H, reducedMotion }) {
      if (reducedMotion) return { duration: 0.05, render(ctx) { H.paint(to, ctx); } };
      const s = from, st = s.stn, C = st.P.C, g = s.g, clock = { t: 0 };
      const zOf = t => 1800 * Math.exp(-(0.15 * t + 0.27 * 8 * (1 - Math.exp(-t / 8))));
      const zOut = C.portrait ? 7 : 6;
      let tOut = 0;
      while (zOf(tOut) > zOut) tOut += 0.05;
      const tEmpty = tOut + 5.5, tIn = tEmpty + 3, tDone = tIn + 5.5, duration = tDone + 0.5;
      const kOut = s.fit(C.ppm(zOut), 3, 12), ox = C.cx, oy = C.yG(zOut) - 2.1 * kOut;
      const out = dissolveField(g, ox, oy, 11), inward = dissolveField(g, ox, oy, 29);
      const u0 = g.F * 0.01;
      const plume = s.add({ type: "plume", z: 4000, born: s.t + 0.5, fadeIn: 3, frame: age => ({ parts: [0, 1].map(j => ({ pts: catmull(Array.from({ length: 6 }, (_, i) => [i * i * 0.22 + 0.5 * Math.sin(age * 0.7 - i + j * 2) * (i / 5), -0.6 - i * (1.1 - j * 0.25)])), a: 0.8 - j * 0.3 })), x: C.cx, y: C.hY, k: u0, tone: 0.6 }) });
      s.retire(plume, s.t + 7, 5);
      s.add({
        type: "loco", born: s.t, fadeIn: 4, zAt: () => zOf(clock.t),
        frame() {
          const z = zOf(clock.t), k = s.fit(C.ppm(z), 3, 12), near = clamp01((70 - z) / 40);
          return { parts: LOCO.live(s.t, near, near), hull: LOCO.hull, x: C.cx, y: C.yG(z), k, tone: toneOf(z) };
        },
      });
      return {
        duration,
        render(ctx, p, elapsed) {
          clock.t = elapsed;
          if (elapsed < tOut) { H.paint(from, ctx); return; }
          if (elapsed < tEmpty) { ctx.drawImage(out.apply(from, (elapsed - tOut) / (tEmpty - tOut), false), 0, 0, g.W, g.H); return; }
          if (elapsed < tIn) return;
          if (elapsed < tDone) { ctx.drawImage(inward.apply(to, (elapsed - tIn) / (tDone - tIn), true), 0, 0, g.W, g.H); return; }
          H.paint(to, ctx);
        },
        dispose() { out.dispose(); inward.dispose(); },
      };
    },
  });
})();
