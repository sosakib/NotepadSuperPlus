//! Glass that shows what is behind it: blurred in the middle, bent and lit along the rim.
//!
//! egui paints from back to front. A pane of glass is a shape in that order like any other.
//! When its turn comes, everything below it is already in the frame, so the engine copies
//! that part, blurs the copy and paints the pane from it.
//!
//! The blur is a "dual Kawase" blur (Marius Bjørge, "Bandwidth-efficient rendering",
//! SIGGRAPH 2015): the picture is halved a few times and enlarged again, which costs little
//! no matter how wide the blur is. The bend follows a round bevel: strong at the very edge,
//! and gone where the pane becomes flat.

mod corner;
#[cfg(any(windows, target_os = "macos"))]
mod gpu;
#[cfg(not(any(windows, target_os = "macos")))]
mod opengl;

pub use corner::Corner;
#[cfg(any(windows, target_os = "macos"))]
pub use gpu::Glass;
#[cfg(not(any(windows, target_os = "macos")))]
pub use opengl::Glass;

use egui::{Pos2, Rect, vec2};

/// How a kind of glass behaves. Lengths are in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// How far what is behind is smeared.
    pub blur: f32,
    /// The colour of the glass, not premultiplied, and how much of it there is.
    pub tint: [f32; 4],
    /// How far the rim bends what is behind it, and how wide the rim is.
    pub bend: f32,
    pub band: f32,
    /// How far the colours part in the bend. 0 keeps them together.
    pub split: f32,
    /// How clear the rim is: 1 shows a sharp picture there, 0 the blurred one.
    pub clear: f32,
    /// Colours behind the glass get this much stronger, so that it doesn't look like fog.
    pub saturation: f32,
    /// The light along the rim.
    pub shine: f32,
    /// Its colour, and the colour where it is strongest.
    pub rim: [f32; 3],
    pub hot: [f32; 3],
    /// How much of it spills over, into the glass and around it.
    pub glow: f32,
    /// The line around the pane, not premultiplied.
    pub edge: [f32; 4],
    /// The shadow below: how dark, how wide and how far down.
    pub shadow: f32,
    pub reach: f32,
    pub drop: f32,
}

/// One pane of glass. Its corners are those of [`Corner`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub rect: Rect,
    pub radius: f32,
    pub look: Look,
    /// Less than 1 while the pane appears.
    pub opacity: f32,
    /// Where the light comes from. It runs round the rim when this moves.
    pub lamp: Pos2,
}

/// How strongly the rim of a pane is lit at a point: by the lamp, and by its answer on the
/// opposite side. The shaders work out the same.
pub fn lit(rect: Rect, at: Pos2, lamp: Pos2) -> [f32; 2] {
    let near = rect.clamp(lamp);
    let far = rect.center() - (near - rect.center());
    let reach = 0.35 * (rect.width() + rect.height()).max(1.0);
    [near, far].map(|p| (-(at - p).length_sq() / (reach * reach)).exp())
}

impl Pane {
    /// The part of the window this pane changes.
    fn reach(&self) -> Rect {
        let r = self.rect;
        let by = if self.look.shadow > 0.0 {
            self.look.reach
        } else {
            0.0
        };
        r.union(r.translate(vec2(0.0, self.look.drop)).expand(by))
            .expand(1.0)
    }
}

/// Blurs with fewer steps are not smooth, and more are never needed.
const MAX_LEVELS: usize = 5;

/// How often the picture is halved for a blur of this many pixels, and how far apart the
/// samples are then.
fn blur_steps(pixels: f32) -> (usize, f32) {
    // Three halvings and a normal spacing smear a point over about 16 pixels.
    let levels = ((pixels / 2.0).max(1.0).log2().floor() as usize).clamp(1, MAX_LEVELS);
    let normal = 2.0_f32.powi(levels as i32 + 1);
    (levels, (pixels / normal).clamp(0.6, 1.9))
}

