//! DB text-detection post-processing: probability map → oriented text boxes.
//!
//! Follows PaddleOCR's `DBPostProcess` (as in RapidOCR, Apache-2.0): threshold
//! the map, take each connected region's minimum-area rectangle, keep it if
//! the mean probability inside is high enough, then grow it by the "unclip"
//! distance `area * ratio / perimeter`. On a rectangle, pyclipper's rounded
//! offset followed by another minimum-area rectangle is exactly "grow every
//! side by that distance", so no polygon clipper is needed.

/// A box's corners in image pixels: top-left, top-right, bottom-right,
/// bottom-left as the text reads.
pub(crate) type Quad = [[f32; 2]; 4];

/// PaddleX `OCR.yaml` values for PP-OCRv6 (also oar-ocr's preset).
const THRESH: f32 = 0.3;
const BOX_THRESH: f32 = 0.6;
const UNCLIP_RATIO: f32 = 1.5;
const MAX_CANDIDATES: usize = 3000;
const MIN_SIZE: f32 = 3.0;

/// Boxes found in a `map_w` x `map_h` probability map, scaled by `scale_x` /
/// `scale_y` back to the source image and clamped to `img_w` x `img_h`.
pub(crate) fn boxes_from_map(
    pred: &[f32],
    map_w: usize,
    map_h: usize,
    (scale_x, scale_y): (f32, f32),
    (img_w, img_h): (f32, f32),
) -> Vec<Quad> {
    let mut boxes = Vec::new();
    for points in region_edges(pred, map_w, map_h)
        .into_iter()
        .take(MAX_CANDIDATES)
    {
        let Some(rect) = min_area_rect(&points) else {
            continue;
        };
        if rect.short_side() < MIN_SIZE
            || mean_inside(pred, map_w, map_h, &rect.quad()) < BOX_THRESH
        {
            continue;
        }
        let grown = rect.grow(rect.area() * UNCLIP_RATIO / rect.perimeter());
        if grown.short_side() < MIN_SIZE + 2.0 {
            continue;
        }
        boxes.push(grown.quad().map(|[x, y]| {
            [
                (x * scale_x).clamp(0.0, img_w),
                (y * scale_y).clamp(0.0, img_h),
            ]
        }));
    }
    boxes
}

