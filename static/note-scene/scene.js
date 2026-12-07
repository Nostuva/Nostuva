const INK = "190,207,221";
const ALPHA = 0.27;
const TAU = Math.PI * 2;
const clamp01 = v => Math.max(0, Math.min(1, v));
const ease = v => v * v * (3 - 2 * v);
const lerp = (a, b, t) => a + (b - a) * t;
const frac = v => v - Math.floor(v);

function mulberry(seed) {
  let v = seed >>> 0;
  return () => {
    v = (v + 0x6d2b79f5) >>> 0;
    let t = v;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
function catmull(c, closed = false) {
  const n = c.length, at = i => (closed ? c[(i + n) % n] : c[Math.min(n - 1, Math.max(0, i))]);
  const out = [];
  for (let s = 0; s < (closed ? n : n - 1); s++) {
    const [a, b, d, e] = [at(s - 1), at(s), at(s + 1), at(s + 2)];
    for (let k = 0; k < 8; k++) {
      const t = k / 8, t2 = t * t, t3 = t2 * t;
      const f = (p, q, r, u) => 0.5 * (2 * q + (-p + r) * t + (2 * p - 5 * q + 4 * r - u) * t2 + (-p + 3 * q - 3 * r + u) * t3);
      out.push([f(a[0], b[0], d[0], e[0]), f(a[1], b[1], d[1], e[1])]);
    }
  }
  out.push(closed ? out[0] : c[n - 1]);
  return out;
}
const L = (...p) => ({ pts: p });
const S = (...p) => ({ pts: catmull(p) });
function arc(cx, cy, rx, ry, a, b, n = 28) {
  return { pts: Array.from({ length: n + 1 }, (_, i) => { const t = a + ((b - a) * i) / n; return [cx + Math.cos(t) * rx, cy + Math.sin(t) * ry]; }) };
}
const ell = (cx, cy, rx, ry, n = 40) => ({ ...arc(cx, cy, rx, ry, 0, TAU, n), closed: true });
const rect = (x, y, w, h) => [L([x, y], [x + w, y]), L([x + w, y], [x + w, y + h]), L([x + w, y + h], [x, y + h]), L([x, y + h], [x, y])];
const plen = p => { let s = 0; for (let i = 1; i < p.length; i++) s += Math.hypot(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]); return s; };
const fade = (c, a) => ({ ...c, a });
const move = (cs, f) => cs.map(c => ({ ...c, pts: c.pts.map(f) }));

function slips(cs, seed, over = 3.2) {
  const r = mulberry(seed), out = [], k = over / 3.2;
  for (const c of cs) {
    const p = c.pts;
    if (c.closed) {
      const n = p.length, cut = Math.max(2, Math.round(n * (0.04 + r() * 0.05))), st = Math.floor(r() * n);
      out.push({ ...c, closed: false, pts: [...p.slice(st), ...p.slice(0, st)].slice(cut) });
    } else if (p.length === 2) {
      const [a, b] = p, d = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1, ux = (b[0] - a[0]) / d, uy = (b[1] - a[1]) / d;
      const e1 = over * r() * 0.7 * Math.min(1, d / (20 * k)), e2 = over * (0.2 + r() * 0.8) * Math.min(1, d / (20 * k));
      const a2 = [a[0] - ux * e1, a[1] - uy * e1], b2 = [b[0] + ux * e2, b[1] + uy * e2], bend = (r() - 0.5) * 0.03 * d;
      out.push({ ...c, pts: Array.from({ length: 9 }, (_, i) => { const t = i / 8, s = Math.sin(t * Math.PI) * bend; return [a2[0] + (b2[0] - a2[0]) * t - uy * s, a2[1] + (b2[1] - a2[1]) * t + ux * s]; }) });
    } else {
      const a = p[p.length - 2], b = p.at(-1), d = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1, e = over * r() * 0.6;
      out.push({ ...c, pts: [...p.slice(0, -1), [b[0] + ((b[0] - a[0]) / d) * e, b[1] + ((b[1] - a[1]) / d) * e]] });
    }
  }
  return out;
}

function pathOf(points) {
  const pts = catmull(points), cum = [0];
  for (let i = 1; i < pts.length; i++) cum.push(cum[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  const total = cum.at(-1);
  const at = s => {
    s = Math.max(0, Math.min(total, s));
    let i = cum.findIndex(c => c >= s);
    if (i <= 0) i = 1;
    const f = (s - cum[i - 1]) / (cum[i] - cum[i - 1] || 1);
    return { p: [pts[i - 1][0] + (pts[i][0] - pts[i - 1][0]) * f, pts[i - 1][1] + (pts[i][1] - pts[i - 1][1]) * f], d: [pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]] };
  };
  return { total, at };
}

function journey(segs) {
  let total = 0;
  for (const s of segs) { s.from = total; total += s.T; }
  return {
    total,
    at(age) {
      const s = segs.find(q => age < q.from + q.T) ?? segs.at(-1), local = clamp01((age - s.from) / s.T);
      if (s.sit) return { p: s.sit, heading: s.heading ?? 0, sitting: true, local: age - s.from };
      const { p, d } = s.path.at(s.path.total * (s.ease ? ease(local) : local));
      return { p, heading: Math.atan2(d[1], d[0]), sitting: false, local: age - s.from };
    },
  };
}

function gullM(x, y, flap, span) {
  const w = span / 2, a = flap * span * 0.24, lift = span * 0.12;
  return { pts: S([x - w, y - a], [x - w * 0.45, y - a * 0.35 - lift], [x, y]).pts.concat(S([x, y], [x + w * 0.45, y - a * 0.35 - lift], [x + w, y - a]).pts.slice(1)) };
}
const flapOf = (t, ph) => (frac((t + ph) / 4.2) < 0.5 ? Math.sin((t + ph) * TAU / 0.62) : 0.3 + 0.08 * Math.sin(t * 2 + ph));

function geometry(W, H) {
  const portrait = H > W * 1.1;
  const F = Math.min(H, W * 1.6), hY = H * 0.42, camH = 3.5;
  return {
    W, H, F, hY, camH, portrait,
    u: (F / 100) * (portrait ? 0.72 : 1),
    lw: Math.max(1, Math.min(1.5, F / 960)),
    floor: Math.max(12, F * 0.011),
    yOnWater: z => hY + (camH * F) / z,
    yAt: (z, h) => hY + ((camH - h) * F) / z,
    zAtY: y => (camH * F) / (y - hY),
    ppm: z => F / z,
  };
}
const toneOf = z => 0.5 + 0.5 * clamp01((Math.log(4000) - Math.log(Math.max(z, 1))) / (Math.log(4000) - Math.log(30)));

const laneCache = new WeakMap();
function lanesOf(parts, n, explicit) {
  const hit = laneCache.get(parts);
  if (hit && hit.n === n) return hit;
  const lens = parts.map(c => plen(c.pts));
  let lanes = explicit, fill;
  if (lanes) fill = lanes.map(l => l.reduce((s, i) => s + lens[i], 0));
  else {
    lanes = Array.from({ length: n }, () => []); fill = Array(n).fill(0);
    parts.forEach((_, i) => { const k = fill.indexOf(Math.min(...fill)); lanes[k].push(i); fill[k] += lens[i]; });
  }
  const out = { n, lens, lanes, fill };
  laneCache.set(parts, out);
  return out;
}
const rgba = a => `rgba(${INK},${a})`;
function trail(ctx, pts, map, upto = Infinity) {
  let walked = 0, last = null;
  for (let i = 0; i < pts.length; i++) {
    let [x, y] = pts[i], stop = false;
    if (i > 0) {
      const seg = Math.hypot(x - pts[i - 1][0], y - pts[i - 1][1]);
      if (walked + seg > upto) { const f = (upto - walked) / (seg || 1); x = pts[i - 1][0] + (x - pts[i - 1][0]) * f; y = pts[i - 1][1] + (y - pts[i - 1][1]) * f; stop = true; }
      walked += seg;
    }
    const [mx, my] = map(x, y);
    const wx = mx + Math.sin(i * 0.29 + 1.3) * 0.3, wy = my + Math.cos(i * 0.31 + 1.3) * 0.3;
    i === 0 ? ctx.moveTo(wx, wy) : ctx.lineTo(wx, wy);
    last = [wx, wy];
    if (stop) break;
  }
  return last;
}
function strokeOne(ctx, pts, map, alpha, upto) {
  if (pts.length < 2 || alpha <= 0.004 || upto <= 0) return null;
  ctx.beginPath();
  const last = trail(ctx, pts, map, upto);
  ctx.strokeStyle = rgba(alpha);
  ctx.stroke();
  return last;
}
function strokeAll(ctx, parts, map, alpha) {
  if (alpha <= 0.004) return;
  ctx.beginPath();
  const rest = [];
  for (const c of parts) { if (c.a != null || c.upto != null) rest.push(c); else if (c.pts.length > 1) trail(ctx, c.pts, map); }
  ctx.strokeStyle = rgba(alpha);
  ctx.stroke();
  for (const c of rest) strokeOne(ctx, c.pts, map, alpha * (c.a ?? 1), c.upto ?? Infinity);
}
function penAt(ctx, at, alpha, r) {
  const g = ctx.createRadialGradient(at[0], at[1], 0, at[0], at[1], r);
  g.addColorStop(0, `rgba(226,234,240,${Math.min(0.9, alpha * 2.4)})`);
  g.addColorStop(1, "rgba(226,234,240,0)");
  ctx.fillStyle = g;
  ctx.fillRect(at[0] - r, at[1] - r, r * 2, r * 2);
}
function traceParts(ctx, parts, map, alpha, progress, n, penR, explicit) {
  const { lanes, lens, fill } = lanesOf(parts, n, explicit), reach = Math.max(...fill) * progress;
  for (const lane of lanes) {
    let left = reach, head = null;
    for (const i of lane) {
      if (left <= 0) break;
      head = strokeOne(ctx, parts[i].pts, map, alpha * (parts[i].a ?? 1), left) ?? head;
      left -= lens[i];
    }
    if (left < 0 && head && penR > 0) penAt(ctx, head, alpha, penR);
  }
}
function mapper(f) {
  const { x, y, k, dir = 1, rot = 0 } = f, co = Math.cos(rot), si = Math.sin(rot);
  return (lx, ly) => { const ax = lx * dir * k, ay = ly * k; return [x + ax * co - ay * si, y + ax * si + ay * co]; };
}

const sailboat = (() => {
  const u = ([x, y]) => [(x - 57) * 0.1, (y - 78) * 0.1];
  const still = move(slips([
    S([14, 62], [48, 66], [100, 60]), S([100, 60], [93, 72], [80, 79], [42, 80], [22, 75], [14, 62]),
    S([52, 5], [51.5, 35], [51, 64]), S([51, 9], [40, 28], [30, 45], [21, 57]), L([19, 57.5], [53, 59.5]),
    L([54, 13], [95, 59]), S([54, 13], [62, 34], [67, 57]), S([67, 57], [80, 58.5], [94, 59]),
    S([24, 70], [60, 72.5], [94, 66]),
  ], 31), u);
  const hull = [[[14, 62], [48, 66], [100, 60], [93, 72], [80, 79], [42, 80], [22, 75]], [[52, 5], [51, 64], [21, 57]], [[54, 13], [95, 59], [67, 57]]].map(p => p.map(u));
  return { still, hull, len: 8.6 };
})();

const fishingBoat = (() => {
  const still = slips([
    S([-3.8, -1.0], [-1.5, -0.85], [1.5, -0.95], [3.9, -1.6]),
    S([3.9, -1.6], [3.3, -0.5], [2.0, 0.1], [-2.6, 0.12], [-3.6, -0.3], [-3.8, -1.0]),
    fade(S([-3.6, -0.5], [0, -0.42], [3.4, -0.9]), 0.6),
    L([-2.4, -0.9], [-2.4, -2.75]), L([-2.65, -2.75], [-0.1, -2.75]), L([-0.3, -2.75], [-0.15, -0.92]),
    ...rect(-2.0, -2.4, 1.2, 0.6),
    L([-1.75, -2.75], [-1.75, -3.35]),
    L([1.4, -0.95], [1.4, -4.7]), L([1.4, -4.15], [3.5, -1.95]), L([3.5, -1.95], [3.5, -1.2]),
    L([1.4, -4.7], [0.75, -4.45]), L([0.75, -4.45], [1.4, -4.2]),
  ], 211, 0.22);
  const hull = [[[-3.8, -1.0], [-1.5, -0.85], [3.9, -1.6], [3.3, -0.5], [2.0, 0.1], [-2.6, 0.12], [-3.6, -0.3]], [[-2.4, -0.9], [-2.4, -2.75], [-0.1, -2.75], [-0.15, -0.92]]];
  return { still, hull, len: 7.7 };
})();

const ferry = (() => {
  const still = slips([
    S([-35, -4], [0, -4.4], [34, -4.6], [37, -6.2]), S([37, -6.2], [34.5, -2], [32, 0]), L([32, 0], [-32.5, 0]), S([-32.5, 0], [-34.5, -2], [-35, -4]),
    L([-21, -4.3], [-21, -9]), L([-21, -9], [15, -9]), L([15, -9], [18, -4.5]),
    L([-15, -9], [-15, -12]), L([-15, -12], [6, -12]), L([6, -12], [8, -9]),
    fade(L([-19, -6.6], [13, -6.6]), 0.6),
    L([-6.5, -12], [-6, -17]), L([-2, -12], [-2.4, -17]), L([-6.2, -17], [-2.2, -17]),
  ], 311, 0.8);
  const hull = [[[-35, -4], [37, -6.2], [32, 0], [-32.5, 0]], [[-21, -4.3], [-21, -9], [-15, -9], [-15, -12], [6, -12], [8, -9], [15, -9], [18, -4.5]], [[-6.5, -12], [-6, -17], [-2.4, -17], [-2, -12]]];
  return { still, hull, len: 72 };
})();

function fishParts(t, swim = 1) {
  const bend = x => 0.045 * swim * clamp01((0.25 - x) / 0.8) * Math.sin(7 * x - 9 * t);
  const B = pts => pts.map(([x, y]) => [x, y + bend(x)]);
  return [
    { pts: B(catmull([[0.5, 0], [0.33, -0.11], [0.02, -0.13], [-0.3, -0.07], [-0.42, -0.02]])) },
    { pts: B(catmull([[0.5, 0], [0.31, 0.09], [0, 0.1], [-0.3, 0.05], [-0.42, 0.02]])) },
    { pts: B([[-0.42, -0.02], [-0.57, -0.13], [-0.51, 0], [-0.57, 0.13], [-0.42, 0.02]]) },
    { pts: B(catmull([[0.06, -0.125], [-0.05, -0.2], [-0.15, -0.11]])) },
    { pts: catmull([[0.31, -0.08], [0.27, 0], [0.31, 0.07]]) },
    ell(0.39, -0.035, 0.016, 0.016, 10),
  ];
}

const BUTTERFLY = (() => {
  const fore = [[3, -1.8], [6, -8], [7, -15], [4.5, -21.5], [0, -21], [-4.5, -17], [-4, -10], [0, -2.2]];
  const foreBand = [[4.6, -18.2], [1, -18], [-2.4, -15.5], [-2.6, -11]];
  const hind = [[-0.5, -2.2], [-2.5, -8], [-7, -13.5], [-12, -13], [-14.5, -8.5], [-13, -4.5], [-6, -1.6]];
  const hindBand = [[-5, -10.6], [-9.5, -11], [-12, -8]];
  const vein = [[1.5, -3], [2.2, -11], [1, -17]];
  return (t, sitting) => {
    const f = sitting ? 0.55 + 0.4 * Math.max(0, Math.sin(t * 1.3)) : (t % 5 > 3.8 ? 0.95 : 0.15 + 0.85 * Math.abs(Math.cos((Math.PI * t) / 0.46)));
    const out = [ell(-5, 0, 7.5, 1.3), ell(2.2, 0, 2.6, 1.9), ell(6, 0, 1.4, 1.4)];
    for (const sg of [-1, 1]) {
      const flip = pts => pts.map(([x, y]) => [x * (0.85 + 0.15 * f), -sg * y * f]);
      out.push({ pts: catmull(flip(fore), true) }, { pts: catmull(flip(hind), true) }, { pts: catmull(flip(foreBand)) }, { pts: catmull(flip(hindBand)) }, { pts: catmull(flip(vein)) });
      out.push(S([7, sg * 0.8], [10.5, sg * 2.5], [13.5, sg * 5.5]), ell(13.8, sg * 6, 0.8, 0.8, 10));
    }
    return out;
  };
})();

const BEE = (() => {
  const UP = [[-1, -2.4], [0.6, -7], [4, -9.4], [5.6, -8], [2.8, -4]];
  const BACK = [[-0.6, -2.4], [3, -4.4], [8, -5.2], [8.4, -3.8], [3.4, -2.4]];
  const body = [
    ell(-1.5, 0, 2.6, 2.6, 16), ell(-5.6, 0.4, 1.9, 1.9, 14),
    { pts: catmull([[0.6, -2.4], [5, -3.3], [8.6, -0.9], [9.9, 1.2], [6, 3.4], [1.2, 2.7]], true) },
    S([4, -3.1], [4.6, 0.1], [4, 3.3]), S([6.9, -2.3], [7.5, 0.4], [6.9, 2.8]), L([9.9, 1.2], [11.4, 1.7]),
    S([-6.6, -1.2], [-7.6, -3.6], [-9.1, -4.2]),
  ];
  return (t, sitting) => {
    const wing = sitting || Math.floor(t * 24) % 2 === 0 ? UP : BACK;
    const out = [...body, { pts: catmull(wing, true) }, fade({ pts: catmull(wing.map(([x, y]) => [x + 1.6, y + 0.6]), true) }, 0.6)];
    if (sitting) out.push(L([-2.6, 2.4], [-3.6, 4.6]), L([-1.4, 2.6], [-1.2, 4.8]), L([0, 2.4], [1, 4.6]));
    else out.push(L([-2, 2.5], [-0.5, 4]), L([0, 2.5], [1.6, 3.8]));
    return out;
  };
})();

const leaf = (bx, by, deg, len, wid) => {
  const a = (deg * Math.PI) / 180, ux = Math.cos(a), uy = Math.sin(a), nx = -uy, ny = ux;
  const at = (t, o) => [bx + ux * len * t + nx * o * wid, by + uy * len * t + ny * o * wid];
  return { pts: catmull([at(0, 0), at(0.3, 0.42), at(0.7, 0.36), at(1, 0), at(0.7, -0.36), at(0.3, -0.42)], true) };
};
const FLOWER_DESIGNS = [
  { base: [27, 93], land: [25, 37], parts: [S([27, 93], [24, 75], [26, 58], [25, 45]), leaf(25.5, 72, -140, 11, 5), ell(25, 42, 3, 3),
    ...Array.from({ length: 8 }, (_, i) => { const a = (i * Math.PI) / 4; return leaf(25 + 3.2 * Math.cos(a), 42 + 3.2 * Math.sin(a), (a * 180) / Math.PI, 7.5, 4); })] },
  { base: [56, 93], land: [56, 21], parts: [S([56, 93], [57, 70], [55, 50], [56, 38.5]), leaf(56.5, 90, -108, 28, 5),
    S([49, 26], [49.5, 34], [56, 38.5], [62.5, 34], [63, 26]), S([49, 26], [52.5, 29.5], [56, 23.5]), S([56, 23.5], [59.5, 29.5], [63, 26]), S([52.5, 27.5], [56, 21.5], [59.5, 27.5])] },
  { base: [86, 93], land: [88, 41], parts: [S([86, 93], [88, 76], [87, 60], [88, 51]), leaf(87.5, 68, -40, 10, 5), ell(88, 48, 2.6, 2.6),
    ...Array.from({ length: 6 }, (_, i) => { const a = (i * Math.PI) / 3 + 0.3; return leaf(88 + 2.8 * Math.cos(a), 48 + 2.8 * Math.sin(a), (a * 180) / Math.PI, 7, 4.5); })] },
  { base: [50, 93], land: [53, 30], parts: [S([50, 93], [49, 74], [51, 55], [50, 40]), leaf(49.5, 80, -150, 13, 5), leaf(50.5, 66, -30, 11, 4.5),
    S([50, 40], [52, 35], [54, 31]), S([50, 40], [46.5, 36], [44, 33.5]), S([50, 40], [50.5, 34], [50, 29]),
    ell(54.5, 30, 2.2, 2.2), ell(43.6, 33, 2, 2), ell(50, 28.2, 2.1, 2.1), ell(47, 31, 1.6, 1.6)] },
].map((d, i) => {
  const shift = ([x, y]) => [x - d.base[0], y - d.base[1]];
  return { parts: move(slips(d.parts, 111 + i), shift), land: shift(d.land) };
});

const lobe = (cx, cy, w) => [
  S([cx - w, cy], [cx - w * 0.7, cy - w * 0.3], [cx - w * 0.25, cy - w * 0.36], [cx + w * 0.2, cy - w * 0.42], [cx + w * 0.65, cy - w * 0.3], [cx + w * 1.05, cy - w * 0.02]),
  S([cx - w, cy], [cx - w * 0.3, cy + w * 0.16], [cx + w * 0.4, cy + w * 0.12], [cx + w * 1.05, cy - w * 0.02]),
  fade(L([cx - w * 0.4, cy + w * 0.12], [cx - w * 0.46, cy + w * 0.26]), 0.6), fade(L([cx + w * 0.3, cy + w * 0.1], [cx + w * 0.26, cy + w * 0.24]), 0.6),
];
const lobeHull = (cx, cy, w) => [[cx - w, cy], [cx - w * 0.6, cy - w * 0.34], [cx + w * 0.2, cy - w * 0.42], [cx + w * 1.05, cy - w * 0.02], [cx + w * 0.4, cy + w * 0.12], [cx - w * 0.3, cy + w * 0.16]];
const tuftM = (x, y, s) => [S([x, y], [x - 0.12 * s, y - 0.5 * s], [x - 0.3 * s, y - 0.9 * s]), S([x + 0.1 * s, y], [x + 0.14 * s, y - 0.6 * s], [x + 0.1 * s, y - 1.1 * s]), S([x + 0.2 * s, y], [x + 0.42 * s, y - 0.45 * s], [x + 0.75 * s, y - 0.72 * s])];

const ISLAND = (() => {
  const rockTop = [[-34, 0.2], [-31.5, -0.8], [-29, -1.3], [-26.5, -1.1], [-24, -2.2], [-21, -3.1], [-17.5, -4.4], [-13.5, -5.1], [-9, -5.6], [-4, -5.95], [0, -6.05], [4, -5.95], [8, -5.6], [11.5, -6.1], [15, -7.0], [19, -7.5], [24, -7.7], [30, -8.4], [38, -8.8], [48, -9.1]];
  const hw = y => 2.6 - ((-6.05 - y) / 13.95) * 0.8;
  const ring = y => arc(0, y, hw(y), 0.3, Math.PI, TAU, 20);
  const rock = [
    S(...rockTop), ...[[-33.5, -30], [-24, -21.5], [-15, -10.5], [-6.5, 7], [12.5, 18.5], [24.5, 33], [38, 46]].map(([a, b]) => fade(S([a, 0.32], [(a + b) / 2, 0.38], [b, 0.3]), 0.6)),
    S([-29, -1.1], [-27, -0.6], [-25, -0.8]), S([-22, -2.6], [-20, -2.0], [-17.5, -2.4], [-15, -1.6]), S([-12.5, -4.9], [-12, -3.4], [-12.6, -1.8], [-12.1, -0.5]),
    S([-6, -5.7], [-4, -4.6], [-1, -4.4], [2, -3.9]), S([5.5, -5.8], [6.2, -4.0], [5.6, -2.2], [6.3, -0.6]), S([12.5, -6.3], [13.4, -4.7], [12.8, -2.9]),
    S([16, -6.9], [19, -5.6], [22, -5.9], [25, -5.1]), S([27, -7.9], [27.8, -5.8], [27.2, -3.6], [28, -1.4]), S([33, -8.4], [34, -6.4], [33.5, -4.0]),
    arc(-27.5, 0.15, 1.8, 0.9, Math.PI, TAU, 14), arc(-19, 0.15, 2.4, 1.2, Math.PI, TAU, 14), arc(-8, 0.15, 1.6, 0.8, Math.PI, TAU, 14),
    arc(9.5, 0.15, 2.8, 1.3, Math.PI, TAU, 14), arc(21, 0.15, 3.2, 1.6, Math.PI, TAU, 14), arc(35, 0.15, 2.6, 1.3, Math.PI, TAU, 14),
  ];
  const tower = [
    L([-3.1, -6.05], [3.1, -6.05]), L([-3.1, -6.05], [-3.0, -6.7]), L([3.1, -6.05], [3.0, -6.7]), L([-3.0, -6.7], [3.0, -6.7]),
    S([-2.6, -6.7], [-2.38, -11], [-2.08, -16], [-1.8, -20]), S([2.6, -6.7], [2.38, -11], [2.08, -16], [1.8, -20]),
    S([-0.6, -6.7], [-0.6, -8.0], [0, -8.5], [0.6, -8.0], [0.6, -6.7]),
    ring(-9.6), ring(-11.4), ...rect(0.25, -13.4, 0.5, 0.9), ring(-14.6), ring(-16.4), ...rect(-0.75, -18.4, 0.45, 0.8),
    L([-2.75, -20], [2.75, -20]), L([-2.75, -20], [-2.6, -20.35]), L([2.75, -20], [2.6, -20.35]), L([-2.6, -20.35], [2.6, -20.35]),
    L([-2.65, -21.2], [2.65, -21.2]), ...Array.from({ length: 9 }, (_, i) => L([-2.6 + i * 0.65, -20.35], [-2.6 + i * 0.65, -21.2])),
    L([-1.3, -21.2], [-1.3, -23.0]), L([1.3, -21.2], [1.3, -23.0]), fade(L([-0.43, -21.2], [-0.43, -23.0]), 0.7), fade(L([0.43, -21.2], [0.43, -23.0]), 0.7), fade(L([-1.3, -22.1], [1.3, -22.1]), 0.6),
    L([-1.65, -23.0], [1.65, -23.0]), S([-1.55, -23.0], [-1.15, -23.85], [0, -24.25], [1.15, -23.85], [1.55, -23.0]),
    ell(0, -24.5, 0.17, 0.17, 10), L([0, -24.67], [0, -25.5]), L([0, -25.35], [0.65, -25.2]),
  ];
  const cottage = [
    L([-10.2, -5.5], [-10.2, -8.15]), L([-4.7, -5.9], [-4.7, -8.15]),
    L([-10.8, -8.1], [-7.45, -10.5]), L([-7.45, -10.5], [-4.1, -8.1]), L([-10.8, -8.1], [-4.1, -8.1]),
    L([-9.2, -5.6], [-9.2, -7.3]), L([-9.2, -7.3], [-8.3, -7.3]), L([-8.3, -7.3], [-8.3, -5.65]),
    ...rect(-6.6, -7.7, 1.0, 0.85), fade(L([-6.1, -7.7], [-6.1, -6.85]), 0.7), fade(L([-6.6, -7.27], [-5.6, -7.27]), 0.7),
    L([-5.6, -9.0], [-5.6, -10.7]), L([-5.0, -8.6], [-5.0, -10.7]), L([-5.75, -10.7], [-4.85, -10.7]),
  ];
  const pines = [
    S([-15.5, -4.9], [-15.3, -7.5], [-14.6, -10.2], [-14.1, -11.2]), L([-14.8, -9.6], [-12.9, -10.3]), L([-15.1, -8.8], [-16.4, -9.9]),
    ...lobe(-14.6, -11.4, 2.6), ...lobe(-12.4, -10.4, 1.9), ...lobe(-16.6, -10.0, 1.6),
    S([-20, -3.4], [-19.9, -5.2], [-19.4, -6.9]), ...lobe(-19.2, -7.1, 1.7), ...lobe(-20.6, -6.4, 1.1),
    S([9.5, -5.7], [9.7, -8.0], [10.3, -10.4]), L([9.8, -8.8], [11.8, -9.5]), ...lobe(10.6, -10.6, 2.2), ...lobe(12.2, -9.6, 1.5), ...lobe(8.9, -9.4, 1.3),
  ];
  const ground = [
    ...tuftM(-16.5, -4.6, 0.9), ...tuftM(-11, -5.4, 0.8), ...tuftM(4.6, -5.9, 0.7), ...tuftM(14, -6.8, 0.9), ...tuftM(18.5, -7.4, 0.8), ...tuftM(-23.2, -2.4, 0.7),
    fade(S([-9.4, -5.45], [-13, -4.75], [-17, -3.5], [-21.5, -2.2], [-25.5, -1.2]), 0.55),
    L([-26.5, -1.2], [-34.8, -1.05]), L([-26.5, -0.9], [-34.8, -0.75]), L([-29.5, -1.15], [-29.5, 0.35]), L([-32.2, -1.1], [-32.2, 0.35]), L([-34.6, -1.05], [-34.6, 0.35]),
  ];
  const still = slips([...rock, ...tower, ...cottage, ...pines, ...ground], 23, 0.25);
  const skiff = [S([-38.6, -0.35], [-37.8, 0.1], [-35.6, 0.12], [-34.9, -0.45]), L([-38.6, -0.35], [-34.9, -0.45]), L([-37, -0.38], [-37, -0.12])];
  const hull = [
    [...rockTop, [48, 0.4], [-35, 0.4]],
    [[-3.1, -6.05], [-2.6, -6.7], [-1.8, -20], [-2.75, -20], [-2.65, -21.2], [-1.3, -21.2], [-1.55, -23], [-1.15, -23.85], [0, -24.25], [1.15, -23.85], [1.55, -23], [1.3, -21.2], [2.65, -21.2], [2.75, -20], [1.8, -20], [2.6, -6.7], [3.1, -6.05], [3.1, -5.5], [-3.1, -5.5]],
    [[-10.2, -5.4], [-10.2, -8.1], [-10.8, -8.1], [-7.45, -10.5], [-4.1, -8.1], [-4.7, -8.1], [-4.7, -5.8]], [[-5.6, -9], [-5.6, -10.7], [-5, -10.7], [-5, -8.6]],
    lobeHull(-14.6, -11.4, 2.6), lobeHull(-12.4, -10.4, 1.9), lobeHull(-16.6, -10.0, 1.6), lobeHull(-19.2, -7.1, 1.7), lobeHull(-20.6, -6.4, 1.1), lobeHull(10.6, -10.6, 2.2), lobeHull(12.2, -9.6, 1.5), lobeHull(8.9, -9.4, 1.3),
    [[-15.6, -4.9], [-14.3, -11], [-13.9, -11], [-15.2, -4.9]], [[9.4, -5.7], [10.2, -10.4], [10.5, -10.4], [9.8, -5.7]],
  ];
  const tracing = [...still, ...skiff];
  function live(t) {
    const out = [...still];
    const bob = 0.08 * Math.sin(t * 1.3), tilt = 0.03 * Math.sin(t * 1.3 + 0.8);
    out.push(...move(skiff, ([x, y]) => [x, y + bob + (x + 36.7) * tilt]), L([-35.2, -0.45 + bob], [-34.3, -1.05]));
    for (const strand of [0, 1]) {
      const pts = Array.from({ length: 8 }, (_, i) => { const s = i / 7; return [-5.3 + s * 2.6 * (1 + 0.15 * Math.sin(t * 0.4 + strand)) + 0.28 * Math.sin(t * 0.9 - i * 0.9 + strand * 2), -10.9 - s * 3.3 - strand * 0.4]; });
      out.push(fade({ pts: catmull(pts) }, 0.55 - strand * 0.2));
    }
    const on = clamp01(t / 2), th = (t / 11) * TAU;
    for (const a of [th, th + Math.PI]) {
      const c = Math.cos(a);
      if (Math.abs(c) < 0.16) continue;
      const sx = c > 0 ? 1.3 : -1.3, ex = 18 * c, spread = 0.4 + 2.2 * Math.abs(c);
      out.push(fade(L([sx, -22.6], [ex, -22.1 - spread]), 0.35 * on), fade(L([sx, -21.6], [ex, -22.1 + spread]), 0.35 * on));
    }
    return out;
  }
  return { tracing, live, hull, rockTop };
})();

function placeIsland(g) {
  const zI = g.zAtY(g.hY + g.H * (g.portrait ? 0.04 : 0.06));
  return { z: zI, x: g.W - Math.min(0.33 * g.F, 0.14 * g.W), y: g.yOnWater(zI), k: g.ppm(zI) };
}

const DUNE = (() => {
  const top = [[-2, -40], [5, -41.6], [12, -41], [19, -38], [26, -33.5], [33, -27.5], [40, -21], [47, -15.5], [55, -11.5], [64, -8.8], [76, -6.9], [90, -5.3], [105, -3.4], [120, -0.8], [134, 4]];
  const topPts = catmull(top);
  const still = slips([
    { pts: topPts },
    fade(S([3, -33], [11, -34], [19, -31.5]), 0.6), fade(S([9, -22], [18, -22.5], [27, -19]), 0.5),
    fade(arc(14, -12, 3, 0.6, Math.PI, TAU, 12), 0.45), fade(arc(25, -8, 3.5, 0.7, Math.PI, TAU, 12), 0.45), fade(arc(7, -6, 3, 0.6, Math.PI, TAU, 12), 0.45), fade(arc(33, -14, 2.6, 0.5, Math.PI, TAU, 12), 0.4),
    L([13.5, -40.9], [13.0, -49.5]), fade(L([13.95, -40.9], [13.5, -49.3]), 0.6), L([20.5, -38.2], [20.3, -46.0]), fade(L([20.95, -38.0], [20.75, -45.8]), 0.6), L([27.5, -33], [27.9, -40.5]), fade(L([27.95, -32.7], [28.35, -40.3]), 0.6),
    S([13.05, -48.6], [16.8, -45.6], [20.3, -45.1]), S([20.3, -45.1], [24, -42.4], [27.9, -39.8]),
  ], 401, 0.5);
  const r = mulberry(402), tufts = [];
  for (const [bx, n, s] of [[3, 8, 1], [7.5, 7, 0.85], [10.6, 6, 0.75], [30.5, 7, 0.9], [36, 6, 0.8], [44, 6, 0.7], [17, 5, 0.6]]) {
    const by = yOn(top, bx) + 0.6;
    for (let j = 0; j < n; j++) tufts.push({ bx: bx + j * 0.42 - n * 0.2, by, len: (6 + r() * 5.5) * s, lean: (0.15 + r() * 0.5) * (r() < 0.2 ? -0.6 : 1), ph: r() * TAU });
  }
  const blades = t => tufts.map(b => {
    const sway = t == null ? 0 : Math.sin(t * 0.8 + b.ph * 0.3 + b.bx * 0.15) * 0.06 + Math.sin(t * 2.1 + b.ph) * 0.015;
    const tipX = b.bx + (b.lean + sway) * b.len, tipY = b.by - b.len * (1 - Math.abs(b.lean) * 0.25);
    return S([b.bx, b.by], [b.bx + (b.lean + sway) * b.len * 0.3, b.by - b.len * 0.55], [tipX, tipY]);
  });
  const tracing = [...still, ...blades(null)];
  return { top, topPts, tracing, live: t => [...still, ...blades(t)], hull: [[...top, [134, 6], [-2, 6]]] };
})();
function yOn(pts, x) {
  for (let i = 1; i < pts.length; i++) if (pts[i][0] >= x) { const f = (x - pts[i - 1][0]) / (pts[i][0] - pts[i - 1][0]); return lerp(pts[i - 1][1], pts[i][1], f); }
  return pts.at(-1)[1];
}

function cloudShape(r, w) {
  const n = 4 + Math.floor(r() * 3), bumps = [];
  let x = 0;
  for (let i = 0; i < n; i++) {
    const env = Math.sin((Math.PI * (i + 0.5)) / n), rad = w * (0.07 + 0.08 * env + 0.04 * r());
    bumps.push({ cx: x + rad * 0.9, cy: -rad * (0.25 + 0.5 * env), rad });
    x += rad * (1.1 + 0.4 * r());
  }
  const span = bumps.at(-1).cx + bumps.at(-1).rad * 0.9, sc = w / span;
  for (const b of bumps) { b.cx *= sc; b.cy *= sc; b.rad *= sc; }
  const topAt = px => { let y = 0; for (const b of bumps) { const d = (px - b.cx) / b.rad; if (Math.abs(d) < 1) y = Math.min(y, b.cy - b.rad * 0.82 * Math.sqrt(1 - d * d)); } return y; };
  const top = Array.from({ length: 90 }, (_, i) => { const px = (w * i) / 89; return [px, Math.min(-w * 0.004, topAt(px))]; });
  top[0][1] = 0; top[89][1] = 0;
  const parts = [{ pts: top }, S([w * 0.02, 0], [w * 0.28, w * 0.012], [w * 0.55, w * 0.008]), S([w * 0.63, w * 0.008], [w * 0.82, w * 0.006], [w * 0.98, 0])];
  for (const b of bumps.slice(1, -1)) if (r() < 0.55) parts.push(fade(arc(b.cx - b.rad * 0.2, b.cy + b.rad * 0.15, b.rad * 0.45, b.rad * 0.3, Math.PI * 1.05, Math.PI * 1.75, 12), 0.5));
  return { parts: slips(parts, Math.floor(r() * 1e6), w * 0.005), hull: [[...top, [w * 0.55, w * 0.012]]] };
}

function swellMarks(g, seed) {
  const r = mulberry(seed), area = g.W * (g.H - g.hY), n = Math.round(area / (g.F * g.F * 0.0085)), out = [];
  for (let i = 0; i < n; i++) {
    const y = g.hY + 3 + (g.H - g.hY) * Math.pow(r(), 1.5), z = g.zAtY(y);
    const len = Math.max(7, Math.min(0.07 * g.F, (2.6 * g.F) / z)) * (0.6 + r() * 0.8);
    out.push({ x: r() * g.W, y, z, len, ph: r() * TAU, w: 0.25 + r() * 0.35, drift: (0.35 * g.F) / z, near: y > g.hY + (g.H - g.hY) * 0.45 });
  }
  return out;
}

function windowGeom(g) {
  const ww = Math.min(0.8 * g.F, g.W * 0.84), cx = g.W / 2;
  const top = g.H * (g.portrait ? 0.1 : 0.08), sill = g.H * (g.portrait ? 0.72 : 0.8);
  const rise = Math.min(ww / 2, (sill - top) * 0.33), spring = top + rise, t = ww * 0.03;
  const x0 = cx - ww / 2, x1 = cx + ww / 2;
  const archY = (x, grow = 0) => spring - (rise + grow) * Math.sqrt(clamp01(1 - ((x - cx) / (ww / 2 + grow)) ** 2));
  const opening = [[x0, sill], ...arc(cx, spring, ww / 2, rise, Math.PI, TAU, 48).pts, [x1, sill]];
  return { ww, cx, top, sill, rise, spring, t, x0, x1, archY, opening };
}

const PALETTE = { horizon: 1e5, swell: 9e4, cloud: 5e4 };

function coastAnchors(s) {
  const g = s.g, I = placeIsland(g);
  s.island = I;
  const horizon = (() => {
    const r = mulberry(7), segs = [];
    for (const dir of [-1, 1]) {
      let x = g.W / 2;
      while (dir < 0 ? x > -10 : x < g.W + 10) {
        const len = (0.06 + r() * 0.2) * g.F, gap = (0.002 + r() * 0.006) * g.F, x2 = x + dir * len;
        segs.push({ pts: [[x, g.hY + (r() - 0.5) * 0.6], [lerp(x, x2, 0.5), g.hY + (r() - 0.5) * 0.8], [x2, g.hY + (r() - 0.5) * 0.6]], dir });
        x = x2 + dir * gap;
      }
    }
    const left = segs.filter(c => c.dir < 0), right = segs.filter(c => c.dir > 0), parts = [];
    for (let i = 0; i < Math.max(left.length, right.length); i++) { if (left[i]) parts.push(left[i]); if (right[i]) parts.push(right[i]); }
    const hw = Math.min(0.2 * g.F, 0.3 * g.W), hh = 0.022 * g.F;
    parts.push(fade(S([0, g.hY - hh * 0.8], [hw * 0.25, g.hY - hh], [hw * 0.45, g.hY - hh * 0.75], [hw * 0.62, g.hY - hh * 0.85], [hw * 0.85, g.hY - hh * 0.3], [hw, g.hY]), 0.75));
    parts.push(fade(L([hw * 0.31, g.hY - hh * 0.95], [hw * 0.31, g.hY - hh * 1.35]), 0.6));
    return parts;
  })();
  const horizonLanes = [horizon.map((c, i) => (c.dir < 0 ? i : -1)).filter(i => i >= 0), horizon.map((c, i) => (c.dir > 0 || c.dir == null ? i : -1)).filter(i => i >= 0)];
  s.add({ type: "horizon", layer: "sea", z: PALETTE.horizon, born: 0.3, trace: 5, pens: 2, frame: () => ({ parts: horizon, lanes: horizonLanes, x: 0, y: 0, k: 1, tone: 0.8 }) });
  const marks = swellMarks(g, 13);
  s.add({
    type: "swell", layer: "sea", z: PALETTE.swell, born: 2.5, fadeIn: 7,
    frame(age) {
      const parts = [];
      for (const m of marks) {
        const x = ((m.x + m.drift * age) % (g.W + 80)) - 40, b = 0.5 + 0.5 * Math.sin(age * m.w + m.ph), l = m.len;
        if (b < 0.08) continue;
        const pts = m.near
          ? [[x - l / 2, m.y], [x - l / 4, m.y - l * 0.07], [x, m.y], [x + l / 4, m.y + l * 0.05], [x + l / 2, m.y]]
          : [[x - l / 2, m.y], [x, m.y + l * 0.04], [x + l / 2, m.y]];
        parts.push({ pts: m.near ? catmull(pts) : pts, a: b * toneOf(m.z) * 0.9 });
      }
      return { parts, x: 0, y: 0, k: 1, tone: 1 };
    },
  });
  const islandEl = s.add({ type: "island", layer: "sea", slot: "side", z: I.z, born: 3.5, trace: 30, pens: 5, frame: (age, tracing) => ({ parts: tracing ? ISLAND.tracing : ISLAND.live(age), x: I.x, y: I.y, k: I.k, hull: ISLAND.hull }) });
  const waves = (() => {
    const r = mulberry(17), list = [];
    for (let x = -33; x < 46; x += 4.2 + r() * 2.5) list.push({ x, len: 2.6 + r() * 2.6, per: 5 + r() * 3, ph: r(), drop: ISLAND.rockTop[0][1] });
    return list;
  })();
  s.add({
    type: "island-waves", layer: "sea", slot: "side", z: I.z - 2, born: 30, fadeIn: 5, parentOf: islandEl,
    frame(age) {
      const parts = [];
      for (const w of waves) {
        const p = frac(age / w.per + w.ph), d = Math.pow(1 - p, 1.4) * 1.8, y = 0.42 + d * 0.5, a = Math.pow(Math.sin(Math.PI * p), 0.7);
        parts.push({ pts: catmull([[w.x, y + 0.05], [w.x + w.len * 0.35, y - 0.16], [w.x + w.len * 0.7, y - 0.1], [w.x + w.len, y + 0.06]]), a: a * 0.85 });
        if (p > 0.82) {
          const q = (p - 0.82) / 0.18;
          for (let j = 0; j < 3; j++) { const sx = w.x + w.len * (0.2 + j * 0.3), hgt = 0.25 + 0.9 * Math.sin(Math.PI * q) * (0.6 + 0.4 * ((j * 7) % 3) / 2); parts.push({ pts: catmull([[sx - 0.15, 0.3], [sx, 0.3 - hgt], [sx + 0.25, 0.3 - hgt * 0.6]]), a: (1 - q) * 0.7 }); }
        }
      }
      return { parts, x: I.x, y: I.y, k: I.k };
    },
  });
  for (const [ph, R, h, T] of [[0, 9, 27, 17], [2.6, 12, 31, 23]]) {
    const zOf = age => I.z + R * Math.sin((age / T) * TAU + ph);
    s.add({
      type: "circler", layer: "sea", slot: "side", born: 32, fadeIn: 4, zAt: zOf, parentOf: islandEl,
      frame(age) {
        const a = (age / T) * TAU + ph, z = zOf(age), k = s.fit(g.ppm(z), 1.3, 11);
        const x = I.x + R * Math.cos(a) * g.ppm(z), y = g.yAt(z, h + 1.2 * Math.sin(age * 0.7 + ph));
        return { parts: [gullM(0, 0, flapOf(age, ph), 1.3)], x, y, k, dir: Math.sin(a) > 0 ? -1 : 1 };
      },
    });
  }
  const u = g.u;
  s.dune = s.add({ type: "dune", slot: "fore", z: 2.5, born: 6, trace: 14, pens: 3, frame: (age, tracing) => ({ parts: tracing ? DUNE.tracing : DUNE.live(age), x: 0, y: g.H, k: u, hull: DUNE.hull }) });
  const shore = pathOf(DUNE.top.filter(p => p[0] > 44));
  const laps = (() => { const r = mulberry(19), out = []; for (let s0 = 0.04; s0 < 0.95; s0 += 0.07 + r() * 0.06) out.push({ s0, len: 0.05 + r() * 0.05, per: 6 + r() * 3, ph: r() }); return out; })();
  s.add({
    type: "swash", slot: "fore", z: 3, born: 18, fadeIn: 5, parentOf: s.dune,
    frame(age) {
      const parts = [];
      for (const l of laps) {
        const p = frac(age / l.per + l.ph), off = 0.5 + Math.pow(1 - p, 1.3) * 4.5, a = Math.pow(Math.sin(Math.PI * p), 0.9);
        const pts = Array.from({ length: 7 }, (_, i) => {
          const q = shore.at(shore.total * (l.s0 + (l.len * i) / 6)), d = Math.hypot(...q.d) || 1, nx = q.d[1] / d, ny = -q.d[0] / d, curl = Math.sin((i / 6) * Math.PI) * 0.5;
          return [q.p[0] + nx * (off - curl), q.p[1] + ny * (off - curl)];
        });
        parts.push({ pts: catmull(pts), a: a * 0.75 });
      }
      return { parts, x: 0, y: g.H, k: u };
    },
  });
}

const COAST = {
  id: "coast",
  name: "Coast",
  events: {
    cloud: { first: 7, every: [70, 140], max: g => (g.portrait ? 2 : 3), spawn: s => spawnCloud(s) },
    sailboat: { first: 1.5, every: [35, 75], max: g => (g.portrait ? 1 : 2), spawn: s => spawnBoat(s, "sail") },
    fishing: { first: 16, every: [50, 100], max: () => 1, spawn: s => spawnBoat(s, "fishing") },
    ferry: { first: 45, every: [160, 320], max: () => 1, spawn: s => spawnBoat(s, "ferry") },
    gulls: { first: 6, every: [16, 36], max: () => 2, spawn: s => spawnGulls(s) },
    leaper: { first: 22, every: [18, 40], max: () => 1, spawn: s => spawnLeaper(s) },
    school: { first: 28, every: [40, 75], max: () => 1, spawn: s => spawnSchool(s) },
    flower: { first: 19, every: [9, 20], max: g => (g.portrait ? 2 : 5), spawn: s => spawnFlower(s) },
    bee: { first: 45, every: [30, 60], max: () => 1, spawn: s => spawnBee(s) },
    butterfly: { first: 34, every: [35, 70], max: g => (g.portrait ? 1 : 2), spawn: s => spawnButterfly(s) },
  },
};

function spawnCloud(s) {
  const g = s.g, r = s.rand, w = g.portrait ? (0.3 + r() * 0.18) * g.W : (0.16 + r() * 0.1) * Math.min(g.W, 2.2 * g.F);
  const { parts, hull } = cloudShape(r, w);
  const sky = s.skyBox ?? { x0: -w * 0.3, x1: g.W - w * 0.7 };
  const others = s.els.filter(e => e.type === "cloud").map(e => e.cx);
  let x0 = lerp(sky.x0, sky.x1, r());
  for (let i = 0; i < 6 && others.some(o => Math.abs(o - x0) < w); i++) x0 = lerp(sky.x0, sky.x1, r());
  const y = g.H * (g.portrait ? 0.06 + r() * 0.12 : 0.08 + r() * 0.18) + w * 0.12, drift = (2.4 * g.F) / 1440;
  return { type: "cloud", layer: "sea", z: PALETTE.cloud + y, cx: x0, trace: 9, pens: 2, life: 150 + r() * 120, endDur: 12, frame: age => ({ parts, x: x0 + drift * age, y, k: 1, hull, tone: 0.72 }) };
}

function spawnBoat(s, kind) {
  const g = s.g, r = s.rand;
  const spec = { sail: [sailboat, [45, 700], [1.6, 2.8], 22], fishing: [fishingBoat, [22, 260], [1.8, 2.8], 20], ferry: [ferry, [1600, 2600], [6, 8], 30] }[kind];
  const [shape, [zLo, zHi], [vLo, vHi], minPx] = spec;
  let z = Math.exp(lerp(Math.log(zLo), Math.log(zHi), r()));
  if (s.theme.farOnly) z = Math.max(z, 160);
  const k = s.fit(g.ppm(z), shape.len, minPx), dir = r() < 0.5 ? 1 : -1, v = lerp(vLo, vHi, r()) * g.ppm(z);
  const half = (shape.len / 2) * k * 1.3, span = g.W + half * 2;
  const startIn = s.t < 4 ? span * (0.25 + r() * 0.3) : 0;
  const life = (span - startIn) / v, y = g.yOnWater(z), ph = r() * TAU, followers = kind === "fishing" ? 1 + Math.floor(r() * 2) : 0;
  return {
    type: kind === "sail" ? "sailboat" : kind, layer: "sea", z, life, endDur: 0,
    frame(age) {
      const along = startIn + v * age, x = dir > 0 ? -half + along : g.W + half - along;
      const parts = [...shape.still];
      const sw = Math.sin(age * 1.1 + ph);
      for (const [wx, sc] of [[-shape.len * 0.62, 1], [-shape.len * 0.85, 0.7]]) parts.push(fade(S([wx - shape.len * 0.25 * sc, 0.12 + sw * 0.03], [wx, 0.05 - sw * 0.04], [wx + shape.len * 0.2 * sc, 0.1]), 0.6));
      if (kind === "ferry") {
        const pts = Array.from({ length: 8 }, (_, i) => [-4.2 - i * 3.2 - Math.sin(age * 0.5 + i) * 0.6, -17.5 - i * 1.1 - i * i * 0.08]);
        parts.push(fade({ pts: catmull(pts) }, 0.6));
      }
      for (let i = 0; i < followers; i++) parts.push(gullM(-4.5 - i * 2.2 + 1.4 * Math.sin(age * 0.4 + i), -6.2 - i * 1.3 + 0.6 * Math.sin(age * 0.7 + i * 2), flapOf(age, i * 1.7), 1.3));
      return { parts, x, y: y + 0.12 * k * Math.sin(age * 0.9 + ph), k, dir, rot: 0.025 * Math.sin(age * 0.9 + ph + 0.8), hull: shape.hull };
    },
  };
}

function spawnGulls(s) {
  const g = s.g, r = s.rand, z = lerp(60, 220, r()), h = lerp(10, 30, r()), n = 1 + Math.floor(r() * 3);
  const k = s.fit(g.ppm(z), 1.3, 12), dir = r() < 0.5 ? 1 : -1, v = lerp(6.5, 8.5, r()) * g.ppm(z), half = 6 * k * 2;
  const life = (g.W + half * 2) / v, y0 = g.yAt(z, h), ph = r() * 10;
  const off = Array.from({ length: n }, (_, i) => [-i * (2.2 + r() * 1.5), (r() - 0.5) * 1.8 + i * 0.5, r() * 3]);
  return {
    type: "gulls", layer: "sea", z, life, endDur: 0,
    frame(age) {
      const x = dir > 0 ? -half + v * age : g.W + half - v * age;
      return { parts: off.map(([ox, oy, p]) => gullM(ox, oy + 0.8 * Math.sin(age * 0.5 + p), flapOf(age, ph + p), 1.3)), x, y: y0 + 1.5 * k * Math.sin(age * 0.3 + ph), k, dir };
    },
  };
}

function spawnLeaper(s) {
  const g = s.g, r = s.rand, z = lerp(25, 140, r()), I = s.island;
  const leftLimit = z > I.z ? I.x - 36 * I.k : g.W;
  const x = lerp(g.W * 0.08, Math.min(g.W * 0.92, leftLimit), r());
  const k = s.fit(g.ppm(z), 0.7, 14), y = g.yOnWater(z), dir = r() < 0.5 ? 1 : -1, flat = g.camH / z;
  return {
    type: "leaper", layer: "sea", z, life: 4.6, endDur: 0,
    frame(age) {
      const parts = [], J = 1.1, sz = 0.7;
      if (age < J) {
        const p = age / J, lx = (p - 0.5) * 1.8, ly = -Math.sin(Math.PI * p) * 1.0, ang = Math.atan2(-Math.cos(Math.PI * p) * Math.PI * 1.0, 1.8);
        const co = Math.cos(ang), si = Math.sin(ang);
        parts.push(...move(fishParts(age, 0.4), ([fx, fy]) => [lx + (fx * co - fy * si) * sz, ly + (fx * si + fy * co) * sz]));
      }
      for (const [cx, t0] of [[-0.9, 0], [0.9, J]]) {
        const e = (age - t0) / 2.6;
        if (e < 0 || e > 1) continue;
        for (let i = 0; i < 2; i++) { const q = clamp01(e * 1.2 - i * 0.25), rx = 0.25 + 1.8 * q; if (q > 0) parts.push(fade(arc(cx, 0.02, rx, rx * flat * 1.4, 0, TAU, 28), (1 - q) * 0.8)); }
        if (e < 0.25) for (const sx of [-0.25, 0, 0.25]) parts.push(fade(L([cx + sx, -0.05], [cx + sx * 1.6, -0.35 - Math.sin(e * 4 * Math.PI) * 0.4]), 1 - e * 4));
      }
      return { parts, x, y, k, dir };
    },
  };
}

function spawnSchool(s) {
  const g = s.g, r = s.rand, depth = 0.6, x0 = lerp(g.W * 0.45, g.W * 0.85, r()), dir = r() < 0.5 ? 1 : -1;
  const shoreY = g.H + yOn(DUNE.top, x0 / g.u) * g.u, y = Math.min(shoreY - 4 * g.u, lerp(g.hY + 0.6 * (g.H - g.hY), g.H * 0.95, r()));
  const z = ((g.camH + depth) * g.F) / (y - g.hY), k = s.fit(g.ppm(z), 0.3, 12);
  const fish = Array.from({ length: 3 + Math.floor(r() * 4) }, () => [(r() - 0.5) * 2.2, (r() - 0.5) * 0.5, r() * 5, 0.75 + r() * 0.5]);
  return {
    type: "school", z, life: 22, endDur: 0, fadeIn: 3,
    frame(age) {
      const out = clamp01((22 - age) / 3), parts = [];
      for (const [fx, fy, p, sc] of fish) {
        const lx = fx + 0.32 * age + 0.15 * Math.sin(age * 0.6 + p), ly = fy + 0.12 * Math.sin(age * 0.4 + p);
        parts.push(...move(fishParts(age + p), ([a, b]) => [lx + a * sc * 0.3, ly + b * sc * 0.3]));
      }
      return { parts, x: x0, y, k, dir, alpha: 0.5 * out };
    },
  };
}

function spawnFlower(s) {
  const g = s.g, r = s.rand, u = g.u;
  const slots = [2, 5.5, 9, 12.5, 16, 23.5, 31, 38, 42.5].filter(x => !g.portrait || x < 36);
  const used = s.els.filter(e => e.type === "flower").map(e => e.slot);
  const free = slots.filter(x => used.every(o => Math.abs(o - x) > 3));
  if (!free.length || !s.dune || s.t < s.dune.born + s.dune.trace) return null;
  const sx = free[Math.floor(r() * free.length)], sy = yOn(DUNE.top, sx) + 0.4;
  const d = FLOWER_DESIGNS[Math.floor(r() * FLOWER_DESIGNS.length)], k = (u * (14 + r() * 7)) / 70, ph = r() * TAU;
  const el = {
    type: "flower", slot: sx, z: 1.9, trace: 6 + r() * 3, pens: 1, life: 70 + r() * 70, endDur: 5,
    frame(age, tracing) {
      return { parts: d.parts, x: sx * u, y: g.H + sy * u, k, rot: tracing ? 0 : 0.035 * Math.sin(age * 0.8 + ph) + 0.012 * Math.sin(age * 2.3 + ph) };
    },
    landing() { return [sx * u + d.land[0] * k, g.H + sy * u + d.land[1] * k]; },
  };
  return el;
}

function edgePoint(g, r, side, region) {
  if (side === 0) return [-40, lerp(region.y0, region.y1, r())];
  if (side === 1) return [lerp(region.x0, region.x1, r()), g.H + 40];
  return [lerp(region.x0, region.x1, r()), region.y0 - 120];
}

function spawnBee(s) {
  const g = s.g, r = s.rand, u = g.u;
  const open = s.els.filter(e => e.type === "flower" && s.t > e.born + e.trace + 1 && e.born + e.trace + e.life - s.t > 30);
  if (open.length < 1) return null;
  const order = open.sort(() => r() - 0.5).slice(0, Math.min(open.length, 2 + Math.floor(r() * 2)));
  const px = s.floorOn ? Math.max(g.floor, 0.015 * 42.5 * u) : 0.015 * 42.5 * u, k = px / 20, speed = 7 * u;
  const region = { x0: 0, x1: 50 * u, y0: g.H - 60 * u, y1: g.H - 20 * u };
  let at = edgePoint(g, r, Math.floor(r() * 2) * 2, region);
  const segs = [];
  for (const f of order) {
    const land = f.landing(), hover = [land[0] + (r() - 0.5) * 6 * u, land[1] - 5 * u];
    const path = pathOf([at, [lerp(at[0], land[0], 0.5) + (r() - 0.5) * 10 * u, Math.min(at[1], land[1]) - 6 * u * r()], hover, [land[0], land[1] - px * 0.25]]);
    segs.push({ path, T: (1.25 * path.total) / speed, ease: true }, { sit: [land[0], land[1] - px * 0.25], T: 1.8 + r() * 1.6 });
    at = [land[0], land[1] - px * 0.25];
  }
  const out = pathOf([at, [at[0] + (r() - 0.5) * 8 * u, at[1] - 8 * u], edgePoint(g, r, 2, region)]);
  segs.push({ path: out, T: (1.1 * out.total) / speed });
  const j = journey(segs);
  let facing = 1;
  return {
    type: "bee", z: 1.6, life: j.total, endDur: 0,
    frame(age) {
      const q = j.at(age);
      if (!q.sitting) facing = Math.cos(q.heading) < 0 ? -1 : 1;
      const bob = q.sitting ? 0 : Math.sin(age * 7) * px * 0.08;
      return { parts: BEE(age, q.sitting), x: q.p[0], y: q.p[1] + bob, k, dir: -facing };
    },
  };
}

function spawnButterfly(s) {
  const g = s.g, r = s.rand, u = g.u;
  const px = s.floorOn ? Math.max(g.floor * 1.4, 0.065 * 42.5 * u) : 0.065 * 42.5 * u, k = px / 30, speed = 9 * u;
  const region = { x0: 2 * u, x1: Math.min(g.W * 0.5, 62 * u), y0: g.H - 66 * u, y1: g.H - 16 * u };
  const pts = [edgePoint(g, r, Math.floor(r() * 3), region)];
  for (let i = 0; i < 4 + Math.floor(r() * 3); i++) pts.push([lerp(region.x0, region.x1, r()), lerp(region.y0, region.y1, r())]);
  const flowers = s.els.filter(e => e.type === "flower" && s.t > e.born + e.trace && e.born + e.trace + e.life - s.t > 40);
  const segs = [];
  if (flowers.length && r() < 0.7) {
    const f = flowers[Math.floor(r() * flowers.length)], land = f.landing(), cut = 2 + Math.floor(r() * 2);
    const a = pathOf([...pts.slice(0, cut), [land[0] + 3 * u, land[1] - 6 * u], land]);
    segs.push({ path: a, T: a.total / speed }, { sit: land, T: 3 + r() * 3, heading: -Math.PI / 2 + (r() - 0.5) * 0.8 });
    const b = pathOf([land, [land[0] - 4 * u, land[1] - 9 * u], ...pts.slice(cut), edgePoint(g, r, 2, region)]);
    segs.push({ path: b, T: b.total / speed });
  } else {
    const a = pathOf([...pts, edgePoint(g, r, Math.floor(r() * 3), region)]);
    segs.push({ path: a, T: a.total / speed });
  }
  const j = journey(segs);
  return {
    type: "butterfly", z: 1.5 + r() * 0.6, life: j.total, endDur: 0,
    frame(age) {
      const q = j.at(age), flutter = q.sitting ? 0 : Math.sin(age * 5.3) * px * 0.15;
      return { parts: BUTTERFLY(age, q.sitting), x: q.p[0], y: q.p[1] + flutter, k, rot: q.heading };
    },
  };
}

const LIBRARY = (() => {
  function bookcase(g) {
    const floorY = g.H * 0.9, x0 = g.W - (g.portrait ? 0.22 * g.W : 0.42 * g.F), x1 = g.W + 30, sh = (g.portrait ? 0.105 : 0.078) * g.F, pt = 0.012 * g.F, r = mulberry(71);
    const frame = [L([x0, floorY], [x0, -20]), L([x0 + pt, floorY - 0.02 * g.F], [x0 + pt, -20]), L([x0, floorY], [x1, floorY]), L([x0 + pt, floorY - 0.02 * g.F], [x1, floorY - 0.02 * g.F])];
    const books = [];
    for (let y = floorY - 0.02 * g.F, j = 0; y > -sh; y -= sh, j++) {
      if (j > 0) frame.push(L([x0 + pt, y], [x1, y]), fade(L([x0 + pt, y - 0.006 * g.F], [x1, y - 0.006 * g.F]), 0.7));
      let x = x0 + pt + 0.004 * g.F, lean = 0;
      while (x < x1) {
        const roll = r();
        if (roll < 0.05) { x += 0.03 * g.F; lean = 0; continue; }
        if (roll < 0.09) {
          const w = 0.055 * g.F;
          for (let q = 0; q < 3; q++) { const bh = 0.011 * g.F, by = y - 0.006 * g.F - bh * (q + 1); books.push({ shelf: j, parts: rect(x + q * 0.003 * g.F, by, w - q * 0.006 * g.F, bh), x, w }); }
          x += w + 0.004 * g.F; continue;
        }
        const w = g.F * (0.011 + 0.013 * r()), h = (sh - 0.006 * g.F) * (0.6 + 0.32 * r()), by = y - 0.006 * g.F;
        let parts = [L([x, by], [x, by - h]), L([x, by - h], [x + w, by - h]), L([x + w, by - h], [x + w, by])];
        if (r() < 0.45) parts.push(fade(L([x + w * 0.15, by - h * 0.18], [x + w * 0.85, by - h * 0.18]), 0.6), fade(L([x + w * 0.15, by - h * 0.8], [x + w * 0.85, by - h * 0.8]), 0.6));
        if (roll > 0.94 && lean === 0) { const ang = -0.22, px = x + w, py = by; parts = parts.map(c => ({ ...c, pts: c.pts.map(([a, b]) => [px + (a - px) * Math.cos(ang) - (b - py) * Math.sin(ang), py + (a - px) * Math.sin(ang) + (b - py) * Math.cos(ang)]) })); lean = 1; x += w * 0.7; }
        else lean = 0;
        books.push({ shelf: j, parts, x, w });
        x += w + (r() < 0.2 ? 0.002 * g.F : 0);
      }
    }
    const lx = x0 - 0.03 * g.F, ltop = Math.max(g.H * 0.08, floorY - 7.5 * sh), rail = [L([lx - 0.03 * g.F, floorY], [lx + 0.02 * g.F, ltop]), L([lx + 0.006 * g.F, floorY], [lx + 0.056 * g.F, ltop])];
    for (let i = 1; i < 14; i++) { const t = i / 14; if (floorY - (floorY - ltop) * t < ltop + 0.02 * g.F) break; rail.push(L([lerp(lx - 0.03 * g.F, lx + 0.02 * g.F, t), lerp(floorY, ltop, t)], [lerp(lx + 0.006 * g.F, lx + 0.056 * g.F, t), lerp(floorY, ltop, t)])); }
    const still = [...frame, ...books.flatMap(b => b.parts), ...rail];
    const hull = [[[x0, floorY], [x0, -20], [x1, -20], [x1, floorY]]];
    return { still, books, hull, floorY, x0 };
  }
  function table(g, s) {
    const tc = teacupScaled(), still = slips([
      L([-2, -21], [47, -21]), L([-2, -19.6], [47, -19.6]), L([47, -21], [47, -19.6]), L([47, -21], [45.5, -26]), L([-2, -26], [45.5, -26]),
      L([44.5, -19.6], [44.5, 4]), L([46, -19.6], [46, 4]), fade(L([2, -19.6], [2, 4]), 0.7),
      ell(9, -24.4, 3.2, 0.8, 24), S([9, -24.6], [9.1, -29], [9, -33]), L([9, -33], [11, -35]),
      S([4, -35.5], [8, -37.8], [14, -37.8], [18, -35.5]), arc(11, -35.4, 7, 1.2, 0, Math.PI, 20), L([14, -35.2], [14, -31]), ell(14, -30.7, 0.3, 0.3, 8),
      fade(L([5, -34.8], [1, -26.4]), 0.3), fade(L([17, -34.8], [22, -26.4]), 0.3),
      ...rect(16, -23.2, 11, 2.2), ...rect(16.8, -25.4, 9.6, 2.2), ...rect(15.6, -27.4, 10.8, 2.0), fade(L([16.4, -22.1], [26.6, -22.1]), 0.5),
      S([25.5, -22.4], [28.5, -23.8], [32.5, -22.8]), S([32.5, -22.8], [36.5, -23.8], [39.5, -22.4]), L([25.5, -22.4], [25.6, -21.7]), L([39.5, -22.4], [39.4, -21.7]), L([25.6, -21.7], [39.4, -21.7]),
      ...[0, 1, 2].map(i => fade(L([27, -22.9 + i * 0.35], [31.5, -23.2 + i * 0.35]), 0.35)), ...[0, 1, 2].map(i => fade(L([33.5, -23.2 + i * 0.35], [38, -22.9 + i * 0.35]), 0.35)),
    ], 501, 0.4);
    const hull = [[[-2, -26], [45.5, -26], [47, -21], [47, -19.6], [-2, -19.6]], [[4, -35.5], [11, -37.9], [18, -35.5], [11, -34.2]]];
    return {
      tracing: [...still, ...tc.still], hull,
      live(t) {
        const out = [...still, ...tc.live(t)];
        const turn = frac(t / 26);
        if (turn < 0.09) {
          const p = ease(turn / 0.09), a = Math.PI * p, tip = [32.5 + 7 * Math.cos(a), -22.8 - 4.2 * Math.sin(a)];
          out.push(S([32.5, -22.8], [lerp(32.5, tip[0], 0.5), Math.min(-22.8, tip[1]) - 0.6 * Math.sin(a)], tip));
        }
        return out;
      },
    };
  }
  function teacupScaled() {
    const k = 7 / 64, base = [50, 78], to = ([x, y]) => [42 + (x - base[0]) * k, -21.2 + (y - base[1]) * k];
    const cup = slips([ell(50, 30, 32, 8), arc(50, 31.5, 27, 5.5, 0.1, Math.PI - 0.1), S([18, 30], [21, 48], [34, 60], [50, 63], [66, 60], [79, 48], [82, 30]), arc(50, 64, 12, 3, 0.2, Math.PI - 0.2), S([80, 36], [93, 33], [98, 43], [90, 53], [74, 54]), S([80.5, 40], [89, 39], [91, 45], [85, 49.5], [77, 50]), ell(50, 68, 47, 10.5)], 11);
    const still = move(cup, to);
    return {
      still,
      live: t => {
        const out = [];
        [[44, 0], [57, 2.1]].forEach(([x, ph]) => { const s = Math.sin(t * 0.7 + ph) * 1.6; out.push(fade({ pts: catmull([[x, 21], [x - 3.5 + s * 0.4, 13], [x + 1 + s, 6], [x - 2.5 + s * 1.4, -4]]).map(to) }, 0.7)); });
        return [...still, ...out];
      },
    };
  }
  return { bookcase, table };
})();

function windowParts(g) {
  const w = windowGeom(g), { x0, x1, cx, spring, sill, rise, t, ww } = w, parts = [];
  parts.push(L([x0 - t, sill], [x0 - t, spring]), arc(cx, spring, ww / 2 + t, rise + t, Math.PI, TAU, 56), L([x1 + t, spring], [x1 + t, sill]));
  parts.push(L([x0, sill], [x0, spring]), arc(cx, spring, ww / 2, rise, Math.PI, TAU, 56), L([x1, spring], [x1, sill]));
  for (const mx of [cx - ww / 6, cx + ww / 6]) for (const o of [-t * 0.18, t * 0.18]) parts.push(fade(L([mx + o, sill], [mx + o, w.archY(mx + o)]), 0.85));
  for (const o of [-t * 0.18, t * 0.18]) parts.push(fade(L([x0, spring + o], [x1, spring + o]), 0.85));
  parts.push(fade(L([x0, (spring + sill) / 2], [x1, (spring + sill) / 2]), 0.6));
  parts.push(L([x0 - 2 * t, sill], [x1 + 2 * t, sill]), L([x0 - 2 * t, sill + 0.7 * t], [x1 + 2 * t, sill + 0.7 * t]), L([x0 - 2 * t, sill], [x0 - 2 * t, sill + 0.7 * t]), L([x1 + 2 * t, sill], [x1 + 2 * t, sill + 0.7 * t]));
  return { parts: slips(parts, 601, 0.004 * g.F), geom: w };
}

function libraryAnchors(s, T0) {
  const g = s.g, W = windowParts(g), B = LIBRARY.bookcase(g), Tb = LIBRARY.table(g, s), u = g.u;
  s.windowGeom = W.geom;
  s.windowEl = s.add({ type: "window", slot: "frame", z: 40, born: T0 + 8, trace: 24, pens: 5, frame: () => ({ parts: W.parts, x: 0, y: 0, k: 1 }) });
  const floor = [L([-10, B.floorY], [g.W + 10, B.floorY]), fade(L([-10, B.floorY - 0.012 * g.F], [B.x0, B.floorY - 0.012 * g.F]), 0.7)];
  for (let i = -6; i <= 6; i++) { const fx = g.W / 2 + i * 0.16 * g.F, dx = fx - g.W / 2, dy = B.floorY - g.hY, t2 = (g.H + 20 - g.hY) / dy; floor.push(fade(L([fx, B.floorY], [g.W / 2 + dx * t2, g.H + 20]), 0.5)); }
  s.add({ type: "floor", slot: "frame", z: 30, born: T0 + 40, trace: 8, pens: 2, frame: () => ({ parts: floor, x: 0, y: 0, k: 1 }) });
  let slide = { book: null, at: -99 };
  s.add({
    type: "bookcase", slot: "side", z: 6, born: T0 + 34, trace: 30, pens: 5,
    frame(age, tracing) {
      if (tracing) return { parts: B.still, x: 0, y: 0, k: 1, hull: B.hull };
      const cyc = Math.floor(age / 21);
      if (cyc !== slide.at) { const r = mulberry(cyc * 31 + 5); slide = { at: cyc, book: B.books[Math.floor(r() * B.books.length)] }; }
      const p = frac(age / 21), out = clamp01(Math.sin(Math.PI * clamp01((p - 0.1) / 0.35)));
      const parts = B.still.slice();
      if (out > 0 && slide.book) parts.push(...move(slide.book.parts, ([x, y]) => [x - out * slide.book.w * 0.5, y - out * 2]).map(c => fade(c, 0.9)));
      return { parts, x: 0, y: 0, k: 1, hull: B.hull };
    },
  });
  s.add({ type: "table", slot: "fore", z: 2.5, born: T0 + 48, trace: 18, pens: 3, frame: (age, tracing) => ({ parts: tracing ? Tb.tracing : Tb.live(age), x: 0, y: g.H, k: u, hull: Tb.hull }) });
  const motes = Array.from({ length: g.portrait ? 14 : 34 }, (_, i) => { const r = mulberry(i * 13 + 2); return [r(), r(), r() * TAU, 0.3 + r() * 0.5]; });
  s.add({
    type: "motes", slot: "frame", z: 20, born: T0 + 66, fadeIn: 8,
    frame(age) {
      const w = W.geom, parts = [];
      for (const [a, b, ph, sp] of motes) {
        const t = frac(b + age * 0.004 * sp), x = lerp(w.x0, w.x1, a) - t * 0.25 * g.F + Math.sin(age * 0.3 + ph) * 6, y = lerp(w.spring, B.floorY, t) + Math.sin(age * 0.5 + ph) * 4;
        parts.push({ pts: [[x, y], [x + 1.2, y + 0.6]], a: 0.5 + 0.5 * Math.sin(age * sp * 2 + ph) });
      }
      return { parts, x: 0, y: 0, k: 1 };
    },
  });
}

const LIBRARY_THEME = {
  id: "library",
  name: "Library",
  farOnly: true,
  events: {
    cloud: { first: 0, every: [80, 160], max: () => 2, spawn: s => spawnCloud(s) },
    sailboat: { first: 10, every: [50, 100], max: () => 1, spawn: s => spawnBoat(s, "sail") },
    gulls: { first: 20, every: [30, 60], max: () => 1, spawn: s => spawnGulls(s) },
    moth: { first: 6, every: [40, 80], max: () => 1, spawn: s => spawnMoth(s) },
  },
};

function spawnMoth(s) {
  const g = s.g, r = s.rand, u = g.u, cx = 11 * u, cy = g.H - 31 * u, px = Math.max(g.floor * 1.1, 1.4 * u), k = px / 10, life = 30 + r() * 20, ph = r() * TAU;
  return {
    type: "moth", z: 2, life, endDur: 0, fadeIn: 2,
    frame(age) {
      const a = age * 1.7 + ph + Math.sin(age * 2.9) * 0.7, R = (7 + 2.5 * Math.sin(age * 0.8)) * u, leave = clamp01((age - life + 5) / 5);
      const x = cx + Math.cos(a) * R + leave * 60 * u, y = cy + Math.sin(a) * R * 0.45 - leave * 40 * u, f = 0.4 + 0.6 * Math.abs(Math.sin(age * 22));
      const parts = [ell(0, 0, 3.2, 0.9, 12), { pts: [[1, -0.5], [-3 + f, -5 * f - 0.5], [-4.2, -0.8]] }, { pts: [[1, 0.5], [-3 + f, 5 * f + 0.5], [-4.2, 0.8]] }, L([3, -0.3], [5, -1.6]), L([3, 0.3], [5, 1.6])];
      return { parts, x, y, k, rot: a + Math.PI / 2 };
    },
  };
}

class Scene {
  constructor(stage, canvas, dpr, opts = {}) {
    this.stage = stage; this.canvas = canvas; this.ctx = canvas.getContext("2d"); this.dpr = dpr;
    this.inkSoft = true; this.floorOn = true; this.seed = opts.seed ?? 1; this.changeAt = 300;
    this.resize();
  }
  resize() {
    const W = this.stage.clientWidth, H = this.stage.clientHeight;
    this.canvas.width = Math.round(W * this.dpr); this.canvas.height = Math.round(H * this.dpr);
    this.g = geometry(W, H);
    this.buildMask();
  }
  buildMask() {
    const m = document.createElement("canvas"), c = m.getContext("2d"), dpr = this.dpr, base = this.stage.getBoundingClientRect(), sc = base.width / this.stage.clientWidth;
    m.width = this.canvas.width; m.height = this.canvas.height;
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    c.filter = `blur(${Math.round(this.g.F * 0.012)}px)`;
    c.fillStyle = "#fff";
    for (const el of this.stage.querySelectorAll("[data-text]")) {
      const range = document.createRange();
      range.selectNodeContents(el);
      for (const r of range.getClientRects()) {
        const x = (r.left - base.left) / sc, y = (r.top - base.top) / sc, w = r.width / sc, h = r.height / sc, pad = this.g.F * 0.008;
        c.fillRect(x - pad, y - pad * 0.6, w + pad * 2, h + pad * 1.2);
      }
    }
    this.mask = m;
  }
  fit(ppm, size, minPx) { return this.floorOn && size * ppm < minPx ? minPx / size : ppm; }
  add(el) {
    el.born ??= this.t; el.trace ??= 0; el.life ??= Infinity; el.endDur ??= 4; el.endMode ??= "fade"; el.pens ??= 2; el.owner ??= this.owner;
    if (this.clipSea && el.layer === "sea") el.clip ??= true;
    this.els.push(el);
    return el;
  }
  blank(owner) {
    this.t = 0; this.els = []; this.rand = mulberry(this.seed * 7919); this.change = null; this.pending = null; this.skyBox = null;
    this.windowGeom = null; this.windowEl = null; this.outside = 1; this.clipSea = false; this.owner = owner;
  }
  setTheme(theme) { this.theme = theme; this.themeStart = this.t; this.next = {}; if (theme.id) this.owner = theme.id; }
  reset(drawIn) {
    this.blank("coast");
    this.setTheme(COAST);
    coastAnchors(this);
    if (!drawIn) this.fastForward(80);
  }
  open(option) {
    this.blank(option.id);
    this.changeAt = Infinity;
    this.setTheme(option.open(this));
  }
  startLibrary(settle = 110) {
    this.reset(true);
    this.changeAt = Infinity;
    this.startChange();
    this.fastForward(settle);
  }
  transitionTo(option) {
    if (this.pending) return;
    this.changeAt = Infinity;
    this.change ??= { T0: -1e9, phase: "done" };
    this.change.phase = "done";
    this.clipSea = false;
    this.owner = option.id;
    const plan = option.transition(this, this.t);
    this.setTheme(plan.during ?? { id: option.id, name: `Library → ${option.scene}`, events: {} });
    this.owner = option.id;
    this.pending = plan;
  }
  retire(el, at, dur = 6, mode = "fade") { el.endAt = Math.min(this.endAt(el), at); el.endDur = dur; el.endMode = mode; }
  fastForward(sec) { for (let i = 0; i < sec * 2; i++) this.step(0.5); }
  endAt(el) { return el.endAt ?? el.born + el.trace + el.life; }
  alive(type) { return this.els.filter(e => e.type === type && this.t < this.endAt(e)).length; }
  startChange() {
    if (this.change) return;
    const T0 = this.t;
    this.change = { T0, phase: "toLibrary" };
    for (const e of this.els) {
      if (["flower", "bee", "butterfly", "school", "leaper"].includes(e.type)) e.endAt = Math.min(this.endAt(e), T0 + 2 + this.rand() * 6), e.endDur = 5;
      if (e.type === "dune" || e.type === "swash") { e.endAt = T0 + 6; e.endMode = e.type === "dune" ? "untrace" : "fade"; e.endDur = 14; }
      if (e.slot === "side") { e.endAt = T0 + 18; e.endMode = e.type === "island" ? "untrace" : "fade"; e.endDur = e.type === "island" ? 18 : 6; }
      if (e.layer === "sea") e.clip = true;
    }
    this.clipSea = true;
    this.setTheme({ id: "library", name: "Coast → Library", events: { sailboat: COAST.events.sailboat, gulls: COAST.events.gulls, cloud: COAST.events.cloud } });
    libraryAnchors(this, T0);
  }
  step(dt) {
    this.t += dt;
    if (!this.change && this.t >= this.changeAt) this.startChange();
    if (this.change && this.change.phase === "toLibrary") {
      const T0 = this.change.T0;
      this.outside = 1 - clamp01((this.t - T0 - 26) / 18);
      if (this.t > T0 + 60) {
        this.change.phase = "library";
        this.setTheme(LIBRARY_THEME);
        const w = this.windowGeom;
        this.skyBox = { x0: w.x0, x1: w.x1 - w.ww * 0.45 };
      }
    }
    if (this.pending && this.t >= this.pending.at) { this.setTheme(this.pending.after); this.pending = null; }
    for (const [type, ev] of Object.entries(this.theme.events)) {
      if (this.next[type] == null) this.next[type] = this.themeStart + (ev.first ?? 0);
      if (this.t < this.next[type]) continue;
      this.next[type] = this.t + lerp(ev.every[0], ev.every[1], this.rand());
      if (this.alive(type) >= ev.max(this.g)) continue;
      const el = ev.spawn(this);
      if (el) this.add(el);
    }
    this.els = this.els.filter(e => this.t < this.endAt(e) + e.endDur);
  }
  render() {
    const { ctx, g, dpr } = this, now = this.t;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.globalCompositeOperation = "source-over";
    ctx.clearRect(0, 0, g.W, g.H);
    ctx.lineCap = "round"; ctx.lineJoin = "round";
    const items = this.els.map(e => [e, e.zAt ? e.zAt(now - e.born) : e.z]).sort((a, b) => b[1] - a[1]);
    const clipWin = this.windowGeom && this.windowEl && now > this.windowEl.born;
    for (const [e, z] of items) {
      if (now < e.born) continue;
      if (clipWin && e.clip) {
        const reveal = clamp01((now - this.windowEl.born) / this.windowEl.trace);
        ctx.save(); this.openingPath(); ctx.clip(); this.drawOne(e, z, now, 1); ctx.restore();
        ctx.save(); ctx.beginPath(); ctx.rect(-10, -10, g.W + 20, g.H + 20); this.openingPath(true); ctx.clip("evenodd"); this.drawOne(e, z, now, lerp(1, this.outside, reveal)); ctx.restore();
      } else this.drawOne(e, z, now, 1);
    }
    if (this.inkSoft) {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.globalCompositeOperation = "destination-out";
      ctx.globalAlpha = 0.62;
      ctx.drawImage(this.mask, 0, 0);
      ctx.globalAlpha = 1;
      ctx.globalCompositeOperation = "source-over";
    }
  }
  drawOne(e, z, now, mult) {
    if (!e.clipPath) return this.draw(e, z, now, mult);
    const ctx = this.ctx;
    ctx.save();
    ctx.beginPath();
    e.clipPath(ctx, now, this.g);
    ctx.clip(e.clipRule ?? "nonzero");
    this.draw(e, z, now, mult);
    ctx.restore();
  }
  openingPath(append) {
    const o = this.windowGeom.opening, ctx = this.ctx;
    if (!append) ctx.beginPath();
    ctx.moveTo(o[0][0], o[0][1]);
    for (const p of o.slice(1)) ctx.lineTo(p[0], p[1]);
    ctx.closePath();
  }
  draw(e, z, now, mult) {
    const { ctx, g } = this, age = now - e.born;
    let progress = e.trace ? clamp01(age / e.trace) : 1, vis = mult * (e.fadeIn ? clamp01(age / e.fadeIn) : 1);
    const end = this.endAt(e);
    if (now > end) {
      const q = clamp01((now - end) / (e.endDur || 1e-6));
      if (e.endMode === "untrace") progress = Math.min(progress, 1 - q); else vis *= 1 - q;
    }
    if (e.parentOf) { const pe = e.parentOf, pend = this.endAt(pe); if (now > pend) vis *= 1 - clamp01((now - pend) / 4); }
    if (vis <= 0.003 || progress <= 0) return;
    const tracing = progress < 1, f = e.frame(age, tracing);
    if (!f) return;
    const map = mapper(f), tone = f.tone ?? toneOf(z), alpha = ALPHA * tone * vis * (f.alpha ?? 1);
    if (f.hull) {
      ctx.globalCompositeOperation = "destination-out";
      ctx.fillStyle = `rgba(0,0,0,${vis * (tracing ? ease(progress) : 1)})`;
      ctx.beginPath();
      if (f.holes) { for (const poly of f.hull) windPath(ctx, poly, map, 1); for (const poly of f.holes) windPath(ctx, poly, map, -1); }
      else for (const poly of f.hull) { poly.forEach(([x, y], i) => { const [mx, my] = map(x, y); i ? ctx.lineTo(mx, my) : ctx.moveTo(mx, my); }); ctx.closePath(); }
      ctx.fill();
      ctx.globalCompositeOperation = "source-over";
    }
    ctx.lineWidth = g.lw * (0.8 + 0.55 * tone);
    if (tracing) traceParts(ctx, f.parts, map, alpha, progress, e.pens, e.quiet ? 0 : 5 * g.lw, f.lanes);
    else strokeAll(ctx, f.parts, map, alpha);
  }
}

function windPath(ctx, poly, map, sign) {
  const pts = poly.map(([x, y]) => map(x, y));
  let area = 0;
  for (let i = 0; i < pts.length; i++) { const [ax, ay] = pts[i], [bx, by] = pts[(i + 1) % pts.length]; area += ax * by - bx * ay; }
  const ordered = Math.sign(area) === sign ? pts : pts.reverse();
  ordered.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
  ctx.closePath();
}

window.Scene = Scene;
window.OPTIONS = window.OPTIONS ?? [];
