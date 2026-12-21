// G2 corner path: each polygon vertex gets a cubic (P0, V, V, P3) whose ends sit on the two edges,
// so curvature is zero where it meets a straight edge (curvature-continuous joins).
export function smooth(poly, ext) {
  const n = poly.length,
    f = (p) => `${p[0].toFixed(2)} ${p[1].toFixed(2)}`;
  const toward = (a, b, d) => {
    const dx = b[0] - a[0],
      dy = b[1] - a[1],
      L = Math.hypot(dx, dy);
    return [a[0] + (dx / L) * d, a[1] + (dy / L) * d];
  };
  let d = "";
  for (let i = 0; i < n; i++) {
    const V = poly[i],
      prev = poly[(i + n - 1) % n],
      next = poly[(i + 1) % n];
    const [ein, eout] = Array.isArray(ext[i]) ? ext[i] : [ext[i], ext[i]];
    if (!ein && !eout) {
      d += (i ? "L" : "M") + f(V);
      continue;
    }
    const P0 = toward(V, prev, ein),
      P3 = toward(V, next, eout);
    d += (i ? "L" : "M") + f(P0) + "C" + f(V) + " " + f(V) + " " + f(P3);
  }
  return d + "Z";
}
// Shield + slit for a box: cx centre, top, w, h; slit params as fractions.
export function shield({
  cx = 512,
  top,
  w,
  h,
  apex = 0.07,
  shoulderY = 0.115,
  lowY = 0.56,
  eA = 0.2,
  eS = [0.13, 0.12],
  eL = [0.2, 0.5],
  eB = 0.2,
}) {
  const x0 = cx - w / 2,
    x1 = cx + w / 2,
    y = (t) => top + t * h,
    W = w;
  // apex vertex sits above the box so the rounded apex touches `top`
  const A = [cx, y(-apex * 0.35)],
    S = [x1, y(shoulderY)],
    L = [x1, y(lowY)],
    B = [cx, y(1.035)];
  const S2 = [x0, y(shoulderY)],
    L2 = [x0, y(lowY)];
  // extents are fractions of the width; [in, out] pairs flip on the mirrored (left) side
  const k = (v) => (Array.isArray(v) ? v.map((x) => x * W) : v * W);
  const mirror = (v) => (Array.isArray(v) ? [...k(v)].reverse() : k(v));
  return smooth([A, S, L, B, L2, S2], [k(eA), k(eS), k(eL), k(eB), mirror(eL), mirror(eS)]);
}
export function slit({ right, left, top, bottom, lean = 0.16, r }) {
  // quad: sharp right (hinge on the axis), rounded left corners; ends slant like the door in perspective
  const dy = (bottom - top) * lean;
  return smooth(
    [
      [right, top],
      [right, bottom],
      [left, bottom - dy],
      [left, top + dy],
    ],
    [0, 0, [r * 0.8, r], [r, r * 0.8]],
  );
}
