//! Corners without a kink.
//!
//! An ordinary round corner glues a quarter of a circle to two straight lines. Where they meet,
//! the bend jumps from nothing to its full strength, and light that runs along the edge shows
//! it. Here the bend starts earlier and grows, like on a phone: the corner is a part of a
//! superellipse. It keeps the visual size of the circle, because it passes through the same
//! point on the diagonal.

use egui::{Vec2, vec2};

/// How much earlier than a circle the corner starts, as on Apple's devices.
const REACH: f32 = 1.528_665;
/// The power that passes through the middle of the circle for that reach.
const POWER: f32 = 3.26;

/// One corner of a rectangle. `|x / self.x|^power + |y / self.y|^power = 1`, measured from the
/// point where both sides begin to bend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub x: f32,
    pub y: f32,
    pub power: f32,
}

impl Corner {
    /// The corner that looks as large as a circle of this radius. Where there is less room it
    /// takes what is left: a pill gets long, soft ends, and a circle stays a circle.
    pub fn new(size: Vec2, radius: f32) -> Self {
        let half = size / 2.0;
        let r = radius.min(half.x).min(half.y).max(0.0);
        let (x, y) = ((r * REACH).min(half.x), (r * REACH).min(half.y));
        let free = if r > 0.0 {
            ((x + y) / r - 2.0) / (2.0 * (REACH - 1.0))
        } else {
            0.0
        };
        Self {
            x,
            y,
            power: 2.0 + (POWER - 2.0) * free.clamp(0.0, 1.0),
        }
    }

    /// A point of the corner and the direction it faces. `t` goes from 0, on the upright side,
    /// to 1, on the level one.
    pub fn at(&self, t: f32) -> (Vec2, Vec2) {
        if self.x <= 0.0 || self.y <= 0.0 {
            return (Vec2::ZERO, vec2(1.0, 1.0));
        }
        let (s, c) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
        let on = vec2(c, s).max(Vec2::ZERO);
        let on = vec2(on.x.powf(2.0 / self.power), on.y.powf(2.0 / self.power));
        let up = self.power - 1.0;
        let facing = vec2(on.x.powf(up) / self.x, on.y.powf(up) / self.y);
        (vec2(on.x * self.x, on.y * self.y), facing.normalized())
    }

    /// How far it cuts into a row that is `y` away from the level edge.
    pub fn inset(&self, y: f32) -> f32 {
        if y >= self.y {
            return 0.0;
        }
        let up = ((self.y - y.max(0.0)) / self.y).powf(self.power);
        self.x * (1.0 - (1.0 - up).max(0.0).powf(1.0 / self.power))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How strongly a line through three points bends.
    fn bend(a: Vec2, b: Vec2, c: Vec2) -> f32 {
        let (u, v, w) = (b - a, c - b, c - a);
        2.0 * (u.x * v.y - u.y * v.x).abs() / (u.length() * v.length() * w.length()).max(1e-6)
    }

    #[test]
    fn it_starts_to_bend_gently() {
        let c = Corner::new(vec2(400.0, 300.0), 22.0);
        let n = 400;
        let ring: Vec<_> = (0..=n).map(|i| c.at(i as f32 / n as f32).0).collect();
        let bends: Vec<_> = ring.windows(3).map(|w| bend(w[0], w[1], w[2])).collect();
        let most = bends.iter().copied().fold(0.0, f32::max);
        // A circle would have its full bend at once.
        assert!(bends[1] < most * 0.25, "{} of {most}", bends[1]);
        assert!(bends[bends.len() - 2] < most * 0.25);
        // It is never much tighter than the circle it stands for.
        assert!((0.9 / 22.0..1.35 / 22.0).contains(&most), "{}", 1.0 / most);
    }

    #[test]
    fn it_looks_as_large_as_the_circle() {
        for r in [6.0, 10.0, 16.0, 22.0, 40.0] {
            let c = Corner::new(vec2(500.0, 500.0), r);
            let (p, n) = c.at(0.5);
            let cut = (vec2(c.x, c.y) - p).length();
            let circle = r * (std::f32::consts::SQRT_2 - 1.0);
            assert!((cut - circle).abs() < 0.02 * r, "{r}: {cut} and {circle}");
            assert!((n.x - n.y).abs() < 1e-3);
        }
    }

    #[test]
    fn it_never_needs_more_room_than_there_is() {
        let round = Corner::new(vec2(36.0, 36.0), 18.0);
        assert_eq!((round.x, round.y, round.power), (18.0, 18.0, 2.0));
        let pill = Corner::new(vec2(200.0, 36.0), 99.0);
        assert_eq!(pill.y, 18.0);
        assert!(pill.x > 18.0 && pill.x < 36.0 && pill.power > 2.0);
        let sharp = Corner::new(vec2(20.0, 20.0), 0.0);
        assert_eq!((sharp.x, sharp.inset(0.0)), (0.0, 0.0));
    }

    #[test]
    fn rows_and_points_agree() {
        let c = Corner::new(vec2(300.0, 200.0), 22.0);
        for i in 1..20 {
            let (p, _) = c.at(i as f32 / 20.0);
            let inset = c.inset(c.y - p.y);
            assert!((c.x - p.x - inset).abs() < 0.05, "{p:?} {inset}");
        }
    }
}
