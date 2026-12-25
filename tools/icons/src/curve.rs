//! Corners without a kink.
//!
//! A plain rounded corner glues a quarter of a circle to a straight line. Where they meet,
//! the bend jumps from nothing to all of it, and light that runs along the edge shows the
//! spot. Here the bend itself is what is drawn: it grows from zero, stays for a while and
//! fades out again. The shape follows from adding it up.

use std::fmt::Write;

/// How much of a corner is spent on growing, and again on fading.
const EASE: f64 = 0.42;
/// The same for the end of a pill, which should still look round.
const CAP: f64 = 0.2;
/// Pieces per corner. More would not be visible at any size.
const PIECES: usize = 8;

/// How strongly the corner bends after the part `t` of its length, from 0 to 1.
fn bend(t: f64, ease: f64) -> f64 {
    let k = (t.min(1.0 - t) / ease).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

struct Corner {
    /// Place and direction after each piece. It starts at zero and heads along x.
    nodes: Vec<(f64, f64, f64)>,
    /// The length of one piece.
    piece: f64,
    /// From the start of the bend to where the corner would be without it.
    reach: f64,
}

/// A corner that turns by `turn`, with a radius of one where it is tightest.
fn corner(turn: f64, ease: f64) -> Corner {
    const STEPS: usize = 64;
    let length = turn / (1.0 - ease);
    let h = length / (PIECES * STEPS) as f64;
    let (mut x, mut y, mut a) = (0.0, 0.0, 0.0);
    let mut nodes = vec![(x, y, a)];
    for i in 0..PIECES {
        for j in 0..STEPS {
            let t = ((i * STEPS + j) as f64 + 0.5) / (PIECES * STEPS) as f64;
            let next = a + bend(t, ease) * h;
            let (sin, cos) = f64::midpoint(a, next).sin_cos();
            x += cos * h;
            y += sin * h;
            a = next;
        }
        nodes.push((x, y, a));
    }
    Corner {
        nodes,
        piece: length / PIECES as f64,
        reach: x - y / turn.tan(),
    }
}

impl Corner {
    /// Draws the corner from `(x, y)` on, heading along `(ux, uy)`, to the right or, with a
    /// negative `side`, to the left.
    fn draw(&self, d: &mut String, (x, y): (f64, f64), (ux, uy): (f64, f64), r: f64, side: f64) {
        let place = |a: f64, b: f64| {
            let (a, b) = (a * r, b * r * side);
            (x + ux * a - uy * b, y + uy * a + ux * b)
        };
        let letter = if d.is_empty() { 'M' } else { 'L' };
        let _ = write!(d, "{letter}{x:.3} {y:.3}");
        if r < 0.01 {
            return;
        }
        for w in self.nodes.windows(2) {
            let ((ax, ay, a), (bx, by, b)) = (w[0], w[1]);
            // The handles that follow an arc of this bend.
            let k = 4.0 / 3.0 * ((b - a) / 4.0).tan() / (b - a) * self.piece;
            let p = place(ax + a.cos() * k, ay + a.sin() * k);
            let q = place(bx - b.cos() * k, by - b.sin() * k);
            let e = place(bx, by);
            let _ = write!(
                d,
                "C{:.3} {:.3} {:.3} {:.3} {:.3} {:.3}",
                p.0, p.1, q.0, q.1, e.0, e.1
            );
        }
    }
}

/// A closed shape with straight sides and the given corners: `(x, y, radius)`. A radius that
/// doesn't fit is made smaller.
pub fn smooth(points: &[(f32, f32, f32)]) -> String {
    let n = points.len();
    let at = |i: usize| {
        let p = points[i % n];
        (f64::from(p.0), f64::from(p.1))
    };
    let mut d = String::new();
    for (i, corner_at) in points.iter().enumerate() {
        let to = |a: (f64, f64), b: (f64, f64)| {
            let (x, y) = (b.0 - a.0, b.1 - a.1);
            let l = x.hypot(y);
            (x / l, y / l, l)
        };
        let (x, y) = at(i);
        let (ux, uy, l) = to(at(i + n - 1), (x, y));
        let (vx, vy, m) = to((x, y), at(i + 1));
        let turn = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        let c = corner(turn.abs(), EASE);
        let r = f64::from(corner_at.2).min(l.min(m) / 2.0 / c.reach);
        let start = (x - ux * c.reach * r, y - uy * c.reach * r);
        c.draw(&mut d, start, (ux, uy), r, turn.signum());
    }
    d + "Z"
}

pub fn rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> String {
    smooth(&[(x, y, r), (x + w, y, r), (x + w, y + h, r), (x, y + h, r)])
}

/// A bar with round ends, lying or standing.
pub fn pill(x: f32, y: f32, w: f32, h: f32) -> String {
    let [x, y, w, h] = [x, y, w, h].map(f64::from);
    let c = corner(std::f64::consts::PI, CAP);
    let widest = c.nodes.iter().map(|n| n.0).fold(0.0, f64::max);
    let across = c.nodes[PIECES].1;
    let r = w.min(h) / across;
    let out = widest * r;
    let mut d = String::new();
    if w >= h {
        c.draw(&mut d, (x + w - out, y), (1.0, 0.0), r, 1.0);
        c.draw(&mut d, (x + out, y + h), (-1.0, 0.0), r, 1.0);
    } else {
        c.draw(&mut d, (x + w, y + h - out), (0.0, 1.0), r, 1.0);
        c.draw(&mut d, (x, y + out), (0.0, -1.0), r, 1.0);
    }
    d + "Z"
}

/// A plus with round ends, and a trace of softness where the arms meet.
pub fn plus(cx: f32, cy: f32, arm: f32, thick: f32) -> String {
    let [cx, cy, arm, t] = [cx, cy, arm, thick / 2.0].map(f64::from);
    let end = corner(std::f64::consts::PI, CAP);
    let inside = corner(std::f64::consts::FRAC_PI_2, EASE);
    let widest = end.nodes.iter().map(|n| n.0).fold(0.0, f64::max);
    let r = 2.0 * t / end.nodes[PIECES].1;
    let soft = t * 0.36;
    let mut d = String::new();
    // Up, right, down, left. Each arm starts on its near side and ends in the next corner.
    for (ux, uy) in [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)] {
        let place = |a: f64, b: f64| (cx + ux * a - uy * b, cy + uy * a + ux * b);
        end.draw(&mut d, place(arm - widest * r, -t), (ux, uy), r, 1.0);
        let from = place(t + inside.reach * soft, t);
        inside.draw(&mut d, from, (-ux, -uy), soft, -1.0);
    }
    d + "Z"
}