/// Where a group of panes is drawn. egui may have moved or scaled the shape since it was
/// made, for a layer that is gliding into place.
#[derive(Clone, Copy, Debug)]
struct Placement {
    from: Rect,
    to: Rect,
    pixels_per_point: f32,
}

impl Placement {
    fn scale(&self) -> f32 {
        self.to.width() / self.from.width().max(1e-3) * self.pixels_per_point
    }

    fn at(&self, p: Pos2) -> [f32; 2] {
        let q = (p - self.from.min) * (self.to.width() / self.from.width().max(1e-3));
        let q = (self.to.min + q).to_vec2() * self.pixels_per_point;
        [q.x, q.y]
    }
}

/// Whole pixels: left, top, width and height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

impl Area {
    /// The pixels a rectangle covers, no matter how little of them.
    fn around(min: [f32; 2], max: [f32; 2], size: [u32; 2]) -> Self {
        let lo = |v: f32, most: u32| (v.floor().max(0.0) as u32).min(most);
        let hi = |v: f32, most: u32| (v.ceil().max(0.0) as u32).min(most);
        let (x, y) = (lo(min[0], size[0]), lo(min[1], size[1]));
        let (r, b) = (hi(max[0], size[0]), hi(max[1], size[1]));
        Self {
            x,
            y,
            w: r.saturating_sub(x),
            h: b.saturating_sub(y),
        }
    }

    fn grown(self, by: u32, size: [u32; 2]) -> Self {
        let (x, y) = (self.x.saturating_sub(by), self.y.saturating_sub(by));
        Self {
            x,
            y,
            w: (self.x + self.w + by).min(size[0]) - x,
            h: (self.y + self.h + by).min(size[1]) - y,
        }
    }

    /// The same part of a picture that was halved `level` times.
    fn halved(self, level: usize) -> Self {
        let (x, y) = (self.x >> level, self.y >> level);
        let up = |v: u32| v.div_ceil(1 << level);
        Self {
            x,
            y,
            w: up(self.x + self.w) - x,
            h: up(self.y + self.h) - y,
        }
    }

    /// The part that lies inside another area.
    fn within(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Self {
            x,
            y,
            w: (self.x + self.w).min(other.x + other.w).saturating_sub(x),
            h: (self.y + self.h).min(other.y + other.h).saturating_sub(y),
        }
    }

    fn is_empty(self) -> bool {
        self.w == 0 || self.h == 0
    }
}

/// What the shader needs to know about a pane, in pixels. The order matches the shaders.
type Uniforms = [[f32; 4]; 11];

fn uniforms(p: &Pane, at: &Placement, window: [u32; 2], room: [u32; 2]) -> Uniforms {
    let l = &p.look;
    let k = at.scale();
    let [x, y] = at.at(p.rect.min);
    let (w, h) = (p.rect.width() * k, p.rect.height() * k);
    let radius = (p.radius * k).min(w / 2.0).min(h / 2.0);
    let corner = Corner::new(vec2(w, h), radius);
    let lamp = at.at(p.lamp);
    [
        [x, y, w, h],
        // The rim may not be wider than the corners are round, or its bends would meet in a
        // visible diagonal.
        [
            radius,
            l.bend * k,
            (l.band * k).clamp(1.0, radius.max(1.0)),
            l.split,
        ],
        l.tint,
        l.edge,
        [l.shine, p.opacity.clamp(0.0, 1.0), l.saturation, l.clear],
        [l.shadow, (l.reach * k).max(1.0), l.drop * k, k],
        [lamp[0], lamp[1], l.glow, window[1] as f32],
        [1.0 / room[0] as f32, 1.0 / room[1] as f32, 0.0, 0.0],
        // The shader divides by the first two.
        [corner.x.max(0.01), corner.y.max(0.01), corner.power, 0.0],
        [l.rim[0], l.rim[1], l.rim[2], 0.0],
        [l.hot[0], l.hot[1], l.hot[2], 0.0],
    ]
}