/// Edge pixels of each 8-connected region above `THRESH`, in scan order of
/// the region's first pixel. Interior pixels cannot change a convex hull.
fn region_edges(pred: &[f32], w: usize, h: usize) -> Vec<Vec<[f32; 2]>> {
    let on = |x: isize, y: isize| {
        x >= 0
            && y >= 0
            && (x as usize) < w
            && (y as usize) < h
            && pred[y as usize * w + x as usize] > THRESH
    };
    let mut seen = vec![false; w * h];
    let mut regions = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        if seen[start] || pred[start] <= THRESH {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let mut edge = Vec::new();
        while let Some(i) = stack.pop() {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            if !(on(x - 1, y) && on(x + 1, y) && on(x, y - 1) && on(x, y + 1)) {
                edge.push([x as f32, y as f32]);
            }
            for (dx, dy) in [
                (-1, -1),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ] {
                let (nx, ny) = (x + dx, y + dy);
                if on(nx, ny) {
                    let j = ny as usize * w + nx as usize;
                    if !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        regions.push(edge);
    }
    regions
}

/// A rectangle as an origin plus two perpendicular unit axes and extents.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rect {
    ux: [f32; 2],
    vx: [f32; 2],
    u: (f32, f32),
    v: (f32, f32),
}

impl Rect {
    fn area(&self) -> f32 {
        (self.u.1 - self.u.0) * (self.v.1 - self.v.0)
    }
    fn perimeter(&self) -> f32 {
        2.0 * ((self.u.1 - self.u.0) + (self.v.1 - self.v.0))
    }
    fn short_side(&self) -> f32 {
        (self.u.1 - self.u.0).min(self.v.1 - self.v.0)
    }
    fn grow(self, d: f32) -> Rect {
        Rect {
            u: (self.u.0 - d, self.u.1 + d),
            v: (self.v.0 - d, self.v.1 + d),
            ..self
        }
    }
    /// Corners ordered top-left, top-right, bottom-right, bottom-left.
    fn quad(&self) -> Quad {
        let at = |u: f32, v: f32| {
            [
                u * self.ux[0] + v * self.vx[0],
                u * self.ux[1] + v * self.vx[1],
            ]
        };
        let pts = [
            at(self.u.0, self.v.0),
            at(self.u.1, self.v.0),
            at(self.u.1, self.v.1),
            at(self.u.0, self.v.1),
        ];
        // Same corner order as PaddleOCR's get_mini_boxes: smallest x+y is
        // top-left, then walk the rectangle clockwise (y grows downwards).
        let first = (0..4)
            .min_by(|&a, &b| (pts[a][0] + pts[a][1]).total_cmp(&(pts[b][0] + pts[b][1])))
            .unwrap_or(0);
        let clockwise = cross(pts[0], pts[1], pts[2]) > 0.0;
        std::array::from_fn(|k| {
            let i = if clockwise { first + k } else { first + 4 - k };
            pts[i % 4]
        })
    }
}

fn cross(o: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Minimum-area enclosing rectangle via rotating calipers over the convex
/// hull (one of the hull's edges is always flush with the best rectangle).
pub(crate) fn min_area_rect(points: &[[f32; 2]]) -> Option<Rect> {
    let hull = convex_hull(points);
    if hull.len() < 3 {
        return None;
    }
    let mut best: Option<Rect> = None;
    for i in 0..hull.len() {
        let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if len == 0.0 {
            continue;
        }
        let ux = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        let vx = [-ux[1], ux[0]];
        let (mut u, mut v) = ((f32::MAX, f32::MIN), (f32::MAX, f32::MIN));
        for p in &hull {
            let pu = p[0] * ux[0] + p[1] * ux[1];
            let pv = p[0] * vx[0] + p[1] * vx[1];
            u = (u.0.min(pu), u.1.max(pu));
            v = (v.0.min(pv), v.1.max(pv));
        }
        let rect = Rect { ux, vx, u, v };
        if best.is_none_or(|b| rect.area() < b.area()) {
            best = Some(rect);
        }
    }
    best
}

/// Andrew's monotone chain; collinear points are dropped.
fn convex_hull(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut pts = points.to_vec();
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let mut hull: Vec<[f32; 2]> = Vec::with_capacity(pts.len() * 2);
    for pass in [false, true] {
        let start = hull.len();
        let iter: Box<dyn Iterator<Item = &[f32; 2]>> = if pass {
            Box::new(pts.iter().rev())
        } else {
            Box::new(pts.iter())
        };
        for &p in iter {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

/// Mean probability over the map pixels whose centers fall inside `quad`
/// (PaddleOCR's `box_score_fast` fills the polygon on its bounding box).
fn mean_inside(pred: &[f32], w: usize, h: usize, quad: &Quad) -> f32 {
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for [x, y] in quad {
        (x0, x1, y0, y1) = (x0.min(*x), x1.max(*x), y0.min(*y), y1.max(*y));
    }
    let xs = (x0.floor().max(0.0) as usize)..=(x1.ceil().min(w as f32 - 1.0).max(0.0) as usize);
    let ys = (y0.floor().max(0.0) as usize)..=(y1.ceil().min(h as f32 - 1.0).max(0.0) as usize);
    let (mut sum, mut n) = (0.0f32, 0u32);
    for y in ys {
        for x in xs.clone() {
            if inside(quad, [x as f32 + 0.5, y as f32 + 0.5]) {
                sum += pred[y * w + x];
                n += 1;
            }
        }
    }
    if n == 0 {
        0.0
    } else {
        sum / n as f32
    }
}

/// Point-in-convex-quad: on the same side of every edge.
fn inside(q: &Quad, p: [f32; 2]) -> bool {
    let s: Vec<f32> = (0..4).map(|i| cross(q[i], q[(i + 1) % 4], p)).collect();
    s.iter().all(|&c| c >= 0.0) || s.iter().all(|&c| c <= 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_with(w: usize, h: usize, fill: &[(usize, usize, usize, usize, f32)]) -> Vec<f32> {
        let mut m = vec![0.0; w * h];
        for &(x0, y0, x1, y1, p) in fill {
            for y in y0..y1 {
                for x in x0..x1 {
                    m[y * w + x] = p;
                }
            }
        }
        m
    }

    #[test]
    fn one_confident_block_becomes_one_unclipped_box() {
        // A 40x10 block at (10,20). Unclip distance = 400*1.5/100 = 6, but the
        // hull spans pixel centers (39x9), so d = 351*1.5/96 ≈ 5.48.
        let pred = map_with(64, 48, &[(10, 20, 50, 30, 0.9)]);
        let boxes = boxes_from_map(&pred, 64, 48, (1.0, 1.0), (64.0, 48.0));
        assert_eq!(boxes.len(), 1);
        let q = boxes[0];
        let d = 39.0 * 9.0 * 1.5 / 96.0;
        assert!((q[0][0] - (10.0 - d)).abs() < 0.01, "{q:?}");
        assert!((q[0][1] - (20.0 - d)).abs() < 0.01, "{q:?}");
        assert!((q[2][0] - (49.0 + d)).abs() < 0.01, "{q:?}");
        assert!((q[2][1] - (29.0 + d)).abs() < 0.01, "{q:?}");
        // Top-left first, then clockwise.
        assert!(q[1][0] > q[0][0] && q[3][1] > q[0][1]);
    }

    #[test]
    fn weak_and_tiny_regions_are_dropped() {
        let pred = map_with(
            64,
            48,
            &[
                (5, 5, 40, 15, 0.45),  // above THRESH, below BOX_THRESH
                (50, 40, 52, 42, 0.9), // 2x2: too small
            ],
        );
        assert!(boxes_from_map(&pred, 64, 48, (1.0, 1.0), (64.0, 48.0)).is_empty());
    }

    #[test]
    fn boxes_scale_back_and_clamp_to_the_image() {
        let pred = map_with(32, 32, &[(0, 10, 32, 20, 0.95)]);
        let boxes = boxes_from_map(&pred, 32, 32, (2.0, 2.0), (64.0, 64.0));
        assert_eq!(boxes.len(), 1);
        for [x, y] in boxes[0] {
            assert!((0.0..=64.0).contains(&x) && (0.0..=64.0).contains(&y));
        }
        assert_eq!(boxes[0][0][0], 0.0);
        assert_eq!(boxes[0][1][0], 64.0);
    }

    #[test]
    fn min_area_rect_follows_a_rotated_line() {
        // Points along a line tilted ~5.7 degrees, 2 units thick.
        let pts: Vec<[f32; 2]> = (0..100)
            .flat_map(|i| {
                let x = i as f32;
                [[x, x * 0.1], [x, x * 0.1 + 2.0]]
            })
            .collect();
        let r = min_area_rect(&pts).unwrap();
        // Axis-aligned bounds would be 99 x 11.9; the tilted rect is ~2 thick.
        assert!(r.short_side() < 2.1, "{r:?}");
        assert!(r.area() < 99.0 * 3.0);
    }
}