/// Handwriting: three loops that run out in a wave. It starts at `(x, y)` on the line, is
/// `w` wide, and the loops are `h` high.
pub fn scribble(x: f32, y: f32, w: f32, h: f32) -> String {
    use std::f64::consts::TAU;
    const LOOPS: f64 = 3.0;
    const STEPS: usize = 72;
    let [x, y, w, h] = [x, y, w, h].map(f64::from);
    let ease = |k: f64| {
        let k = k.clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    };
    // In turns. It begins on the way up and ends on the way up.
    let end = LOOPS + 1.0;
    // The wave takes more room than a loop.
    let along = |t: f64| t + 0.95 * (t - LOOPS + 0.35).max(0.0).powi(2) / 2.0;
    let point = |t: f64| {
        // The loops close while the pen goes up from the last one.
        let calm = ease((t - LOOPS + 0.62) / 0.62);
        let begin = ease(t / 0.45);
        let high = h / 2.0 * (1.0 - 0.10 * (t - 0.5).max(0.0)) * (1.0 - 0.60 * calm);
        let back = w * 0.105 * (1.0 - calm) * (0.35 + 0.65 * begin);
        let a = (t + 0.08) * TAU;
        let up = a.cos();
        let lean = up * high * 0.34;
        // The wave at the end sits a little lower than the loops.
        let low = h * 0.12 * calm;
        let on = w * along(t) / along(end);
        (on + x - back * a.sin() - lean, y + up * high + low)
    };
    let slope = |t: f64| {
        let (a, b) = (point(t - 1e-5), point(t + 1e-5));
        ((b.0 - a.0) / 2e-5, (b.1 - a.1) / 2e-5)
    };
    let step = end / STEPS as f64;
    let (sx, sy) = point(0.0);
    let mut d = format!("M{sx:.2} {sy:.2}");
    for i in 0..STEPS {
        let (a, b) = (i as f64 * step, (i + 1) as f64 * step);
        let ((px, py), (qx, qy)) = (point(a), point(b));
        let ((ux, uy), (vx, vy)) = (slope(a), slope(b));
        let k = step / 3.0;
        let _ = write!(
            d,
            "C{:.2} {:.2} {:.2} {:.2} {qx:.2} {qy:.2}",
            px + ux * k,
            py + uy * k,
            qx - vx * k,
            qy - vy * k
        );
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bend along a path, measured on its curves, times the size of the corner.
    fn bends(d: &str) -> Vec<f64> {
        let mut out = Vec::new();
        let mut at = (0.0, 0.0);
        let mut rest = d.trim_end_matches('Z');
        while let Some(kind) = rest.chars().next() {
            let end = rest[1..]
                .find(['M', 'L', 'C'])
                .map_or(rest.len(), |e| e + 1);
            let n: Vec<f64> = rest[1..end]
                .split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect();
            rest = &rest[end..];
            if kind != 'C' {
                if kind == 'L' {
                    out.push(0.0);
                }
                at = (n[0], n[1]);
                continue;
            }
            let p = [at, (n[0], n[1]), (n[2], n[3]), (n[4], n[5])];
            for i in 0..=8 {
                let (t, u) = (f64::from(i) / 8.0, 1.0 - f64::from(i) / 8.0);
                let mix = |f: fn(&(f64, f64)) -> f64| {
                    let p: Vec<f64> = p.iter().map(f).collect();
                    let first = 3.0
                        * (u * u * (p[1] - p[0])
                            + 2.0 * u * t * (p[2] - p[1])
                            + t * t * (p[3] - p[2]));
                    let second =
                        6.0 * (u * (p[2] - 2.0 * p[1] + p[0]) + t * (p[3] - 2.0 * p[2] + p[1]));
                    (first, second)
                };
                let ((dx, ddx), (dy, ddy)) = (mix(|p| p.0), mix(|p| p.1));
                out.push((dx * ddy - dy * ddx) / dx.hypot(dy).powi(3));
            }
            at = p[3];
        }
        out
    }

    #[test]
    fn corners_have_no_kink() {
        // Radius 100, so a circle would bend by 0.01, all at once.
        let b = bends(&rect(0.0, 0.0, 1000.0, 1000.0, 100.0));
        let most = b.iter().copied().fold(0.0, f64::max);
        let jump = b
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f64::max);
        assert!((0.0095..0.0110).contains(&most), "{most}");
        assert!(jump < 0.0028, "the bend jumps by {jump}");
    }

    #[test]
    fn round_ends_have_no_kink_either() {
        for d in [pill(0.0, 0.0, 300.0, 100.0), pill(0.0, 0.0, 100.0, 300.0)] {
            let b = bends(&d);
            let jump = b
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f64::max);
            // A half circle of this height bends by 0.02, all at once.
            assert!(jump < 0.0120, "the bend jumps by {jump}");
        }
    }

    #[test]
    fn shapes_stay_in_their_box() {
        let shapes = [
            (rect(0.0, 0.0, 300.0, 100.0, 500.0), 300.0),
            (pill(0.0, 0.0, 300.0, 100.0), 300.0),
            (pill(0.0, 0.0, 100.0, 300.0), 300.0),
            (plus(150.0, 150.0, 150.0, 80.0), 300.0),
        ];
        for (d, most) in shapes {
            assert!(!d.contains("NaN"), "{d}");
            for n in d.split(['M', 'L', 'C', 'Z', ' ']).filter(|n| !n.is_empty()) {
                let n = n.parse::<f64>().unwrap();
                // The handles may stick out by a hair.
                assert!((-1.5..=most + 1.5).contains(&n), "{n} in {d}");
            }
        }
    }

    #[test]
    fn the_corner_ends_where_it_should() {
        for turn in [
            0.4,
            std::f64::consts::FRAC_PI_4,
            std::f64::consts::FRAC_PI_2,
            2.3,
        ] {
            let c = corner(turn, EASE);
            let (x, y, a) = c.nodes[PIECES];
            assert!((a - turn).abs() < 1e-3, "{a} {turn}");
            // As far from the corner after the turn as before it.
            let after = (x - c.reach).hypot(y);
            assert!((after - c.reach).abs() < 2e-3, "{after} {}", c.reach);
        }
    }
}
