(() => {
  const rr = (r, a, b) => a + (b - a) * r();
  const pick = (r, list) => list[Math.floor(r() * list.length)];
  const PI = Math.PI;
  const bumpy = (cx, cy, rx, ry, seed, n = 9, jag = 0.14) => {
    const r = mulberry(seed);
    return Array.from({ length: n }, (_, i) => { const a = (i / n) * TAU, k = 1 + (i % 2 ? jag : -jag * 0.45) * (0.6 + 0.8 * r()); return [cx + Math.cos(a) * rx * k, cy + Math.sin(a) * ry * k]; });
  };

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

  function umbrellaPine(h) {
    const t = h / 10, lobes = [[-1.2 * t, -8.8 * t, 3.0 * t], [2.4 * t, -9.5 * t, 2.4 * t], [-3.8 * t, -8.1 * t, 1.8 * t]];
    const still = [S([0, 0], [0.5 * t, -3.4 * t], [-0.2 * t, -6.6 * t], [0.4 * t, -8.4 * t]), S([0.1 * t, -5.4 * t], [1.2 * t, -6.3 * t], [2.4 * t, -7.6 * t]), S([-0.1 * t, -6.4 * t], [-1.4 * t, -7.0 * t], [-2.8 * t, -7.8 * t]), ...lobes.flatMap(([a, b, w]) => lobe(a, b, w))];
    return { still, hull: [...lobes.map(([a, b, w]) => lobeHull(a, b, w)), [[-0.15 * t, 0], [0.5 * t, -3.4 * t], [0.4 * t, -8.4 * t], [0.7 * t, -8.4 * t], [0.7 * t, -3.4 * t], [0.2 * t, 0]]] };
  }
  const catMast = (h, arm, rev = 1) => [L([0, 0], [0, -h]), L([-0.14, 0], [0.14, 0]), L([0, -h * 0.92], [arm * rev, -h * 0.87]), L([0, -h * 0.79], [arm * 0.55 * rev, -h * 0.9]), L([arm * rev, -h * 0.87], [arm * rev, -h * 0.84]), L([-0.1, -h], [0.1, -h])];
  const pineTier = (hgt, w, i) => { const y0 = -hgt * (0.16 + 0.27 * i), y1 = -hgt * (0.5 + 0.25 * i), q = w * (1 - 0.27 * i); return [[-q, y0], [-q * 0.45, y0 - (y0 - y1) * 0.5], [0, y1], [q * 0.45, y0 - (y0 - y1) * 0.5], [q, y0]]; };
  const pine = (hgt, w = hgt * 0.34) => [L([0, 0], [0, -hgt * 0.22]), ...[0, 1, 2].map(i => S(...pineTier(hgt, w, i)))];
  const pineHull = (hgt, w = hgt * 0.34) => [...[0, 1, 2].map(i => catmull(pineTier(hgt, w, i)).filter((_, j, all) => j % 4 === 0 || j === all.length - 1)), [[-0.03 * hgt, 0], [-0.03 * hgt, -0.17 * hgt], [0.03 * hgt, -0.17 * hgt], [0.03 * hgt, 0]]];
  const wisp = (t, x, y, sc) => fade({ pts: catmull(Array.from({ length: 6 }, (_, j) => [x - j * 0.5 * sc + 0.2 * sc * Math.sin(t * 0.9 - j * 0.9), y - j * 0.55 * sc])) }, 0.55);
  const dashes = (add, r, len, m, lo, hi, a, y = 0) => { for (let x = 0; x < len; ) { const l = rr(r, lo, hi) * len; add(x, [fade(L([0, y], [l * m * 0.5, y + (r() - 0.5) * 0.3 * m], [l * m, y]), a)], { fine: true }); x += l * rr(r, 1.05, 1.5); } };
  const islet = w => [S([-w / 2, 0.3], [-w * 0.3, -0.5], [0, -0.7], [w * 0.3, -0.45], [w / 2, 0.3]), fade(S([-w * 0.34, 0.6], [0, 0.85], [w * 0.34, 0.6]), 0.6)];
  const along = (r, len, lo, hi, f) => { for (let x = rr(r, 0, lo); x < len; x += rr(r, lo, hi)) f(x); };
  const shifted = (polys, dx, dy) => polys.map(poly => poly.map(([a, b]) => [a + dx, b + dy]));

  function boxOfPts(pts, box = [Infinity, Infinity, -Infinity, -Infinity]) {
    for (const [x, y] of pts) { if (x < box[0]) box[0] = x; if (y < box[1]) box[1] = y; if (x > box[2]) box[2] = x; if (y > box[3]) box[3] = y; }
    return box;
  }
  function boxOf(parts, hull) {
    const box = [Infinity, Infinity, -Infinity, -Infinity];
    for (const c of parts) boxOfPts(c.pts, box);
    if (hull) for (const poly of hull) boxOfPts(poly, box);
    return box;
  }
  const overlaps = (a, b) => a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3];
  function clockwise(poly) {
    let area = 0;
    for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) area += (poly[j][0] - poly[i][0]) * (poly[j][1] + poly[i][1]);
    return area < 0 ? poly.slice().reverse() : poly;
  }
  function convexHull(points) {
    const pts = points.slice().sort((a, b) => a[0] - b[0] || a[1] - b[1]), cross = (o, a, b) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    const chain = list => { const out = []; for (const p of list) { while (out.length > 1 && cross(out.at(-2), out.at(-1), p) <= 0) out.pop(); out.push(p); } out.pop(); return out; };
    return [...chain(pts), ...chain(pts.slice().reverse())];
  }
  function insidePoly(x, y, p) {
    let inside = false;
    for (let i = 0, j = p.length - 1; i < p.length; j = i++) {
      const [xi, yi] = p[i], [xj, yj] = p[j];
      if ((yi > y) !== (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
    }
    return inside;
  }
  const insideAny = (x, y, polys) => polys.some(P => x >= P.box[0] && x <= P.box[2] && y >= P.box[1] && y <= P.box[3] && insidePoly(x, y, P.pts));
  function segmentHit(a, b, c, d) {
    const rx = b[0] - a[0], ry = b[1] - a[1], sx = d[0] - c[0], sy = d[1] - c[1], den = rx * sy - ry * sx;
    if (Math.abs(den) < 1e-9) return -1;
    const qx = c[0] - a[0], qy = c[1] - a[1], u = (qx * ry - qy * rx) / den;
    return u >= 0 && u <= 1 ? (qx * sy - qy * sx) / den : -1;
  }
  function crossings(a, b, polys) {
    const ts = [0, 1], sb = [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])];
    for (const P of polys) {
      if (!overlaps(sb, P.box)) continue;
      const p = P.pts;
      for (let i = 0, j = p.length - 1; i < p.length; j = i++) { const t = segmentHit(a, b, p[j], p[i]); if (t > 0 && t < 1) ts.push(t); }
    }
    return ts.sort((x, y) => x - y);
  }
  function clipOutside(part, polys) {
    const pts = part.pts, runs = [];
    let run = null;
    const at = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    for (let i = 1; i < pts.length; i++) {
      const a = pts[i - 1], b = pts[i], ts = crossings(a, b, polys);
      for (let k = 1; k < ts.length; k++) {
        if (ts[k] - ts[k - 1] < 1e-6) continue;
        const [mx, my] = at(a, b, (ts[k - 1] + ts[k]) / 2);
        if (insideAny(mx, my, polys)) { run = null; continue; }
        if (!run) { run = [at(a, b, ts[k - 1])]; runs.push(run); }
        run.push(at(a, b, ts[k]));
      }
    }
    return runs.map(q => ({ pts: q, a: part.a }));
  }
  function occludeWithin(items) {
    for (let i = 0; i < items.length - 1; i++) {
      const A = items[i], polys = [];
      for (let j = i + 1; j < items.length; j++) {
        const B = items[j];
        if (!B.hull || !overlaps(A.box, B.box)) continue;
        for (const pts of B.hull) { const box = boxOfPts(pts); if (overlaps(A.box, box)) polys.push({ pts, box }); }
      }
      if (!polys.length) continue;
      const u = unionBox(polys);
      A.parts = A.parts.flatMap(c => (overlaps(boxOfPts(c.pts), u) ? clipOutside(c, polys) : [c]));
    }
  }
  const unionBox = polys => polys.reduce((u, P) => [Math.min(u[0], P.box[0]), Math.min(u[1], P.box[1]), Math.max(u[2], P.box[2]), Math.max(u[3], P.box[3])], [Infinity, Infinity, -Infinity, -Infinity]);

  function bankOfPines(r, add, x, m, dy) {
    const w = rr(r, 16, 34), n = 2 + Math.floor(r() * 3), bank = S([0, 0], [w * 0.25, -1.3], [w * 0.7, -1.5], [w, 0]);
    add(x, [bank, fade(L([w * 0.1, 0.9], [w * 0.8, 0.9]), 0.5)], { dy, grounded: true, hull: [bank.pts] });
    for (let i = 0; i < n; i++) {
      const hg = rr(r, 7, 12), ox = w * (0.2 + (0.6 * i) / Math.max(1, n - 1)), lift = bank.pts.reduce((best, p) => (Math.abs(p[0] - ox) < Math.abs(best[0] - ox) ? p : best))[1] + 0.15;
      add(x + ox / m, move(pine(hg), ([a, b]) => [a, b + lift]), { dy: dy + 0.02 * (i % 2 ? 1 : -1) * (i + 1), grounded: true, hull: shifted(pineHull(hg), 0, lift) });
    }
  }

  function townHouse(cw, hg, rf, gable, ch) {
    const roof = gable ? [[-cw, -hg], [0, -hg - rf], [cw, -hg]] : [[-cw - 0.4, -hg], [-cw + 1.2, -hg - rf], [cw - 1.2, -hg - rf], [cw + 0.4, -hg]];
    const roofAt = x => { for (let i = 1; i < roof.length; i++) { const [a, b] = [roof[i - 1], roof[i]]; if (x >= a[0] && x <= b[0]) return lerp(a[1], b[1], (x - a[0]) / (b[0] - a[0] || 1)); } return -hg; };
    const ya = roofAt(ch), yb = roofAt(ch + 0.9), ct = Math.min(ya, yb) - 1.3, stack = [[ch, ya], [ch, ct], [ch + 0.9, ct], [ch + 0.9, yb]];
    const walls = gable ? [L([-cw, 0], ...roof, [cw, 0])] : [L([-cw, 0], [-cw, -hg]), L([cw, 0], [cw, -hg]), L(...roof, [-cw - 0.4, -hg])];
    return { parts: [...walls, L(...stack)], hull: [[[-cw, 0], [-cw, -hg], ...roof.filter(([x]) => Math.abs(x) < cw), [cw, -hg], [cw, 0]], stack], smoke: ct - 0.2 };
  }

  const DOMED = { parts: [L([0, 0], [0, -26], [8, -26], [8, 0]), L([8, -18], [30, -18], [30, 0]), arc(19, -18, 8, 9, PI, TAU, 14), L([19, -27], [19, -33]), L([2.5, -26], [4, -40], [5.5, -26])], hull: [[[0, 0], [0, -26], [8, -26], [8, -18], [30, -18], [30, 0]], arc(19, -18, 8, 9, PI, TAU, 14).pts, [[2.5, -26], [4, -40], [5.5, -26]]] };
  const SPIRED = { parts: [L([0, 0], [0, -12], [14, -12]), L([14, 0], [14, -30], [17, -44], [20, -30], [20, 0]), L([20, -14], [44, -14], [44, 0]), fade(L([14, -30], [20, -30]), 0.6)], hull: [[[0, 0], [0, -12], [14, -12], [14, -30], [17, -44], [20, -30], [20, -14], [44, -14], [44, 0]]] };
  const LIGHTHOUSE = (() => {
    const head = S([0, 0], [40, -16], [90, -22], [150, -14], [200, 0]);
    return { still: [head, L([84, -22], [86, -62], [94, -62], [96, -22]), L([82, -62], [98, -62]), L([86, -62], [86, -70], [94, -70], [94, -62]), L([85, -70], [90, -76], [95, -70])], hull: [head.pts, [[84, -21], [86, -62], [94, -62], [96, -21]], [[86, -62], [86, -70], [94, -70], [94, -62]], [[85, -70], [90, -76], [95, -70]]] };
  })();

  const LANDS = {
    lake: {
      far(r, add, len, m, F) {
        dashes(add, r, len, m, 0.25, 0.5, 0.8);
        along(r, len, 0.22 * F, 0.42 * F, x => { const w = rr(r, 480, 800), hg = rr(r, 170, 270), pk = [[0, 0], [0.3 * w, -0.7 * hg], [0.42 * w, -0.62 * hg], [0.55 * w, -hg], [0.7 * w, -0.55 * hg], [0.8 * w, -0.6 * hg], [w, 0]]; add(x, [L(...pk), fade(L([0.46 * w, -0.72 * hg], [0.5 * w, -0.62 * hg], [0.55 * w, -0.74 * hg], [0.6 * w, -0.62 * hg], [0.65 * w, -0.7 * hg]), 0.6)], { hull: [pk] }); });
      },
      mid(r, add, len, m, F) {
        along(r, len, 0.35 * F, 0.8 * F, x => {
          const q = r(), dy = rr(r, 2, 14), dyLand = rr(r, 1, 5), dyWater = rr(r, 10, 15);
          if (q < 0.55) bankOfPines(r, add, x, m, dyLand);
          else if (q < 0.75) add(x, sailboat.still, { dy: dyWater, hull: sailboat.hull });
          else add(x, [fade(S([0, 0], [4, -0.5], [8, 0], [12, 0.4], [16, 0]), 0.6)], { dy: dy + 8, fine: true });
        });
        along(r, len, 0.1 * F, 0.3 * F, x => add(x, [fade(S([0, 0], [3, -0.35], [6, 0]), 0.5)], { dy: rr(r, 6, 17), fine: true }));
      },
      near(r, add, len, m, F) {
        along(r, len, 0.5 * F, 1.3 * F, x => { const hg = rr(r, 6, 9.5); add(x, [...pine(hg), ...islet(hg * 0.9)], { hull: pineHull(hg), dy: 3.2, grounded: true }); });
      },
    },
    town: {
      far(r, add, len, m, F) {
        dashes(add, r, len, m, 0.1, 0.25, 0.6);
        along(r, len, 0.3 * F, 0.6 * F, x => { const b = r() < 0.5 ? DOMED : SPIRED; add(x, b.parts, { z: 900, hull: b.hull }); });
      },
      mid(r, add, len, m, F) {
        for (let x = rr(r, 0, 0.2) * F; x < len; ) {
          const n = 2 + Math.floor(r() * 4);
          for (let i = 0; i < n && x < len; i++) {
            const w = rr(r, 7, 11), hg = rr(r, 5, 8.5), rf = rr(r, 3, 4.6), cw = w / 2, gable = r() < 0.5, ch = rr(r, -cw * 0.5, cw * 0.4);
            const house = townHouse(cw, hg, rf, gable, ch);
            add(x + cw / m, house.parts, { hull: house.hull, live: r() < 0.4 ? t => [wisp(t, ch + 0.45, house.smoke, 1.4)] : null });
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
        along(r, len, 0.3 * F, 0.5 * F, x => { const w = rr(r, 700, 1200), hg = rr(r, 70, 150), ridge = S([0, 0], [0.25 * w, -0.7 * hg], [0.5 * w, -hg], [0.78 * w, -0.5 * hg], [w, 0]); add(x, [ridge, fade(S([0.3 * w, -0.45 * hg], [0.5 * w, -0.62 * hg], [0.7 * w, -0.38 * hg]), 0.5)], { hull: [ridge.pts] }); });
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
        along(r, len, 0.5 * F, 0.9 * F, x => { const b = r() < 0.5 ? LIGHTHOUSE : ferry; add(x, b.still, { z: 1500, hull: b.hull }); });
      },
      mid(r, add, len, m, F) {
        along(r, len, 0.3 * F, 0.7 * F, x => { const b = r() < 0.6 ? sailboat : fishingBoat; add(x, b.still, { dy: rr(r, 2, 16), hull: b.hull }); });
        along(r, len, 0.08 * F, 0.22 * F, x => add(x, [fade(S([0, 0], [2.5, -0.4], [5, 0], [7.5, 0.3], [10, 0]), 0.55)], { dy: rr(r, 3, 26), fine: true }));
        along(r, len, 0.5 * F, 1.1 * F, x => { const ph = r() * 9, hg = rr(r, 8, 18); add(x, [], { live: t => [gullM(0, -hg, flapOf(t, ph), 1.6), gullM(-3, -hg - 1.2, flapOf(t, ph + 1.3), 1.6)] }); });
      },
      near(r, add, len, m, F) {
        along(r, len, 0.35 * F, 0.9 * F, x => add(x, [...tuftM(0, 0, 1.5), ...tuftM(0.6, 0, 1.1), ...islet(3.6)], { dy: rr(r, 0.4, 1.4) }));
        along(r, len, 0.6 * F, 0.7 * F, x => add(x, [L([0, 0], [0.15, -1.4]), fade(S([0.15, -1.1], [(0.65 * F * m) / 2, -0.8], [0.65 * F * m, -1.1]), 0.5), fade(S([-1, 0.3], [(0.65 * F * m) / 2, -0.45], [0.65 * F * m + 1, 0.3]), 0.7)], { dy: 0.5 }));
      },
    },
  };
  LANDS.shore = {
      far(r, add, len, m, F) {
        dashes(add, r, len, m, 0.3, 0.55, 0.85);
        along(r, len, 0.5 * F, 0.9 * F, x => { const w = rr(r, 400, 800), hg = rr(r, 14, 30), ridge = S([0, 0], [0.3 * w, -0.7 * hg], [0.65 * w, -hg], [w, 0]); add(x, [ridge, fade(S([0.1 * w, 0], [0.5 * w, -0.35 * hg], [0.9 * w, 0]), 0.5)], { hull: [ridge.pts] }); });
        along(r, len, 0.7 * F, 1.4 * F, x => add(x, move(sailboat.still, ([a, b]) => [a * 14, b * 14]), { hull: sailboat.hull.map(p => p.map(([a, b]) => [a * 14, b * 14])), dy: rr(r, 1, 3) }));
      },
      mid(r, add, len, m, F) {
        along(r, len, 0.4 * F, 0.9 * F, x => { const q = r(); if (q < 0.5) { const h = rr(r, 7, 10), sh = umbrellaPine(h); add(x, [...sh.still, ...islet(h * 1.15)], { hull: sh.hull, dy: rr(r, 2, 5), grounded: true }); } else add(x, sailboat.still, { hull: sailboat.hull, dy: rr(r, 9, 15) }); });
        along(r, len, 0.08 * F, 0.22 * F, x => add(x, [fade(S([0, 0], [2.5, -0.4], [5, 0], [7.5, 0.3], [10, 0]), 0.55)], { dy: rr(r, 3, 26), fine: true }));
        along(r, len, 0.6 * F, 1.2 * F, x => { const ph = r() * 9, hg = rr(r, 8, 18); add(x, [], { live: t => [gullM(0, -hg, flapOf(t, ph), 1.6), gullM(-3, -hg - 1.2, flapOf(t, ph + 1.3), 1.6)] }); });
      },
      near(r, add, len, m, F) {
        along(r, len, 0.35 * F, 0.9 * F, x => add(x, [...tuftM(0, 0, 1.5), ...tuftM(0.6, 0, 1.1), ...islet(3.6)], { dy: rr(r, 0.4, 1.4) }));
        along(r, len, 0.7 * F, 1.0 * F, x => add(x, [L([0, 0], [0, -0.9]), L([(0.6 * F * m), 0], [(0.6 * F * m), -0.9]), fade(S([0, -0.8], [(0.3 * F * m), -0.5], [(0.6 * F * m), -0.8]), 0.5), fade(S([-1, 0.3], [(0.3 * F * m), -0.45], [(0.6 * F * m) + 1, 0.3]), 0.7)], { dy: 0.5 }));
      },
  };
  LANDS.halt = LANDS.winter;
  LANDS.valley = {
    far(r, add, len, m, F) {
      dashes(add, r, len, m, 0.2, 0.4, 0.7);
      along(r, len, 0.3 * F, 0.5 * F, x => { const w = rr(r, 600, 1100), hg = rr(r, 80, 150), ridge = S([0, 0], [0.2 * w, -0.6 * hg], [0.45 * w, -hg], [0.75 * w, -0.7 * hg], [w, 0]); add(x, [ridge, fade(S([0.2 * w, -0.3 * hg], [0.5 * w, -0.5 * hg], [0.8 * w, -0.3 * hg]), 0.6), fade(S([0.3 * w, -0.15 * hg], [0.55 * w, -0.3 * hg], [0.7 * w, -0.15 * hg]), 0.5)], { hull: [ridge.pts] }); });
    },
    mid(r, add, len, m, F) {
      along(r, len, 0.25 * F, 0.6 * F, x => {
        const q = r(), dy = rr(r, 1, 8);
        if (q < 0.5) { const t = blossomTree(rr(r, 6, 10), Math.floor(r() * 1e5)); add(x, t.still, { dy, hull: t.hull }); }
        else if (q < 0.75) add(x, [L([-4, 0], [-4, -2.8]), L([4, 0], [4, -2.8]), L([-4.4, -2.7], [0, -5.2]), L([0, -5.2], [4.4, -2.7]), L([-4.4, -2.7], [4.4, -2.7]), ...rect(-2.6, -2.0, 1.2, 1.0), L([-0.4, 0], [-0.4, -1.7]), L([-0.4, -1.7], [0.6, -1.7]), L([0.6, -1.7], [0.6, 0]), L([1.8, -4.3], [1.8, -5.6]), L([2.4, -3.9], [2.4, -5.6]), L([1.7, -5.6], [2.5, -5.6])], { dy, hull: [[[-4, 0], [-4, -2.7], [-4.4, -2.7], [0, -5.2], [4.4, -2.7], [4, -2.7], [4, 0]]], live: t => [wisp(t, 2.1, -5.8, 1.4)] });
        else add(x, [fade(S([0, 0], [4, -0.4], [8, 0], [12, 0.3], [16, 0]), 0.55), fade(S([2, 1.5], [7, 1.2], [13, 1.6]), 0.45)], { dy: dy + 6, fine: true });
      });
    },
    near(r, add, len, m, F) {
      along(r, len, 0.45 * F, 1.0 * F, x => { const t = blossomTree(rr(r, 7, 10), Math.floor(r() * 1e5)); add(x, t.still, { hull: t.hull, dy: rr(r, 1, 4) }); });
      along(r, len, 0.3 * F, 0.7 * F, x => add(x, tuftM(0, 0, 1.2), { dy: rr(r, 0.3, 1.2), fine: true }));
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
        else add(x, [fade(S([0, 0], [6, -0.3], [12, 0], [18, 0.2]), 0.55), fade(S([3, 1.6], [10, 1.4], [17, 1.7]), 0.45)], { dy: dy + 5, fine: true });
      });
    },
    near(r, add, len, m, F) {
      for (let x = 0.3 * F; x < len; x += 0.95 * F) add(x, catMast(7.5, 2.4, -1));
      along(r, len, 0.3 * F, 0.8 * F, x => add(x, tuftM(0, 0, 0.9), { dy: rr(r, 0.2, 1.2), fine: true }));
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
  ].map(set => set.map(t => (t.parts ? t : { parts: t })).map(t => ({ ...t, hull: [clockwise(convexHull(t.parts.flatMap(c => c.pts)))] })));

  const tvKinds = ['crt', 'flat', 'portable', 'console'];
  const frac1 = v => v - Math.floor(v);
  const PICS = [
    (k, t) => [fade(S([-5, -1.2 + 0.4 * Math.sin(t * 0.5)], [-2, -2.8], [1, -1.6], [5, -3.2]), 0.85), fade(ell(2.6, -5.4, 1.1, 1.1, 10), 0.7)],
    (k, t) => [fade(S([-5, 0.4 + 0.15 * Math.sin(t * 1.2)], [-2, -0.3], [1, 0.4], [5, -0.2]), 0.7), L([0, 0.2], [0, -4]), L([0.2, -3.8], [2.6, -0.8], [0.2, -0.8]), L([-0.2, -3], [-2, -0.9], [-0.2, -0.9]), fade(L([-2.4, 0.2], [2.8, 0.2], [2, 1.1], [-1.6, 1.1], [-2.4, 0.2]), 0.8)],
    (k, t) => [L([0, 0], [0, -1]), S([-2, -1], [0, -3.6], [2, -1]), S([-1.5, -2.6], [0, -4.8], [1.5, -2.6]), S([-1, -4.2], [0, -6], [1, -4.2])],
    (k, t) => [fade(L([-6, 0], [-3.2, -4], [-1.6, -2.2], [0, -5.6], [2.2, -2.4], [3.4, -3.6], [6, 0]), 0.9)],
    (k, t) => [L([0, 0], [0, -2.6]), ell(0, -4.2, 1.8, 1.6, 12), fade(arc(0, -4.2, 0.9, 0.8, PI * 1.1, PI * 1.9, 6), 0.6)],
    (k, t) => [L([-2.8, 0], [-2.8, -3], [-0.6, -3], [-0.6, 0]), L([-0.6, -2], [2.4, -2], [2.4, 0]), L([-2.8, -3], [-1.7, -4.4], [-0.6, -3]), L([0.9, 0], [0.9, -1.2], [1.8, -1.2], [1.8, 0])],
  ];
  function tvPicture(pic, sc, t, ph, sp) {
    const sw = sc.x1 - sc.x0, hh = Math.abs(sc.y1 - sc.y0), base = sc.y1 - 0.18 * hh, k = Math.min(sw, hh) * 0.075;
    const out = [fade(L([sc.x0 + 0.05 * sw, base], [sc.x1 - 0.05 * sw, base]), 0.55)];
    const x = sc.x1 - 0.12 * sw - frac1(ph + t * sp) * 0.78 * sw, edge = Math.min(1, (x - sc.x0 - 0.14 * sw) / (0.12 * sw), (sc.x1 - 0.14 * sw - x) / (0.12 * sw));
    if (edge <= 0) return out;
    for (const c of PICS[pic](k, t)) out.push({ ...c, a: (c.a ?? 1) * edge, pts: c.pts.map(([a, b]) => [x + a * k, base + b * k]) });
    return out;
  }
  function tvSet(kind, w, seed) {
    const r = mulberry(seed), pic = Math.floor(r() * PICS.length), ph = r(), sp = 0.03 + r() * 0.04;
    let parts = [], sc;
    if (kind === 'crt') {
      const h = w * 0.78;
      sc = { x0: -0.42 * w, x1: 0.2 * w, y0: -0.9 * h, y1: -0.16 * h };
      parts = [L([-w / 2, 0], [-w / 2, -h], [w / 2, -h], [w / 2, 0], [-w / 2, 0]), S([sc.x0, sc.y0], [sc.x0 - 0.02 * w, (sc.y0 + sc.y1) / 2], [sc.x0, sc.y1]), S([sc.x0, sc.y1], [(sc.x0 + sc.x1) / 2, sc.y1 + 0.03 * h], [sc.x1, sc.y1]), S([sc.x1, sc.y1], [sc.x1 + 0.02 * w, (sc.y0 + sc.y1) / 2], [sc.x1, sc.y0]), S([sc.x1, sc.y0], [(sc.x0 + sc.x1) / 2, sc.y0 - 0.03 * h], [sc.x0, sc.y0]), ell(0.34 * w, -0.56 * h, 0.06 * w, 0.06 * w, 8), L([-0.12 * w, -h - 0.24 * w], [0, -h], [0.16 * w, -h - 0.26 * w])];
    } else if (kind === 'flat') {
      const h = w * 0.58;
      sc = { x0: -0.45 * w, x1: 0.45 * w, y0: -h - 0.1 * w, y1: -0.14 * w };
      parts = [...rect(-w / 2, -h - 0.14 * w, w, h + 0.02 * w), L([-0.06 * w, -0.12 * w], [-0.1 * w, 0], [0.1 * w, 0], [0.06 * w, -0.12 * w])];
    } else if (kind === 'portable') {
      const h = w * 0.74;
      sc = { x0: -0.4 * w, x1: 0.12 * w, y0: -0.85 * h, y1: -0.2 * h };
      parts = [L([-w / 2, 0], [-w / 2, -h], [w / 2, -h], [w / 2, 0], [-w / 2, 0]), S([-0.3 * w, -h], [-0.28 * w, -h - 0.2 * w], [0.28 * w, -h - 0.2 * w], [0.3 * w, -h]), ...rect(sc.x0, sc.y0, sc.x1 - sc.x0, sc.y1 - sc.y0)];
    } else {
      const h = w * 0.62;
      sc = { x0: -0.46 * w, x1: 0.02 * w, y0: -0.88 * h - 0.14 * w, y1: -0.2 * h - 0.14 * w };
      parts = [...rect(-w / 2, -h - 0.14 * w, w, h), ...[-0.42, 0.42].map(x => L([x * w, -0.14 * w], [x * w * 1.04, 0])), ...rect(sc.x0, sc.y0, sc.x1 - sc.x0, sc.y1 - sc.y0), fade(L([0.12 * w, sc.y0 + 0.1 * w], [0.4 * w, sc.y0 + 0.1 * w]), 0.55)];
    }
    return { parts: slips(parts, seed + 3, 0.1), live: t => tvPicture(pic, sc, t, ph, sp) };
  }

  function tvWall(w, h, rows, cols, seed) {
    const r = mulberry(seed), parts = [], lives = [], rowH = (h - 0.9) / rows, cell = (w - 1.2) / cols;
    parts.push(...rect(-w / 2, -h, w, h));
    for (let i = 0; i < rows; i++) {
      const by = -0.5 - (rows - 1 - i) * rowH;
      parts.push(fade(L([-w / 2 + 0.3, by], [w / 2 - 0.3, by]), 0.7));
      for (let j = 0; j < cols; j++) {
        const kind = tvKinds[Math.floor(r() * 4)], tw = Math.min(cell * 0.86, (rowH - 0.35) * (kind === 'console' ? 1.5 : kind === 'flat' ? 1.7 : 1.3)) * (0.9 + 0.1 * r());
        const tv = tvSet(kind, tw, Math.floor(r() * 1e6)), cx = -w / 2 + 0.6 + cell * (j + 0.5);
        parts.push(...tv.parts.map(c => ({ ...c, pts: c.pts.map(([x, y]) => [cx + x, by + y]) })));
        lives.push(t => tv.live(t).map(c => ({ ...c, pts: c.pts.map(([x, y]) => [cx + x, by + y]) })));
      }
    }
    return { parts, live: t => lives.flatMap(f => f(t)) };
  }

  function shopFront(r, w, h, wall, big) {
    const parts = [], lives = [];
    parts.push(L([-w / 2, 0], [-w / 2, -h], [w / 2, -h], [w / 2, 0]), L([-w / 2 - 0.3, -h], [w / 2 + 0.3, -h]));
    const dw = big ? 2.4 : 1.5, winW = w - dw - (big ? 2.6 : 1.8), wx = -w / 2 + (big ? 1.1 : 0.7) + winW / 2, wh = h * (big ? 0.7 : 0.58);
    if (wall) {
      const tw = tvWall(winW, wh, wall.rows, wall.cols, wall.seed);
      parts.push(...tw.parts.map(c => ({ ...c, pts: c.pts.map(([x, y]) => [wx + x, y - 0.2]) })));
      lives.push(t => tw.live(t).map(c => ({ ...c, pts: c.pts.map(([x, y]) => [wx + x, y - 0.2]) })));
    } else {
      parts.push(...rect(wx - winW / 2, -wh - 0.2, winW, wh), fade(L([wx - winW / 2 + 0.5, -wh * 0.3 - 0.2], [wx + winW / 2 - 0.5, -wh * 0.3 - 0.2]), 0.5));
    }
    const ay = -wh - 0.5, scallops = Math.max(3, Math.round(winW / (big ? 2 : 1.2)));
    for (let i = 0; i < scallops; i++) { const x0 = wx - winW / 2 + (winW * i) / scallops, x1 = wx - winW / 2 + (winW * (i + 1)) / scallops; parts.push(S([x0, ay], [(x0 + x1) / 2, ay + 0.5], [x1, ay])); }
    
    const dx = w / 2 - 0.7 - dw / 2;
    parts.push(L([dx - dw / 2, 0], [dx - dw / 2, -h * 0.5], [dx + dw / 2, -h * 0.5], [dx + dw / 2, 0]), ell(dx + dw * 0.3, -h * 0.22, 0.12, 0.12, 6));
    return { parts: slips(parts, Math.floor(r() * 1e5), 0.1), live: t => lives.flatMap(f => f(t)), hull: [[[-w / 2, 0], [-w / 2, -h], [w / 2, -h], [w / 2, 0]]] };
  }

  const lampPost = h => [L([0, 0], [0, -h]), L([-0.2, 0], [0.2, 0]), S([0, -h], [0.1, -h - 0.4], [0.6, -h - 0.45]), L([0.45, -h - 0.45], [0.95, -h - 0.45]), L([0.5, -h - 0.45], [0.5, -h - 1]), L([0.9, -h - 0.45], [0.9, -h - 1]), L([0.4, -h - 1.05], [1, -h - 1.05])];
  const planterHull = h => [[[-0.5, 0], [-0.4, -0.6], [0.4, -0.6], [0.5, 0]], ell(0, -h * 0.72, h * 0.22, h * 0.2, 12).pts];
  const planter = h => [L([-0.5, 0], [-0.4, -0.6], [0.4, -0.6], [0.5, 0]), L([-0.5, 0], [0.5, 0]), L([0, -0.6], [0, -h * 0.55]), ell(0, -h * 0.72, h * 0.22, h * 0.2, 12), fade(arc(0, -h * 0.72, h * 0.12, h * 0.1, PI * 1.1, PI * 1.9, 6), 0.5)];

  LANDS.shop = {
    far(r, add, len, m, F) {
      dashes(add, r, len, m, 0.12, 0.3, 0.6);
      along(r, len, 0.4 * F, 0.7 * F, x => {
        const w = rr(r, 40, 85), hg = rr(r, 45, 130), parts = [L([0, 0], [0, -hg], [w, -hg], [w, 0])];
        parts.push(fade(L([w * 0.2, -hg * 0.4], [w * 0.8, -hg * 0.4]), 0.45));
        if (r() < 0.4) parts.push(L([w * 0.5, -hg], [w * 0.5, -hg - rr(r, 14, 30)]));
        add(x, parts, { z: 900, hull: [[[0, 0], [0, -hg], [w, -hg], [w, 0]]] });
      });
    },
    mid(r, add, len, m, F) {
      for (let x = rr(r, 0, 0.15) * F; x < len; ) {
        const q = r(), w = rr(r, 11, 15), h = rr(r, 6.6, 8.4);
        if (q < 0.3) {
          const sh = shopFront(r, w, h, null);
          add(x + w / 2 / m, sh.parts, { hull: sh.hull });
        } else { const h = rr(r, 5, 7); add(x + 0.5 / m, planter(h), { hull: planterHull(h) }); }
        x += (w + rr(r, 0.3, 1.4)) / m + rr(r, 0.25, 0.6) * F;
        if (r() < 0.3) { add(x, lampPost(rr(r, 5, 6.4))); x += rr(r, 0.1, 0.25) * F; }
      }
    },
    near(r, add, len, m, F, G, sg) {
      const w = G.p ? 18 : 30, h = G.p ? 9.4 : 11.4, wall = shopFront(r, w, h, { rows: 2, cols: G.p ? 2 : 4, seed: Math.floor(r() * 1e6) }, true);
      const at = (len / (sg.t1 - sg.t0)) * (sg.k === 0 ? 20 - sg.t0 : 37) - G.W + G.cx;
      add(at, wall.parts, { hull: wall.hull, live: wall.live, big: true });
      along(r, len, 0.9 * F, 1.5 * F, x => { if (Math.abs(x - at) > 0.5 * F) add(x, lampPost(rr(r, 4.6, 5.4))); });
    },
  };

  const LAYERS = [{ key: 'far', v: 0.012, z: 1500, dyK: 1, tone: 0.75 }, { key: 'mid', v: 0.034, z: 85, dyK: 0.5, tone: 0.95 }, { key: 'near', v: 0.085, z: 45, dyK: 1, tone: 1 }];
  const LAND_IDS = ['halt', 'valley', 'polder', 'shore', 'lake', 'town', 'coast', 'shop'];
  const ERA = { halt: 'A', valley: 'B', polder: 'C', shore: 'B', lake: 'A', town: 'C', coast: 'B', shop: 'D' };
  const VARIANT_ERA = { wooden: 'A', arched: 'B', panorama: 'C' };
  const SEG = 46, CRUISE_RAMP = 20;
  const SLOTS = ['win', 'lamp', 'curtain', 'deco', 'sill', 'bench', 'rack', 'ceil', 'floor'];
  const PER_WINDOW = new Set(['win', 'lamp', 'curtain', 'deco', 'sill']);
  const ORDERS = [['lamp', 'ceil', 'bench', 'win', 'curtain', 'deco', 'floor', 'sill', 'rack'], ['win', 'bench', 'deco', 'lamp', 'sill', 'ceil', 'curtain', 'rack', 'floor'], ['ceil', 'win', 'sill', 'lamp', 'bench', 'floor', 'deco', 'curtain', 'rack']];

  function makeRoute(seed, first) {
    const seq = [first], r = mulberry(seed * 31 + 7);
    function next() {
      const last = seq.at(-1), recent = seq.slice(-3);
      if (last === 'town' && r() < 0.55) return 'shop';
      const pool = LAND_IDS.filter(id => id !== 'shop' && !recent.includes(id));
      return pool[Math.floor(r() * pool.length)];
    }
    return k => { while (seq.length <= Math.max(0, k)) seq.push(next()); return seq[Math.max(0, k)]; };
  }

  const startOf = k => (k <= 0 ? -400 + k * 1e4 : 50 + (k - 1) * SEG);
  const segAt = ph => { let k = 0; while (startOf(k + 1) <= ph) k++; return k; };

  const WATER_SHAPES = [sailboat.still, fishingBoat.still, ferry.still];
  function withGround(parts) {
    if (!parts.length || WATER_SHAPES.includes(parts)) return parts;
    let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
    for (const c of parts) for (const [x, y] of c.pts) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
    if (y1 - y0 < 3.5 || y1 < -0.5 || y1 > 2.5) return parts;
    const w = x1 - x0, cx = (x0 + x1) / 2;
    return [...parts, ...(w > 9 ? [fade(L([x0 - 0.5, 0.05], [x1 + 0.5, 0.05]), 0.7)] : move(islet(Math.max(2, w * 1.15)).slice(0, 1), ([x, y]) => [cx + x, y]))];
  }

  function landJourney(G, order) {
    const F = G.F, hC = 4;
    const layers = LAYERS.map((Ly, li) => {
      const v = Ly.v * F, segs = new Map();
      const seg = k => {
        if (!segs.has(k)) {
          const t0 = startOf(k), len = v * (startOf(k + 1) - t0), feats = [], r = mulberry(1000 + k * 37 + li * 7 + (G.p ? 5 : 0));
          LANDS[order(k)][Ly.key](r, (at, parts, o = {}) => { if (!(G.p && o.fine)) feats.push({ at, parts: Ly.key === 'far' || o.grounded ? parts : withGround(parts), ...o }); }, len, Ly.z / F, F, G, { k, t0, t1: startOf(k + 1) });
          segs.set(k, { t0, feats });
        }
        return segs.get(k);
      };
      const placed = (f, sg, ph, t) => {
        const z = f.z ?? Ly.z, kk = F / z, x = G.W - (v * (ph - sg.t0) - f.at);
        if (x > G.W + 40 || x < -1.3 * F) return null;
        const y = G.hor + (hC * F) / Ly.z + (f.dy ?? 0) * kk * Ly.dyK, put = ([a, b]) => [x + a * kk, y + b * kk];
        const parts = (f.live ? [...f.parts, ...f.live(t)] : f.parts).map(c => ({ pts: c.pts.map(put), a: c.a }));
        const hull = f.hull ? f.hull.map(poly => clockwise(poly.map(put))) : null;
        return { parts, hull, z, dy: f.dy ?? 0, box: boxOf(parts, hull) };
      };
      const draw = (ph, parts, hull, t) => {
        const k = segAt(ph), items = [];
        for (let j = Math.max(0, k - 6); j <= k; j++) {
          const sg = seg(j);
          for (const f of sg.feats) { const it = placed(f, sg, ph, t); if (it) items.push(it); }
        }
        items.sort((a, b) => b.z - a.z || a.dy - b.dy);
        occludeWithin(items);
        for (const it of items) { parts.push(...it.parts); if (it.hull) hull.push(...it.hull); }
      };
      const landAt = (ph, x) => order(segAt(ph - (G.W - x) / v));
      const bigPhase = k => {
        if (k < 0 || order(k) !== 'shop') return null;
        const sg = seg(k), f = sg.feats.find(e => e.big);
        return f ? sg.t0 + (f.at + G.W - G.cx) / v : null;
      };
      return { draw, landAt, v, bigPhase };
    });
    return layers;
  }

  const PORTRAIT_WAGON = { top: 0.18, sill: 0.53, ww: 0.46, rowWw: 0.36, seat: 0.72, floor: 0.88, cor: 0.1 };
  function wagonG(g) {
    const p = g.portrait, F = g.F, W = g.W, H = g.H, cx = W / 2, row = p && W / H > 0.6, P = PORTRAIT_WAGON;
    const top = (p ? P.top : 0.27) * H, sill = (p ? P.sill : 0.62) * H, ww = (row ? P.rowWw : p ? P.ww : 0.56) * F, pil = 0.07 * F, pitch = ww + pil, hh = sill - top, rad = 0.018 * F;
    const back = sill + (p ? 0.03 : 0.045) * H, seat = (p ? P.seat : 0.8) * H, front = seat + (p ? 0.022 : 0.03) * H, floor = (p ? P.floor : 0.93) * H, cor = p ? P.cor * H : top - 0.055 * H;
    const n = Math.ceil((W / 2 + ww / 2) / pitch), wins = Array.from({ length: 2 * n + 1 }, (_, i) => cx + (i - n) * pitch - ww / 2);
    const bays = p && !row ? [n] : wins.map((_, i) => i).filter(i => !row || (wins[i] + ww > 0 && wins[i] < W)), bayX = bays.map(i => wins[i]);
    const pillars = p && !row ? [wins[n] - pil / 2, wins[n] + ww + pil / 2] : wins.map(x0 => x0 - pil / 2);
    const slots = p ? [] : wins.flatMap(x0 => [x0 + ww * 0.17, x0 + ww * 0.5, x0 + ww * 0.83]).filter(x => x > 0.06 * W && x < 0.94 * W);
    return { p, F, W, H, cx, top, sill, ww, pil, pitch, hh, rad, hor: top + 0.56 * hh, back, seat, front, floor, cor, n, wins, bays, bayX, pillars, slots, lampY: top + 0.2 * hh, g };
  }

  const WIN_Q = {
    A: G => ({ trx: G.rad, try: G.rad, brx: G.rad, bry: G.rad }),
    B: G => ({ trx: G.ww / 2, try: 0.3 * G.hh, brx: G.rad, bry: G.rad }),
    C: G => ({ trx: 0.24 * G.ww, try: 0.32 * G.hh, brx: 0.24 * G.ww, bry: 0.3 * G.hh }),
    D: G => ({ trx: 2, try: 2, brx: 2, bry: 2 }),
  };
  function winPoly(x0, x1, top, sill, q) {
    const pts = [], push = (cx, cy, rx, ry, a0, a1) => { for (let i = 0; i <= 8; i++) { const a = a0 + ((a1 - a0) * i) / 8; pts.push([cx + Math.cos(a) * rx, cy + Math.sin(a) * ry]); } };
    push(x1 - q.trx, top + q.try, q.trx, q.try, -PI / 2, 0);
    push(x1 - q.brx, sill - q.bry, q.brx, q.bry, 0, PI / 2);
    push(x0 + q.brx, sill - q.bry, q.brx, q.bry, PI / 2, PI);
    push(x0 + q.trx, top + q.try, q.trx, q.try, PI, PI * 1.5);
    return pts;
  }
  const loopParts = pts => [0, 1, 2, 3].map(i => ({ pts: [...pts.slice(i * 9, i * 9 + 9), ...(i === 3 ? [pts[0]] : [pts[(i + 1) * 9]])] }));
  const rowOf = (G, y, a, bow = 0) => {
    const out = [];
    for (let j = -2 * G.n - 1; j <= 2 * G.n; j++) { const xa = G.cx + (j * G.pitch) / 2, xb = xa + G.pitch / 2; if (xb < -20 || xa > G.W + 20) continue; out.push(fade(S([xa, y], [(xa + xb) / 2, y - bow], [xb, y]), a)); }
    return out;
  };
  const lens = parts => parts.map(c => ({ ...c, len: plen(c.pts) }));

  function drapes(parts, edges, top, bottom) {
    const side = (j, x) => { const fold = parts[j + 1].pts, end = fold.at(-1)[1]; return [[x, top], ...fold, ...parts[j].pts.filter(p => p[1] > end), [x, bottom]]; };
    return { parts, hull: [side(0, edges[0]), side(2, edges[1])] };
  }
  function lampHull(G, xp, k) {
    const F = G.F, yl = G.lampY;
    if (k === 'A') return [ell(xp, yl, 0.011 * F, 0.014 * F, 12).pts];
    if (k === 'B') return [[[xp - 0.013 * F, yl - 0.026 * F], [xp + 0.013 * F, yl - 0.026 * F], [xp + 0.017 * F, yl + 0.024 * F], [xp - 0.017 * F, yl + 0.024 * F]]];
    if (k === 'C') return [arc(xp, yl + 0.012 * F, 0.022 * F, 0.022 * F, PI, TAU, 8).pts];
    return [[[xp - 0.026 * F, G.cor + 0.004 * F], [xp + 0.026 * F, G.cor + 0.004 * F], [xp + 0.026 * F, G.cor + 0.02 * F], [xp - 0.026 * F, G.cor + 0.02 * F]], arc(xp, G.cor + 0.026 * F, 0.011 * F, 0.011 * F, 0, PI, 6).pts];
  }

  const PIECES = {
    win: (G, i, k) => {
      const x0 = G.wins[i], x1 = x0 + G.ww, xm = x0 + G.ww / 2, F = G.F, q = WIN_Q[k](G), sy = G.sill + 0.014 * F, d = 0.012 * F;
      const parts = loopParts(winPoly(x0, x1, G.top, G.sill, q));
      if (k === 'A') parts.push(fade(L([x0, G.top + 0.17 * G.hh], [x1, G.top + 0.17 * G.hh]), 0.6), L([xm, sy], [x0 - 0.012 * F, sy]), L([xm, sy], [x1 + 0.012 * F, sy]));
      else if (k === 'B') parts.push(L([xm, sy], [x0 - 0.016 * F, sy]), L([xm, sy], [x1 + 0.016 * F, sy]));
      else if (k === 'C') parts.push(fade(L([xm, sy + 0.002 * F], [x0 + 0.1 * G.ww, sy + 0.002 * F]), 0.7), fade(L([xm, sy + 0.002 * F], [x1 - 0.1 * G.ww, sy + 0.002 * F]), 0.7));
      else parts.push(L([x0 - 0.02 * F, sy + 0.006 * F], [x1 + 0.02 * F, sy + 0.006 * F]), fade(L([x0 - 0.02 * F, sy + 0.022 * F], [x1 + 0.02 * F, sy + 0.022 * F]), 0.6));
      return slips(parts, i * 31 + 5, 0.003 * F);
    },
    lamp: (G, i, k) => {
      const F = G.F, xp = G.wins[i] - G.pil / 2, yl = G.lampY, parts = [];
      if (k === 'A') parts.push(L([xp, yl + 0.05 * F], [xp, yl + 0.018 * F]), ell(xp, yl, 0.011 * F, 0.014 * F, 12), arc(xp, yl - 0.004 * F, 0.024 * F, 0.016 * F, PI * 1.1, PI * 1.9, 8), L([xp - 0.02 * F, yl + 0.05 * F], [xp + 0.02 * F, yl + 0.05 * F]));
      else if (k === 'B') parts.push(L([xp, G.cor], [xp, yl - 0.04 * F]), { pts: [[xp - 0.013 * F, yl - 0.026 * F], [xp + 0.013 * F, yl - 0.026 * F], [xp + 0.017 * F, yl + 0.024 * F], [xp - 0.017 * F, yl + 0.024 * F], [xp - 0.013 * F, yl - 0.026 * F]] }, L([xp - 0.015 * F, yl - 0.026 * F], [xp, yl - 0.04 * F]), L([xp + 0.015 * F, yl - 0.026 * F], [xp, yl - 0.04 * F]), ell(xp, yl, 0.006 * F, 0.009 * F, 8));
      else if (k === 'C') parts.push(L([xp, yl + 0.03 * F], [xp, yl + 0.075 * F]), arc(xp, yl + 0.012 * F, 0.022 * F, 0.022 * F, PI, TAU, 8), L([xp - 0.022 * F, yl + 0.012 * F], [xp + 0.022 * F, yl + 0.012 * F]));
      else parts.push(L([xp - 0.034 * F, G.cor + 0.004 * F], [xp + 0.034 * F, G.cor + 0.004 * F]), L([xp - 0.026 * F, G.cor + 0.004 * F], [xp - 0.026 * F, G.cor + 0.02 * F]), L([xp + 0.026 * F, G.cor + 0.004 * F], [xp + 0.026 * F, G.cor + 0.02 * F]), L([xp - 0.032 * F, G.cor + 0.02 * F], [xp - 0.02 * F, G.cor + 0.02 * F]), L([xp + 0.02 * F, G.cor + 0.02 * F], [xp + 0.032 * F, G.cor + 0.02 * F]), L([xp, G.cor + 0.004 * F], [xp, G.cor + 0.026 * F]), arc(xp, G.cor + 0.026 * F, 0.011 * F, 0.011 * F, 0, PI, 6));
      return { parts, hull: lampHull(G, xp, k) };
    },
    curtain: (G, i, k) => {
      const { F, top, hh, ww } = G, x0 = G.wins[i], x1 = x0 + ww, xm = x0 + ww / 2;
      if (k === 'B') return drapes(slips([S([x0 + 0.012 * ww, top + 0.36 * hh], [x0 + 0.05 * ww, top + 0.6 * hh], [x0 + 0.03 * ww, top + 0.9 * hh]), S([x0 + 0.04 * ww, top + 0.38 * hh], [x0 + 0.1 * ww, top + 0.58 * hh], [x0 + 0.075 * ww, top + 0.78 * hh]), S([x1 - 0.012 * ww, top + 0.36 * hh], [x1 - 0.05 * ww, top + 0.6 * hh], [x1 - 0.03 * ww, top + 0.9 * hh]), S([x1 - 0.04 * ww, top + 0.38 * hh], [x1 - 0.1 * ww, top + 0.58 * hh], [x1 - 0.075 * ww, top + 0.78 * hh]), fade(L([x0 + 0.03 * ww, top + 0.63 * hh], [x0 + 0.1 * ww, top + 0.6 * hh]), 0.7), fade(L([x1 - 0.03 * ww, top + 0.63 * hh], [x1 - 0.1 * ww, top + 0.6 * hh]), 0.7)], i * 7 + 3, 0.003 * F), [x0 + G.g.lw, x1 - G.g.lw], top + 0.36 * hh, top + 0.9 * hh);
      if (k === 'C') return { parts: slips([L([x0 + 0.04 * ww, top + 0.025 * hh], [x1 - 0.04 * ww, top + 0.025 * hh]), L([x0 + 0.04 * ww, top + 0.065 * hh], [x1 - 0.04 * ww, top + 0.065 * hh]), L([xm, top + 0.065 * hh], [xm, top + 0.12 * hh]), ell(xm, top + 0.135 * hh, 0.006 * F, 0.008 * F, 8)], i * 7 + 4, 0.003 * F), hull: [[[x0 + 0.04 * ww, top + 0.025 * hh], [x1 - 0.04 * ww, top + 0.025 * hh], [x1 - 0.04 * ww, top + 0.065 * hh], [x0 + 0.04 * ww, top + 0.065 * hh]], ell(xm, top + 0.135 * hh, 0.006 * F, 0.008 * F, 8).pts] };
      return [];
    },
    deco: (G, i, k) => {
      const F = G.F, xp = G.wins[i] - G.pil / 2, y = G.lampY + 0.13 * F;
      if (k === 'A') return slips([...rect(xp - 0.017 * F, y, 0.034 * F, 0.044 * F), ...rect(xp - 0.012 * F, y + 0.005 * F, 0.024 * F, 0.034 * F).map(c => fade(c, 0.5)), L([xp, y], [xp - 0.01 * F, y - 0.02 * F]), L([xp, y], [xp + 0.01 * F, y - 0.02 * F]), L([xp - 0.012 * F, y + 0.07 * F], [xp + 0.012 * F, y + 0.07 * F]), S([xp, y + 0.07 * F], [xp + 0.01 * F, y + 0.082 * F], [xp + 0.02 * F, y + 0.074 * F])], i * 5 + 1, 0.002 * F);
      if (k === 'B') return slips([ell(xp, y + 0.03 * F, 0.016 * F, 0.027 * F, 16), fade(ell(xp, y + 0.03 * F, 0.011 * F, 0.021 * F, 14), 0.5), L([xp, y - 0.001 * F], [xp, y - 0.016 * F]), ell(xp, y - 0.019 * F, 0.003 * F, 0.003 * F, 6), fade(L([xp - 0.006 * F, y + 0.015 * F], [xp - 0.002 * F, y + 0.008 * F]), 0.7)], i * 5 + 2, 0.002 * F);
      if (k === 'C') return slips([...rect(xp - 0.008 * F, y, 0.016 * F, 0.09 * F), ...[0, 1, 2].map(j => fade(L([xp - 0.004 * F, y + 0.016 * F + j * 0.024 * F], [xp + 0.004 * F, y + 0.016 * F + j * 0.024 * F]), 0.8)), ell(xp, y + 0.083 * F, 0.002 * F, 0.002 * F, 4)], i * 5 + 3, 0.002 * F);
      return slips([...rect(xp - 0.016 * F, y + 0.016 * F, 0.032 * F, 0.024 * F), L([xp, y + 0.016 * F], [xp, y - 0.012 * F]), ell(xp, y + 0.024 * F, 0.003 * F, 0.003 * F, 4), fade(L([xp - 0.01 * F, y + 0.03 * F], [xp + 0.01 * F, y + 0.03 * F]), 0.6)], i * 5 + 4, 0.002 * F);
    },
    sill: (G, i, k) => {
      if (i % 2) return [];
      const F = G.F, x = G.wins[i] + G.ww * (i % 4 === 0 ? 0.22 : 0.76), y = G.sill + 0.001 * F, u = 0.01 * F;
      if (k === 'A') { const pot = [[x - 2 * u, y], [x - 2.2 * u, y - 2.2 * u], [x + 2.2 * u, y - 2.2 * u], [x + 2 * u, y]], lid = S([x - 1.6 * u, y - 2.2 * u], [x, y - 5 * u], [x + 1.6 * u, y - 2.2 * u]); return { parts: slips([L(...pot), lid, L([x + 2.2 * u, y - 1.7 * u], [x + 3.2 * u, y - 1.2 * u], [x + 2.6 * u, y - 0.4 * u])], i * 3 + 1, 0.002 * F), hull: [pot, lid.pts] }; }
      if (k === 'B') { const pot = [[x - u * 1.6, y], [x - u * 1.8, y - 2 * u], [x + u * 1.8, y - 2 * u], [x + u * 1.6, y]], leaves = [leaf(x, y - 3.2 * u, -150, 3 * u, 1.5 * u), leaf(x, y - 4 * u, -35, 3.2 * u, 1.5 * u), leaf(x, y - 5 * u, -95, 3 * u, 1.4 * u)]; return { parts: slips([L(...pot), L([x, y - 2 * u], [x, y - 5 * u]), ...leaves], i * 3 + 2, 0.002 * F), hull: [pot, ...leaves.map(c => c.pts)] }; }
      if (k === 'C') { const vase = [[x - u, y], [x - 1.5 * u, y - 3 * u], [x - 0.5 * u, y - 5 * u], [x + 0.5 * u, y - 5 * u], [x + 1.5 * u, y - 3 * u], [x + u, y]]; return { parts: slips([L(...vase), L([x - u, y], [x + u, y]), fade(L([x - 1.3 * u, y - 2.4 * u], [x + 1.3 * u, y - 2.4 * u]), 0.6), S([x, y - 5 * u], [x + 0.5 * u, y - 7.5 * u], [x + 1.6 * u, y - 8.4 * u])], i * 3 + 3, 0.002 * F), hull: [vase] }; }
      return { parts: slips([...rect(x - 2.4 * u, y - 3.6 * u, 4.8 * u, 3.6 * u), ...rect(x - 1.8 * u, y - 3 * u, 3 * u, 2.2 * u).map(c => fade(c, 0.55)), L([x, y - 3.6 * u], [x - 1.8 * u, y - 5.6 * u]), L([x, y - 3.6 * u], [x + 1.6 * u, y - 5.8 * u])], i * 3 + 4, 0.002 * F), hull: [[[x - 2.4 * u, y - 3.6 * u], [x + 2.4 * u, y - 3.6 * u], [x + 2.4 * u, y], [x - 2.4 * u, y]]] };
    },
    bench: (G, k) => {
      const { F, H, back, seat, front, floor, bayX, pillars, ww } = G, parts = [];
      if (k === 'A') {
        parts.push(...rowOf(G, back, 1, 0.004 * F), ...rowOf(G, seat, 0.9), ...rowOf(G, front, 0.6));
        for (const xp of pillars) parts.push(S([xp - 0.022 * F, seat], [xp - 0.025 * F, lerp(back, seat, 0.4)], [xp, lerp(back, seat, 0.3)], [xp + 0.025 * F, lerp(back, seat, 0.4)], [xp + 0.022 * F, seat]), L([xp - 0.016 * F, front], [xp - 0.013 * F, floor]), L([xp + 0.016 * F, front], [xp + 0.013 * F, floor]));
        for (const x0 of bayX) for (const f of [1 / 3, 2 / 3]) parts.push(fade(L([x0 + ww * f, back + 0.012 * H], [x0 + ww * f, seat - 0.008 * H]), 0.4));
      } else if (k === 'B') {
        parts.push(...rowOf(G, back, 1), ...rowOf(G, seat, 1));
        for (const xp of pillars) parts.push(L([xp, back], [xp, seat]), L([xp - 0.014 * F, front], [xp - 0.02 * F, floor]), L([xp + 0.014 * F, front], [xp + 0.02 * F, floor]));
      } else {
        parts.push(...rowOf(G, seat, 0.9));
        for (const xp of pillars) parts.push(L([xp - 0.016 * F, front], [xp - 0.013 * F, floor]), L([xp + 0.016 * F, front], [xp + 0.013 * F, floor]));
        for (const x0 of bayX) {
          const xc = x0 + ww / 2, hw = 0.15 * F, bt = back + 0.006 * F, mid = lerp(bt, seat, 0.5);
          parts.push({ pts: catmull([[xc - hw, seat - 0.004 * F], [xc - hw - 0.006 * F, mid], [xc - hw * 0.86, bt + 0.024 * F], [xc - hw * 0.5, bt], [xc + hw * 0.5, bt], [xc + hw * 0.86, bt + 0.024 * F], [xc + hw + 0.006 * F, mid], [xc + hw, seat - 0.004 * F]]) }, S([xc - hw - 0.02 * F, seat], [xc, seat + 0.006 * F], [xc + hw + 0.02 * F, seat]));
        }
      }
      return parts;
    },
    rack: (G, k) => {
      const { F, W, H, cor, wins, ww, pil } = G, parts = [], y1 = cor + 0.02 * H;
      if (k === 'A') return [];
      if (k === 'B') {
        parts.push(L([-20, y1], [W + 20, y1]));
        for (const x0 of wins) { const xp = x0 - pil / 2; parts.push(L([xp, cor], [xp, y1 + 0.014 * H]), L([xp + ww * 0.5 + pil / 2, cor], [xp + ww * 0.5 + pil / 2, y1 + 0.014 * H])); }
        return parts;
      }
      parts.push(L([-20, y1], [W + 20, y1]));
      for (const x0 of wins) for (const f of [0.5]) { const x = x0 + ww * f, len = 0.034 * F; parts.push(L([x, y1], [x, y1 + len]), ell(x, y1 + len + 0.016 * F, 0.008 * F, 0.018 * F, 10)); }
      return parts;
    },
    ceil: (G, k) => {
      const pil = G.wins.map(x0 => x0 - G.pil / 2);
      if (k === 'A') return [...rowOf(G, G.cor, 1)];
      if (k === 'B') return [...rowOf(G, G.cor, 1), ...pil.map(xp => L([xp, G.cor], [xp - 0.012 * G.F, G.cor + 0.034 * G.F]))];
      return [...rowOf(G, G.cor, 0.9)];
    },
    floor: (G, k) => (k === 'A' ? rowOf(G, G.floor, 0.9) : k === 'B' ? [...rowOf(G, G.floor, 0.9), ] : rowOf(G, G.floor + 0.006 * G.H, 0.9)),
  };
  const PIECE_Z = { win: 44.6, lamp: 38, curtain: 42, deco: 36, sill: 36, bench: 40, rack: 44, ceil: 45, floor: 45 };
  const PHONE_SLOTS = new Set(['win', 'curtain', 'bench', 'floor', 'ceil']);
  const LAMP_RAYS = { A: [0, 0.02, 0.03], B: [0.02, 0.03, 0.044], C: [0, 0.016, 0.028], D: [0.03, 0.016, 0.034] };

  function kindsFor(era) {
    const base = era === 'D' ? 'C' : era;
    return Object.fromEntries(SLOTS.map(sl => [sl, era === 'D' && ['win', 'lamp', 'deco', 'sill'].includes(sl) ? 'D' : base]));
  }

  function buildWagon(s, entry, tArr, firstLand, kinds0) {
    const g = s.g, G = wagonG(g), F = G.F, order = makeRoute(s.seed, firstLand), layers = landJourney(G, order), dur = 24;
    const st = {
      G, layers, order, ready: tArr + dur, ph: 0, speed: entry.handover?.scrollSpeed === 0 ? 0 : 1, drive: null, seg: 0, cycle: 0, queue: [], nextAt: Infinity, busyUntil: 0, snowI: firstLand === 'halt' ? 1 : 0,
      kinds: { ...kinds0 }, els: {}, stopped: new Set(), stopFrom: null, win: G.wins.map(() => ({ from: WIN_Q[kinds0.win](G), to: WIN_Q[kinds0.win](G), t0: -1e9, dur: 8 })), rampFromRest: entry.handover?.scrollSpeed === 0, tArr,
    };
    s.wag = st;
    const rMax = Math.hypot(G.W / 2 / 1.7, Math.max(G.hor, G.H - G.hor)) + 0.03 * F;
    const grow = t => { const u = clamp01((t - tArr) / dur); return { u, rho: rMax * Math.pow(u, 1.1), ax: 1.7 + 3.6 * Math.pow(1 - u, 4) }; };
    const sway = t => [0.0012 * F * Math.sin(t * 0.9), 0.0007 * F * Math.sin(t * 1.7) + 0.0006 * F * Math.max(0, Math.sin(t * 4.4)) ** 8];
    const dist = (x, y, ax) => Math.hypot((x - G.cx) / ax, y - G.hor);
    st.sway = sway;
    const qNow = (i, t) => {
      const w = st.win[i], u = clamp01((t - w.t0) / w.dur);
      if (u >= 1) return w.to;
      const e = ease(u);
      return Object.fromEntries(Object.keys(w.to).map(k => [k, lerp(w.from[k], w.to[k], e)]));
    };
    st.qNow = qNow;
    st.polyOf = (i, t = s.t) => winPoly(G.wins[i], G.wins[i] + G.ww, G.top, G.sill, qNow(i, t));
    const windows = ctx => { for (const i of G.bays) { const pl = st.polyOf(i); pl.forEach(([x, y], j) => (j ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.closePath(); } };
    st.windowsPath = windows;
    const clipPath = ctx => {
      const q = grow(s.t);
      if (q.u < 1) { ctx.ellipse(G.cx, G.hor, Math.max(0.5, q.rho * q.ax), Math.max(0.5, q.rho), 0, 0, TAU); ctx.clip(); ctx.beginPath(); }
      windows(ctx);
    };
    st.landClip = clipPath;
    LAYERS.forEach((Ly, i) => s.add({ type: 'land', keep: true, z: Ly.z, born: tArr, clipPath: ctx => st.landClip(ctx), frame() { const parts = [], hull = []; layers[i].draw(st.ph, parts, hull, s.t); return { parts, hull, x: 0, y: 0, k: 1, tone: Ly.tone }; } }));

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
    const rays = (kind, t, idx) => {
      const [dy, r0, r1] = LAMP_RAYS[kind].map(v => v * F), out = [];
      idx.forEach((i, n) => {
        const xp = G.wins[i] - G.pil / 2, f = 0.5 + 0.5 * Math.sin(t * (1.1 + 0.13 * i) + i);
        for (let j = 0; j < 3; j++) { const a = -PI / 2 + (j - 1) * 0.9, y = G.lampY + dy; out.push({ pts: [[xp + Math.cos(a) * r0, y + Math.sin(a) * r0], [xp + Math.cos(a) * r1, y + Math.sin(a) * r1]], a: 0.25 + 0.3 * f }); }
      });
      return out;
    };
    const uncovered = (q, hull) => hull && hull.every(poly => poly.every(([x, y]) => dist(x, y, q.ax) < q.rho)) ? hull : null;
    const piece = (slot, kind, parts, hull, opening, born, trace, idx) => ({
      type: 'wp-' + slot, keep: true, slot, kind, idx, z: PIECE_Z[slot], born, trace: opening ? 0 : trace, pens: 2,
      frame(age, tracing) {
        const t = s.t, [sx, sy] = sway(t);
        if (tracing) return { parts, hull, x: sx, y: sy, k: 1, tone: 1 };
        if (opening) { const q = grow(t); if (q.u < 1) return { parts: revealed(q, parts, sx, sy, 3), hull: uncovered(q, hull), x: sx, y: sy, k: 1, tone: 1 }; }
        return { parts: slot === 'lamp' ? [...parts, ...rays(kind, t, [idx])] : parts, hull, x: sx, y: sy, k: 1, tone: 1 };
      },
    });
    const shown = (slot, i) => (!G.p || PHONE_SLOTS.has(slot)) && (i == null || G.bays.includes(i));
    const make = (slot, i, kind, opening, born) => {
      if (!shown(slot, i)) return null;
      const raw = i == null ? PIECES[slot](G, kind) : PIECES[slot](G, i, kind), parts = Array.isArray(raw) ? raw : raw.parts;
      if (!parts.length) return null;
      const hull = Array.isArray(raw) ? null : raw.hull.map(clockwise);
      return piece(slot, kind, lens(parts), hull, opening, born, slot === 'bench' ? 12 : slot === 'ceil' || slot === 'floor' || slot === 'rack' ? 8 : slot === 'win' ? 9 : 7, i);
    };
    st.make = make;
    const put = (key, el) => { st.els[key] = el ? s.add(el) : null; };
    st.put = put;
    const opening = entry.opening !== false && !s.noteScene.reducedMotion;
    for (const slot of SLOTS) {
      if (PER_WINDOW.has(slot)) G.wins.forEach((_, i) => put(`${slot}${i}`, make(slot, i, kinds0[slot], opening, tArr)));
      else put(slot, make(slot, null, kinds0[slot], opening, tArr));
    }

    const bw = 0.012 * F, sl = 0.03 * F, gap = 2.3 * F, y1 = G.back + 0.014 * G.H, y2 = G.seat - 0.008 * G.H;
    s.add({
      type: 'light', keep: true, z: 1.9, born: tArr + dur, fadeIn: 6,
      frame() {
        const t = s.t, [sx, sy] = sway(t), base = gap - ((st.ph * 0.085 * F) % gap), bars = Array.from({ length: Math.ceil(G.W / gap) + 2 }, (_, j) => base + (j - 1) * gap), parts = [];
        const edge = (xa, xb, y, off) => { let x = xa; for (const b of bars) { const lo = b - off - bw, hi = b - off + bw; if (hi < x || lo > xb) continue; if (lo > x) parts.push({ pts: [[x, y], [lo, y]], a: 0.34 }); x = Math.max(x, hi); } if (x < xb) parts.push({ pts: [[x, y], [xb, y]], a: 0.34 }); };
        for (const x0 of G.bayX) {
          const xa = x0 + 0.28 * G.ww, xb = xa + 0.5 * G.ww;
          edge(xa, xb, y1, 0);
          if (G.p) continue;
          edge(xa - sl, xb - sl, y2, sl);
          for (const x of [xa, xb]) if (bars.every(b => Math.abs(b - x) > bw)) parts.push({ pts: [[x, y1], [x - sl, y2]], a: 0.34 });
        }
        return { parts, x: sx, y: sy, k: 1, tone: 1 };
      },
    });
    const fr = mulberry(41), flakes = Array.from({ length: G.p ? 18 : 80 }, () => ({ x: fr() * (G.W + 60), y: fr() * G.hh, vx: rr(fr, 0.02, 0.05) * F, vy: rr(fr, 0.01, 0.025) * F, l: rr(fr, 2, 4) }));
    s.add({
      type: 'snow', keep: true, z: 44.8, born: tArr + dur, clipPath: ctx => st.landClip(ctx),
      frame() {
        const t = s.t, I = st.snowI, parts = [];
        for (let i = 0; i < flakes.length * I; i++) { const f = flakes[i], x = G.W + 30 - ((f.x + t * f.vx) % (G.W + 60)), y = G.top + ((f.y + t * f.vy) % G.hh); parts.push({ pts: [[x, y], [x - f.l, y + f.l * 0.5]] }); }
        return { parts, x: 0, y: 0, k: 1, tone: 0.9 };
      },
    });
    return st;
  }

  function swapSlot(s, slot, to) {
    const st = s.wag, G = st.G, now = s.t;
    st.kinds[slot] = to;
    if (!PER_WINDOW.has(slot)) {
      const old = st.els[slot];
      if (old) s.retire(old, now, 5, 'untrace');
      if (slot === 'bench') for (const e of s.els) if (e.type === 'thing') s.retire(e, now + s.rand() * 3, 4, 'untrace');
      st.put(slot, st.make(slot, null, to, false, now + (old ? 3.5 : 1)));
      return;
    }
    const vis = G.bays.filter(i => G.wins[i] + G.ww > 0 && G.wins[i] < G.W);
    const centre = slot === 'lamp' || slot === 'deco' ? i => G.wins[i] - G.pil / 2 : i => G.wins[i] + G.ww / 2;
    const rank = vis.slice().sort((a, b) => Math.abs(centre(a) - G.cx) - Math.abs(centre(b) - G.cx));
    G.wins.forEach((_, i) => {
      const r = rank.indexOf(i), d = r < 0 ? 0 : 0.9 * r, key = `${slot}${i}`, old = st.els[key];
      if (old) s.retire(old, now + d, r < 0 ? 0.01 : 5, 'untrace');
      const born = r < 0 ? now : now + d + (old ? 3.5 : 1);
      if (slot === 'win') { const w = st.win[i]; st.win[i] = { from: w.to, to: WIN_Q[to](G), t0: r < 0 ? -1e9 : now + d, dur: 9 }; }
      st.put(key, st.make(slot, i, to, false, born));
    });
  }

  function wantedKinds(era) { return kindsFor(era); }

  function update(s, dt, { drifting }) {
    const st = s.wag, age = s.noteScene.age, G = st.G;
    const ramp = st.rampFromRest ? ease(clamp01(age / CRUISE_RAMP)) : 1;
    const k0 = segAt(st.ph);
    for (let k = Math.max(0, k0 - 1); k <= k0 + 1; k++) {
      const pc = st.layers[2].bigPhase(k);
      if (pc != null && !st.stopped.has(k) && st.ph >= pc - 4.8) { st.stopped.add(k); st.stopFrom = s.t; }
    }
    let crawl = 1;
    if (st.stopFrom != null) {
      const tau = s.t - st.stopFrom;
      crawl = tau < 8 ? 1 - 0.9 * ease(tau / 8) : tau < 17 ? 0.1 : tau < 25 ? 0.1 + 0.9 * ease((tau - 17) / 8) : 1;
      if (tau >= 25) st.stopFrom = null;
    }
    st.speed = st.drive ?? ramp * crawl;
    st.ph += dt * st.speed;
    const mid = st.layers[1].landAt(st.ph, G.W / 2);
    st.snowI = lerp(st.snowI, mid === 'halt' && st.layers[2].landAt(st.ph, G.W / 2) === 'halt' ? 1 : 0, Math.min(1, dt * 0.25));
    if (!drifting) return;
    const k = segAt(st.ph);
    if (k !== st.seg) {
      st.seg = k;
      const want = wantedKinds(ERA[st.order(k)]), rot = ORDERS[st.cycle++ % 3], shop = sl => st.kinds[sl] === 'D' || want[sl] === 'D';
      const diff = SLOTS.filter(sl => st.kinds[sl] !== want[sl]).sort((x, y) => shop(y) - shop(x) || rot.indexOf(x) - rot.indexOf(y));
      st.queue = diff.slice(0, diff.some(shop) ? 4 : 3).map(sl => [sl, want[sl]]);
      st.nextAt = Math.max(s.t + 3, st.busyUntil);
    }
    if (st.queue.length && s.t >= st.nextAt) {
      const [slot, to] = st.queue.shift();
      swapSlot(s, slot, to);
      st.nextAt = s.t + 4;
      st.busyUntil = s.t + 11;
    }
  }

  function spawnThing(s) {
    const st = s.wag, G = st.G, r = s.rand;
    if (s.t < st.ready) return null;
    const used = s.els.filter(e => e.type === 'thing').map(e => e.at), free = G.slots.filter(x => used.every(u => Math.abs(u - x) > 0.2 * G.F));
    if (!free.length) return null;
    const x = pick(r, free), set = THING_SETS[{ A: 0, B: 1, C: 2, D: 2 }[st.kinds.bench]], t = pick(r, set), k = 0.0105 * G.F * rr(r, 0.9, 1.1);
    const steam = t.steam;
    return {
      type: 'thing', keep: true, at: x, z: 1.5, trace: rr(r, 5, 8), pens: 1, life: rr(r, 45, 90), endDur: 6, endMode: 'untrace',
      frame(age, tracing) {
        const [sx, sy] = st.sway(s.t), parts = !steam || tracing ? t.parts : [...t.parts, ...[0, 1].map(j => fade({ pts: catmull(Array.from({ length: 5 }, (_, q) => [steam[0] + 0.25 * Math.sin(s.t * 0.9 - q * 0.9 + j * 2) + (j - 0.5) * 0.3, steam[1] - q * 0.7])) }, 0.55 - j * 0.15))];
        return { parts, hull: t.hull, x: x + sx, y: G.seat + sy, k, dir: 1 };
      },
    };
  }
  const wagonTheme = first => ({ id: 'wagon', name: 'Inside the train', events: { thing: { first, every: [12, 24], max: g => (g.portrait ? 0 : 3), spawn: spawnThing } } });

  function open(s, entry) {
    const land = LAND_IDS.includes(entry.handover?.landscape) ? entry.handover.landscape : LAND_IDS.includes(entry.stage) ? entry.stage : 'halt';
    const variant = Object.hasOwn(VARIANT_ERA, entry.variant) ? entry.variant : 'wooden', kinds0 = kindsFor(VARIANT_ERA[variant]);
    const opening = entry.opening !== false && !s.noteScene.reducedMotion;
    buildWagon(s, entry, opening ? 0.5 : -30, land, kinds0);
    s.noteScene.variant = variant; s.noteScene.stage = land;
    return wagonTheme(opening ? 27 : 2);
  }

  function state(s) {
    const st = s.wag, G = st.G, ph = st.ph, near = st.layers[2].landAt(ph, G.W / 2), mid = st.layers[1].landAt(ph, G.W / 2), now = s.t;
    const ready = now >= st.ready, calm = ready && st.queue.length === 0 && now > st.busyUntil;
    const tags = ['interior', 'window', 'travel'];
    if (near === 'shop' || mid === 'shop') tags.push('televisions');
    return { variant: { A: 'wooden', B: 'arched', C: 'panorama', D: 'panorama' }[st.kinds.bench], stage: mid, tags, calm, ready, handover: { scrollSpeed: -st.layers[1].v * st.speed, phase: s.t, landscape: mid } };
  }

  NoteScenes.registerScene({
    id: 'wagon', variants: ['wooden', 'arched', 'panorama'], stages: LAND_IDS.slice(),
    fixedPoints: ['row of windows under the ceiling line', 'bench along the wall below them', 'passing land right to left'],
    life: 'Lamps glow, the carriage sways, light bars cross the seats, things appear on and leave the bench while the land passes the windows.',
    settle: 40, open, update, state,
    exits: s => ['T3', ...(state(s).ready ? ['T5'] : [])],
  });

  const T5_DUR = 50, T5_SLOW = [1, 44], T5_FRONT = [5, 19], T5_GROW = [19, 46];

  function speedCurve(t) { return 1 - 0.95 * ease(clamp01((t - T5_SLOW[0]) / (T5_SLOW[1] - T5_SLOW[0]))); }

  function hullCover(scene, e) {
    const now = scene.t;
    if (now < e.born) return null;
    const age = now - e.born, end = scene.endAt(e);
    let progress = e.trace ? clamp01(age / e.trace) : 1, vis = e.fadeIn ? clamp01(age / e.fadeIn) : 1;
    if (now > end) { const q = clamp01((now - end) / (e.endDur || 1e-6)); if (e.endMode === 'untrace') progress = Math.min(progress, 1 - q); else vis *= 1 - q; }
    if (vis <= 0.003 || progress <= 0) return null;
    const f = e.frame(age, progress < 1);
    return f?.hull ? { f, alpha: vis * (progress < 1 ? ease(progress) : 1) } : null;
  }

  function windPoly(ctx, pts, sign) {
    let area = 0;
    for (let i = 0; i < pts.length; i++) { const [ax, ay] = pts[i], [bx, by] = pts[(i + 1) % pts.length]; area += ax * by - bx * ay; }
    polyPath(ctx, Math.sign(area) === sign ? pts : pts.slice().reverse());
  }
  function polyPath(ctx, pts) { pts.forEach(([x, y], j) => (j ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.closePath(); }

  NoteScenes.registerTransition({
    id: 'T5',
    accepts: (a, b) => a.id === 'wagon' && a.ready === true && b.id !== 'wagon' && b.tags.includes('outdoor'),
    create({ from, to, reducedMotion, helpers: H }) {
      const st = from.wag, G = st.G, g = from.g, W = g.W, Hh = g.H;
      if (reducedMotion) return { duration: 0.5, render(ctx) { H.paint(from, ctx); } };
      const ic = G.n, soft = 0.14 * G.F, winL = G.wins[ic], winR = winL + G.ww;
      const isLand = e => e.type === 'land' || e.type === 'snow';
      from.inkSoft = false; to.inkSoft = false;
      const startSpeed = st.speed;
      st.drive = startSpeed;
      let elapsed = 0;
      const apShape = (x0, x1, top, sill, q) => {
        const pts = [], push = (cx, cy, rx, ry, a0, a1) => { for (let i = 0; i <= 14; i++) { const a = a0 + ((a1 - a0) * i) / 14; pts.push([cx + Math.cos(a) * rx, cy + Math.sin(a) * ry]); } };
        push(x1 - q.trx, top + q.try, q.trx, q.try, -PI / 2, 0); push(x1 - q.brx, sill - q.bry, q.brx, q.bry, 0, PI / 2);
        push(x0 + q.brx, sill - q.bry, q.brx, q.bry, PI / 2, PI); push(x0 + q.trx, top + q.try, q.trx, q.try, PI, PI * 1.5);
        return pts;
      };
      const ap = { xy: [], inner: [] }, M = 0.35 * G.F, Rend = 0.3 * G.F;
      const aperture = t => {
        const q0 = st.qNow(ic, from.t), u = ease(clamp01((t - T5_GROW[0]) / (T5_GROW[1] - T5_GROW[0])));
        const x0 = lerp(winL, -M, u), x1 = lerp(winR, W + M, u), top = lerp(G.top, -M, u), sill = lerp(G.sill, Hh + M, u);
        const q = Object.fromEntries(Object.keys(q0).map(k => [k, lerp(q0[k], Rend, u)]));
        ap.xy = apShape(x0, x1, top, sill, q);
        ap.inner = apShape(x0 + 3, x1 - 3, top + 3, sill - 3, q);
        return ap;
      };
      const frontAt = t => {
        const a = winR + soft + 20, b = winL - 1.3 * soft, u = ease(clamp01((t - T5_FRONT[0]) / (T5_FRONT[1] - T5_FRONT[0])));
        const xs = lerp(a, b, u), left = Math.min(...ap.xy.map(p => p[0]));
        return t >= T5_FRONT[1] ? Math.min(xs, left - 1.3 * soft) : xs;
      };
      const clipA = c => polyPath(c, ap.xy);
      const outsideAperture = (c, gg) => H.outside(c, gg, cc => polyPath(cc, ap.inner));
      for (const e of from.els) if (e.slot && e.idx === ic && (e.slot === 'curtain' || e.slot === 'sill')) from.retire(e, from.t + T5_GROW[0] - 7, 6, 'untrace');
      for (const e of from.els) if (isLand(e)) e.clipPath = ctx => { if (elapsed < T5_GROW[0]) st.landClip(ctx); else { st.windowsPath(ctx); clipA(ctx); } };
      const subset = (scene, keep) => { const all = scene.els; scene.els = all.filter(keep); try { scene.render(); } finally { scene.els = all; } };
      function eraseInteriorHulls(ctx, t) {
        ctx.save();
        if (t >= T5_GROW[0]) { ctx.beginPath(); outsideAperture(ctx, g); ctx.clip('evenodd'); }
        ctx.globalCompositeOperation = 'destination-out';
        for (const e of from.els) {
          const cover = isLand(e) ? null : hullCover(from, e);
          if (!cover) continue;
          const map = H.mapper(cover.f);
          ctx.fillStyle = `rgba(0,0,0,${cover.alpha})`; ctx.beginPath();
          for (const poly of cover.f.hull) windPoly(ctx, poly.map(([x, y]) => map(x, y)), 1);
          for (const poly of cover.f.holes ?? []) windPoly(ctx, poly.map(([x, y]) => map(x, y)), -1);
          ctx.fill();
        }
        ctx.restore();
      }
      function frontRamp(c, xe) {
        const gr = c.createLinearGradient(xe, 0, xe + soft, 0);
        gr.addColorStop(0, 'rgba(0,0,0,0)'); gr.addColorStop(1, 'rgba(0,0,0,1)');
        return gr;
      }
      return {
        duration: T5_DUR,
        update(dt) { elapsed += dt; st.drive = startSpeed * speedCurve(elapsed); aperture(elapsed); },
        render(ctx, p, t) {
          aperture(t);
          const xe = frontAt(t), coast = xe < W;
          subset(from, isLand);
          if (coast) {
            const fc = from.ctx;
            fc.save(); fc.beginPath(); clipA(fc); fc.clip(); fc.globalCompositeOperation = 'destination-out';
            fc.fillStyle = '#000'; fc.fillRect(xe + soft, 0, W - xe - soft + 2, Hh);
            fc.fillStyle = frontRamp(fc, xe); fc.fillRect(xe, 0, soft, Hh);
            fc.restore();
          }
          ctx.drawImage(from.canvas, 0, 0, W, Hh);
          if (coast) {
            to.render();
            const tc = to.ctx;
            tc.save();
            if (xe > 0) tc.clearRect(0, 0, xe, Hh);
            tc.beginPath(); tc.rect(xe, 0, soft, Hh); tc.clip(); tc.globalCompositeOperation = 'destination-in';
            tc.fillStyle = frontRamp(tc, xe); tc.fillRect(xe, 0, soft, Hh);
            tc.restore();
            ctx.save(); ctx.beginPath(); clipA(ctx); ctx.clip(); ctx.drawImage(to.canvas, 0, 0, W, Hh); ctx.restore();
          }
          eraseInteriorHulls(ctx, t);
          if (t < T5_GROW[0]) H.paint(from, ctx, { filter: e => !isLand(e) });
          else H.paint(from, ctx, { filter: e => !isLand(e), clip: outsideAperture, rule: 'evenodd' });
          const grow = clamp01((t - T5_GROW[0] - 0.8) / 1.2);
          if (grow > 0 && p < 0.97) {
            ctx.save(); ctx.lineWidth = g.lw * 1.2; ctx.lineJoin = 'round'; ctx.strokeStyle = `rgba(${INK},${ALPHA * grow})`; ctx.beginPath(); polyPath(ctx, ap.xy); ctx.stroke(); ctx.restore();
          }
          ctx.save(); ctx.globalCompositeOperation = 'destination-out'; ctx.globalAlpha = 0.62; ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.drawImage(to.mask, 0, 0); ctx.restore();
        },
        finish() { to.inkSoft = true; },
      };
    },
  });
})();