/// The area a group of panes changes, and the larger one its blur has to know.
fn areas(panes: &[Pane], at: &Placement, window: [u32; 2]) -> (Area, Area, f32) {
    let reach = panes
        .iter()
        .map(Pane::reach)
        .reduce(Rect::union)
        .unwrap_or(Rect::ZERO);
    let blur = panes.iter().map(|p| p.look.blur).fold(0.0, f32::max) * at.scale();
    let inner = Area::around(at.at(reach.min), at.at(reach.max), window);
    (
        inner,
        inner.grown((blur * 2.0).ceil() as u32 + 2, window),
        blur,
    )
}

/// Rounds up so that the picture can be halved without fractions of pixels.
fn room_for(window: [u32; 2]) -> [u32; 2] {
    window.map(|v| v.max(1).next_multiple_of(1 << MAX_LEVELS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    pub(crate) const LOOK: Look = Look {
        blur: 16.0,
        tint: [0.1, 0.1, 0.1, 0.5],
        bend: 8.0,
        band: 12.0,
        split: 0.1,
        clear: 0.5,
        saturation: 1.2,
        shine: 0.5,
        rim: [0.5, 0.8, 1.0],
        hot: [0.9, 1.0, 1.0],
        glow: 1.0,
        edge: [1.0, 1.0, 1.0, 0.1],
        shadow: 0.3,
        reach: 20.0,
        drop: 6.0,
    };

    #[test]
    fn wider_blurs_take_more_steps_but_never_too_many() {
        let steps: Vec<_> = [1.0, 8.0, 16.0, 32.0, 64.0, 1000.0].map(blur_steps).into();
        assert!(steps.windows(2).all(|w| w[0].0 <= w[1].0));
        assert!(steps.iter().all(|s| (1..=MAX_LEVELS).contains(&s.0)));
        assert!(steps.iter().all(|s| (0.6..=1.9).contains(&s.1)));
    }

    #[test]
    fn areas_stay_inside_the_window() {
        let window = [300, 200];
        for (x, y) in [(-50.0, -50.0), (250.0, 150.0), (900.0, 10.0)] {
            let rect = Rect::from_min_size(pos2(x, y), vec2(120.0, 90.0));
            let pane = Pane {
                rect,
                radius: 12.0,
                look: LOOK,
                opacity: 1.0,
                lamp: pos2(0.0, 0.0),
            };
            let at = Placement {
                from: rect,
                to: rect,
                pixels_per_point: 1.0,
            };
            let (inner, outer, _) = areas(&[pane], &at, window);
            for a in [inner, outer] {
                assert!(a.x + a.w <= window[0] && a.y + a.h <= window[1], "{a:?}");
                for level in 0..=MAX_LEVELS {
                    let (part, room) = (a.halved(level), room_for(window));
                    assert!(part.x + part.w <= room[0] >> level);
                    assert!(part.y + part.h <= room[1] >> level);
                }
            }
        }
    }

    #[test]
    fn the_light_runs_round_the_rim_with_the_lamp() {
        let r = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 100.0));
        for (lamp, bright, dark) in [
            (pos2(0.0, 0.0), r.left_top(), r.right_top()),
            (pos2(900.0, 0.0), r.right_top(), r.left_top()),
            (pos2(900.0, 900.0), r.right_bottom(), r.right_top()),
        ] {
            assert!(lit(r, bright, lamp)[0] > 0.99);
            assert!(lit(r, dark, lamp)[0] < 0.6);
            // The answer comes from the other side.
            let other = r.center() - (bright - r.center());
            assert!(lit(r, other, lamp)[1] > 0.99);
        }
    }

    #[test]
    fn a_moving_layer_takes_its_glass_along() {
        let rect = Rect::from_min_size(pos2(100.0, 50.0), vec2(80.0, 40.0));
        let at = Placement {
            from: rect,
            to: Rect::from_min_size(pos2(110.0, 60.0), vec2(40.0, 20.0)),
            pixels_per_point: 2.0,
        };
        assert_eq!(at.at(rect.min), [220.0, 120.0]);
        assert_eq!(at.at(rect.max), [300.0, 160.0]);
        assert_eq!(at.scale(), 1.0);
    }
}
